#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
source ./env.sh
exec cargo run --release --locked -- "$@"
