"""Summarize snapshot digests across hosts without requiring numeric identity.

Usage: python tools/snapshot/compare_platforms.py ARTIFACTS linux-x86_64 linux-aarch64 ...
Each platform directory contains index-3.12.json and index-3.14.json.
"""

import argparse
import hashlib
import json
from collections import Counter
from pathlib import Path


SUCCESS_EXIT = hashlib.sha256(b"0\n").hexdigest()


def compare_indexes(reference, candidate):
    """Return a digest difference summary and cases with inconsistent outcomes."""
    kinds = Counter()
    inconsistent = []
    for case in sorted(reference.keys() | candidate.keys()):
        if case not in reference or case not in candidate:
            inconsistent.append((case, "case is missing from one index"))
            continue
        old, new = reference[case], candidate[case]
        if old["exception"] != new["exception"]:
            kinds["exception class"] += 1
            if (old["exception"] is None) != (new["exception"] is None):
                inconsistent.append((case, "only one platform raised an exception"))
        old_outputs, new_outputs = old["outputs"], new["outputs"]
        for name in old_outputs.keys() | new_outputs.keys():
            if old_outputs.get(name) != new_outputs.get(name):
                kinds[name] += 1
        old_exit, new_exit = old_outputs.get("exit.json"), new_outputs.get("exit.json")
        if old_exit != new_exit:
            if old_exit is None or new_exit is None:
                inconsistent.append((case, "CLI exit status was not recorded on one platform"))
            elif (old_exit == SUCCESS_EXIT) != (new_exit == SUCCESS_EXIT):
                inconsistent.append((case, "only one CLI process exited successfully"))
    return kinds, inconsistent


def main() -> int:
    """Emit a Markdown step summary; reject missing cases or pass/fail differences."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("artifacts", type=Path)
    parser.add_argument("platforms", nargs="+")
    parser.add_argument("--reference", default="linux-x86_64")
    parser.add_argument("--artifact-prefix", default="", help="Prefix of downloaded platform directories")
    parser.add_argument("--python", action="append", dest="versions")
    parser.add_argument("--summary", type=Path, help="Append Markdown to this file")
    args = parser.parse_args()
    if len(set(args.platforms)) < 2 or args.reference not in args.platforms:
        parser.error("provide at least two distinct platforms including the reference")

    lines = ["## Cross-platform behavior snapshots", "",
             "Differences in output bytes are informational. Missing cases and inconsistent success or failure fail this check.", "",
             "| Python | Platform | Changed artifacts | Inconsistent cases |", "| --- | --- | --- | --- |"]
    details = []
    for version in args.versions or ("3.12", "3.14"):
        filename = f"index-{version}.json"
        indexes = {}
        for platform in args.platforms:
            path = args.artifacts / f"{args.artifact_prefix}{platform}" / filename
            try:
                index = json.loads(path.read_bytes())
            except FileNotFoundError:
                index = None
            if not index:
                details.append(f"- Python {version}, {platform}: missing or empty snapshot index")
            else:
                indexes[platform] = index
        reference = indexes.pop(args.reference, None)
        if reference is None:
            continue
        for platform, candidate in indexes.items():
            kinds, inconsistent = compare_indexes(reference, candidate)
            distribution = ", ".join(f"{name}: {count}" for name, count in sorted(kinds.items()))
            lines.append(f"| {version} | {platform} | {distribution or 'None'} | {len(inconsistent)} |")
            details.extend(f"- Python {version}, {platform}, `{case}`: {reason}" for case, reason in inconsistent)
    if details:
        lines.extend(("", "### Inconsistent outcomes", "", *details))
    report = "\n".join(lines) + "\n"
    print(report, end="")
    if args.summary:
        with args.summary.open("a", encoding="utf-8") as summary:
            summary.write(report)
    return int(bool(details))


if __name__ == "__main__":
    raise SystemExit(main())
