#!/bin/bash
# Bootstrap the local dependencies once on macOS or Linux.
# No global compiler or PATH changes.
set -euo pipefail
cd "$(dirname "$0")"
host_os="$(uname -s)"

for tool in cargo rustup cmake curl tar unzip; do
  command -v "$tool" >/dev/null 2>&1 || { echo "$tool is required." >&2; exit 1; }
done
if ! command -v ninja >/dev/null 2>&1 && ! command -v make >/dev/null 2>&1; then
  echo "Either ninja or make is required." >&2
  exit 1
fi
if ! command -v sha256sum >/dev/null 2>&1 && ! command -v shasum >/dev/null 2>&1; then
  echo "Either sha256sum or shasum is required." >&2
  exit 1
fi

if [[ "$host_os" == Linux ]]; then
  if [[ -z "${BLOOD_CC:-}" ]] && ! command -v clang >/dev/null 2>&1; then
    echo "Clang 16+ and lld are required on Linux by the Blood 0.0.25 native backend." >&2
    echo "Ubuntu/Debian: sudo apt-get install -y clang lld" >&2
    echo "Fedora:        sudo dnf install -y clang lld" >&2
    echo "Arch:          sudo pacman -S --needed clang lld" >&2
    exit 1
  fi
  if ! command -v pkg-config >/dev/null 2>&1; then
    echo "pkg-config is required on Linux." >&2
    exit 1
  fi
  missing_pkgs=()
  for pkg in alsa xkbcommon vulkan wayland-client xcb fontconfig freetype2; do
    if ! pkg-config --exists "$pkg" 2>/dev/null; then
      missing_pkgs+=("$pkg")
    fi
  done
  if [[ ${#missing_pkgs[@]} -gt 0 ]]; then
    echo "Missing Linux development libraries: ${missing_pkgs[*]}" >&2
    echo "Ubuntu/Debian: sudo apt-get install -y build-essential clang lld cmake ninja-build pkg-config libasound2-dev libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libvulkan-dev libwayland-dev libfontconfig1-dev libfreetype6-dev" >&2
    echo "Fedora:        sudo dnf install -y gcc-c++ clang lld cmake ninja-build pkgconf-pkg-config alsa-lib-devel libxkbcommon-devel libxkbcommon-x11-devel libxcb-devel vulkan-loader-devel wayland-devel fontconfig-devel freetype-devel" >&2
    echo "Arch:          sudo pacman -S --needed base-devel clang lld cmake ninja pkgconf alsa-lib libxkbcommon libxkbcommon-x11 libxcb vulkan-icd-loader wayland fontconfig freetype2" >&2
    exit 1
  fi
fi

mkdir -p .scratch
source ./blood.sh
if [[ -z "${BLOOD:-}" ]]; then
  case "$(uname -sm)" in
    "Darwin arm64"|"Linux x86_64"|"Linux aarch64"|"Linux arm64")
      ../scenery/get-blood.sh
      source ./blood.sh
      ;;
    *)
      echo "Blood 0.0.25 is required. Install or build Blood 0.0.25 for $(uname -sm) and re-run with BLOOD=/path/to/blood ./setup.sh (see ../../docs/PORTABILITY.md)." >&2
      exit 1
      ;;
  esac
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
