#!/usr/bin/env bash
# Build both products with the repository toolchain. On Linux this runs only
# inside the pinned PyPA image on a GitHub-hosted runner, not on the host.
set -euo pipefail

# Bash 3.2 treats empty arrays as unset under nounset on macOS.
build_args=(--release --locked -j 2)
if [[ $(uname -s) == Linux ]]; then
  # The image can contain its own Rust installation. Never repair or update
  # its partial toolchain when installing this repository's pinned compiler.
  rust_root=$(mktemp -d)
  export RUSTUP_HOME="$rust_root/rustup" CARGO_HOME="$rust_root/cargo"
  export PATH="/opt/python/cp312-cp312/bin:$CARGO_HOME/bin:$PATH"
  target="$(uname -m)-unknown-linux-gnu"
  curl -fsSL "https://static.rust-lang.org/rustup/archive/1.29.4/$target/rustup-init" -o /tmp/rustup-init
  printf '%s  /tmp/rustup-init\n' "$RUSTUP_SHA" | sha256sum --check -
  chmod +x /tmp/rustup-init
  /tmp/rustup-init -y --profile minimal --default-toolchain none --no-modify-path
  build_args+=(--compatibility manylinux_2_28)
fi

python -m pip install --only-binary=:all: maturin==1.16.0 psutil==7.2.2
rust_toolchain=$(python -c 'import tomllib; print(tomllib.load(open("rust-toolchain.toml", "rb"))["toolchain"]["channel"])')
rustup toolchain install "$rust_toolchain" --profile minimal
export RUSTUP_TOOLCHAIN="$rust_toolchain"
rustc -Vv
python tools/checks/engine_policy.py

for project in . cli; do
  (
    cd "$project"
    # The same relative root works in MSYS, on macOS and inside manylinux.
    root=.
    if [[ "$project" == cli ]]; then root=..; fi
    python "$root/tools/run_resource_limited.py" --rss-limit-mib 12288 -- \
      maturin build "${build_args[@]}" --out "$root/dist"
  )
done
