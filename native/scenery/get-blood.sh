#!/bin/sh
set -eu
cd "$(dirname "$0")"
if test -n "${BLOOD:-}" && test -x "$BLOOD"; then exit 0; fi
if test -x ../.scratch/blood || test -x .tools/blood; then exit 0; fi
case "$(uname -sm)" in
  "Darwin arm64")
    archive=blood-0.0.25-macos-arm64.tar.gz
    digest=d480f13c805a11a829297fd5dcc9cb0cef71fbcbbacae87725dd3edaabdbe566
    ;;
  "Linux x86_64")
    archive=blood-0.0.25-linux-x86_64.tar.gz
    digest=0c5e90877eda2a174500dbe02f37b35b0c5e771a7e60919b3eb42cb517fd7e84
    ;;
  "Linux aarch64"|"Linux arm64")
    archive=blood-0.0.25-linux-arm64.tar.gz
    digest=68a0dd09f4386ee8a39c4120857e015fc94afa1830ca98341bb7a0fb294b2249
    ;;
  *)
    echo "Set BLOOD to the path of your Blood 0.0.25 executable for $(uname -sm)." >&2
    exit 1
    ;;
esac
mkdir -p .tools
tmp="$(mktemp -d .tools/setup-XXXXXX)"
trap 'rm -rf "$tmp"' EXIT
curl -fsSL "https://github.com/anomalyco/blood/releases/download/v0.0.25/$archive" -o "$tmp/$archive"
if command -v sha256sum >/dev/null 2>&1; then
  printf '%s  %s\n' "$digest" "$tmp/$archive" | sha256sum -c -
elif command -v shasum >/dev/null 2>&1; then
  printf '%s  %s\n' "$digest" "$tmp/$archive" | shasum -a 256 -c -
else
  echo "Neither sha256sum nor shasum is installed." >&2
  exit 1
fi
tar -xzf "$tmp/$archive" -C .tools
.tools/blood --version
