#!/usr/bin/env bash
# Cross-backend WGSL shader portability checker (naga 31.0.1 + optional spirv-val / glslangValidator).
# Builds and runs the standalone native/gpui/checks/shader-portability crate without
# touching native/gpui/Cargo.lock.
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
crate_dir="$script_dir/shader-portability"
repo_root="$(cd "$script_dir/../../.." && pwd)"

# Isolate build artifacts from native/gpui/target even if env.sh was sourced.
export CARGO_TARGET_DIR="$crate_dir/target"

lock_args=()
if [[ -f "$crate_dir/Cargo.lock" ]]; then
  lock_args+=(--locked)
fi

exec cargo run --release --quiet "${lock_args[@]}" \
  --manifest-path "$crate_dir/Cargo.toml" \
  -- --root "$repo_root" "$@"
