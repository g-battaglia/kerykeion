"""Compare snapshot bytes, with structural diagnostics for structured output.

Usage: python tools/snapshot/compare.py BASELINE CANDIDATE [--allow 'case/glob']
"""

import argparse
import fnmatch
import hashlib
import json
from pathlib import Path


def first_difference(left, right, path="$", *, ordered=True):
    """Locate the first type, order, or value difference without a tolerance."""
    if type(left) is not type(right):
        return f"{path}: {type(left).__name__} != {type(right).__name__}"
    if isinstance(left, dict):
        if left.keys() != right.keys():
            return f"{path}: missing {sorted(left.keys() - right.keys())!r}, added {sorted(right.keys() - left.keys())!r}"
        if ordered and list(left) != list(right):
            return f"{path}: key order differs"
        pairs = ((f"{path}[{key!r}]", value, right[key]) for key, value in left.items())
    elif isinstance(left, list):
        if len(left) != len(right):
            return f"{path}: length {len(left)} != {len(right)}"
        pairs = ((f"{path}[{i}]", a, b) for i, (a, b) in enumerate(zip(left, right)))
    elif isinstance(left, float):
        return None if left.hex() == right.hex() else f"{path}: {left!r} != {right!r}"
    else:
        return None if left == right else f"{path}: {left!r} != {right!r}"
    for key, a, b in pairs:
        if difference := first_difference(a, b, key, ordered=ordered):
            return difference
    return None


def explain(left: bytes, right: bytes, name: str) -> str:
    """Describe a byte difference without dumping large JSON or SVG payloads."""
    if name.endswith(".json"):
        return first_difference(json.loads(left), json.loads(right)) or "JSON serialization differs"
    a, b = left.splitlines(keepends=True), right.splitlines(keepends=True)
    for number, (x, y) in enumerate(zip(a, b), start=1):
        if x != y:
            offset = next((i for i, pair in enumerate(zip(x, y)) if pair[0] != pair[1]), min(len(x), len(y)))
            start = max(0, offset - 30)
            return f"line {number}, byte {offset + 1}: {x[start:offset + 50]!r} != {y[start:offset + 50]!r}"
    return f"line count {len(a)} != {len(b)}"


def read_artifact(root: Path, case: str, kind: str, digest: str) -> bytes:
    """Verify the indexed digest even if both indexes claim identical bytes."""
    data = (root / case / kind).read_bytes()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"Snapshot artifact does not match index: {root / case / kind}")
    return data


def differences(baseline: Path, candidate: Path):
    """Yield independently allowlistable case paths and concise diagnostics."""
    left, right = (json.loads((root / "index.json").read_bytes()) for root in (baseline, candidate))
    for case in sorted(left.keys() | right.keys()):
        if case not in left or case not in right:
            yield case, "case was added" if case in right else "case was removed"
            continue
        a, b = left[case], right[case]
        if a["exception"] != b["exception"]:
            yield f"{case}/exception", f"{a['exception']!r} != {b['exception']!r}"
        for kind in sorted(a["outputs"].keys() | b["outputs"].keys()):
            old = read_artifact(baseline, case, kind, a["outputs"][kind]) if kind in a["outputs"] else None
            new = read_artifact(candidate, case, kind, b["outputs"][kind]) if kind in b["outputs"] else None
            if old != new:
                reason = "output was added" if old is None else "output was removed" if new is None else explain(old, new, kind)
                yield f"{case}/{kind}", reason
    old, new = (json.loads((root / "messages.json").read_bytes()) for root in (baseline, candidate))
    for case in sorted(old.keys() | new.keys()):
        if old.get(case) != new.get(case):
            yield f"{case}/message", explain(old.get(case, "").encode(), new.get(case, "").encode(), "message")


def main() -> int:
    """Return nonzero if any unapproved difference remains."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--allow", action="append", default=[], help="Case or case/output glob (repeatable)")
    parser.add_argument("--messages-informational", action="store_true", help="Ignore exception wording, not types or CLI stderr")
    args = parser.parse_args()
    allowed = rejected = 0
    for path, reason in differences(args.baseline, args.candidate):
        if (args.messages_informational and path.endswith("/message")) or any(
            fnmatch.fnmatchcase(path, pattern) for pattern in args.allow
        ):
            allowed += 1
            print(f"allowed: {path}: {reason}")
        else:
            rejected += 1
            print(f"changed: {path}: {reason}")
    print(f"{rejected} unapproved differences, {allowed} allowed")
    return int(rejected != 0)


if __name__ == "__main__":
    raise SystemExit(main())
