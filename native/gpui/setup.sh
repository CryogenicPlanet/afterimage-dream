#!/bin/bash
# Bootstrap the local dependencies once. No global compiler or PATH changes.
set -euo pipefail
cd "$(dirname "$0")"
for tool in cargo rustup cmake ninja python3 curl tar unzip shasum; do
  command -v "$tool" >/dev/null || { echo "$tool is required." >&2; exit 1; }
done
mkdir -p .scratch
source ./blood.sh
if [[ -z "${BLOOD:-}" ]]; then
  ../scenery/get-blood.sh
  source ./blood.sh
fi
if [[ -d "$PWD/.scratch/rustup/toolchains" ]]; then
  export RUSTUP_HOME="$PWD/.scratch/rustup"
fi
version=$(sed -n 's/^channel = "\([^"]*\)"/\1/p' rust-toolchain.toml)
if ! rustup which --toolchain "$version" rustc >/dev/null 2>&1; then
  export RUSTUP_HOME="$PWD/.scratch/rustup"
  rustup toolchain install "$version" --no-self-update --profile minimal --component clippy,rustfmt
fi
./native.sh
./build.sh

