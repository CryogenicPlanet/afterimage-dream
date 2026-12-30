#!/bin/sh
set -eu
cd "$(dirname "$0")"
if test -n "${BLOOD:-}" && test -x "$BLOOD"; then exit 0; fi
if test -x ../.scratch/blood || test -x .tools/blood; then exit 0; fi
if test "$(uname -sm)" != "Darwin arm64"; then
  echo 'Set BLOOD to the path of your Blood 0.0.25 executable for this platform.' >&2
  exit 1
fi
mkdir -p .tools
tmp="$(mktemp -d .tools/setup-XXXXXX)"
trap 'rm -rf "$tmp"' EXIT
archive=blood-0.0.25-macos-arm64.tar.gz
curl -fsSL "https://github.com/anomalyco/blood/releases/download/v0.0.25/$archive" -o "$tmp/$archive"
echo "d480f13c805a11a829297fd5dcc9cb0cef71fbcbbacae87725dd3edaabdbe566  $tmp/$archive" | shasum -a 256 -c -
tar -xzf "$tmp/$archive" -C .tools
.tools/blood --version
