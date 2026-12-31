# Source from one of the sibling scripts, with gpui as the working directory.
# Keep builds isolated even if the shell sets CARGO_TARGET_DIR.
export CARGO_TARGET_DIR="$PWD/target"
if [[ -d "$PWD/.scratch/rustup/toolchains" ]]; then
  export RUSTUP_HOME="$PWD/.scratch/rustup"
fi
source ./blood.sh
if [[ -z "${VOWS_NATIVE_LIBS:-}" ]]; then
  if [[ -e .scratch/native/effekseer/Burst.efkefc && ( -e .scratch/native/wedding.a || -e .scratch/native/wedding.lib ) ]]; then
    export VOWS_NATIVE_LIBS="$PWD/.scratch/native"
  elif [[ -e ../.scratch/effekseer/Burst.efkefc && ( -e ../.scratch/wedding.a || -e ../.scratch/wedding.lib ) ]]; then
    export VOWS_NATIVE_LIBS="$PWD/../.scratch"
  else
    echo "No Blood/Jolt/Detour/Effekseer build found. Run ./native.sh (Unix) or .\\native.ps1 (Windows) first." >&2
    return 1 2>/dev/null || exit 1
  fi
elif [[ "$VOWS_NATIVE_LIBS" != /* ]]; then
  export VOWS_NATIVE_LIBS="$PWD/$VOWS_NATIVE_LIBS"
fi
