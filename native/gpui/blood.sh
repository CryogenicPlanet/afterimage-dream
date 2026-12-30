# Source from this directory. A local compiler works without changing PATH.
if [[ -z "${BLOOD:-}" ]]; then
  if [[ -x ../.scratch/blood ]]; then
    export BLOOD="$PWD/../.scratch/blood"
  elif [[ -x ../scenery/.tools/blood ]]; then
    export BLOOD="$PWD/../scenery/.tools/blood"
  elif command -v blood >/dev/null 2>&1; then
    BLOOD=$(command -v blood)
    export BLOOD
  fi
elif [[ "$BLOOD" != /* ]]; then
  export BLOOD="$PWD/$BLOOD"
fi

