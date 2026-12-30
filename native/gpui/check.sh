#!/bin/bash
# Offline QA. No model provider, system cursor capture, visible window or
# activation. Use --headless to skip the two GPUI checks on displayless hosts.
set -euo pipefail
cd "$(dirname "$0")"
source ./env.sh
case "${1:-}" in
  ""|--headless) ;;
  *) echo "Usage: ./check.sh [--headless]" >&2; exit 2 ;;
esac
proof="${DREAM_PROOF_DIR:-$PWD/.scratch/proof}"
mkdir -p "$proof"
blood=${BLOOD:-"$PWD/../.scratch/blood"}
if [[ ! -x "$blood" ]]; then
  blood=$(command -v blood) || { echo "Set BLOOD to the Blood compiler path." >&2; exit 1; }
fi
for package in ../layers/rules ../scenery/recipes ../wedding/sim; do
  (cd "$package" && "$blood" test)
done
(cd .. && python3 -m unittest -q test_bridge)
for package in ../layers ../scenery; do
  cargo test --manifest-path "$package/Cargo.toml" --locked --lib --tests
done
# The shipping app excludes the UI harness. Compile both feature paths.
cargo check --locked
# Exercise final Jolt teardown and re-initialisation with no concurrent worlds.
cargo test --locked --features ui-checks -- --exact native::tests::legacy_c_abi_preserves_swift_semantics_and_coexists_with_handles
cargo test --locked --features ui-checks
cargo build --locked --features ui-checks
# Other validation builds may replace Cargo's shared debug executable while
# the smoke tests are running. Keep every view and the benchmark on this build.
run_dir=$(mktemp -d "$CARGO_TARGET_DIR/debug/check.XXXXXXXX")
trap 'rm -f "$run_dir/after-the-vows"; rmdir "$run_dir"' EXIT
binary="$run_dir/after-the-vows"
cp "$CARGO_TARGET_DIR/debug/after-the-vows" "$binary"
"$binary" --capture "$proof"
"$binary" --shot "$proof/side-dragon.png" --rule "create('dragon',0,0)" \
  --at 0.8 --from 4.7,2.6,7.3 --to 0,2.58,0
if [[ "${1:-}" != --headless ]]; then
  python3 - "$binary" "$proof" <<'PY'
import subprocess, sys
modes = ["--smoke"]
if sys.platform == "darwin":
    modes.append("--smoke-native")
for mode in modes:
    subprocess.run([sys.argv[1], mode, sys.argv[2]], timeout=60, check=True)
PY
fi
"$binary" --bench
echo "Offline captures in $proof"
