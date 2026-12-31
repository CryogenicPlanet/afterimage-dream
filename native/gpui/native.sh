#!/bin/bash
# Build the native static ABI dependencies (Blood, QuickJS-ng, Recast/Detour,
# JoltPhysics, Effekseer) locally for macOS (Darwin) and Linux (x86_64/aarch64).
# All intermediate sources and outputs stay under .scratch/native.
set -euo pipefail
cd "$(dirname "$0")"
base="$PWD"
out="$base/.scratch/native"
host_os="$(uname -s)"
mkdir -p "$out"/{sim,qjs,jolt,nav,effekseer}

detect_jobs() {
  if [[ -n "${JOBS:-}" ]]; then
    printf '%s\n' "$JOBS"
  elif command -v nproc >/dev/null 2>&1; then
    nproc
  elif [[ "$host_os" == Darwin ]] && command -v sysctl >/dev/null 2>&1; then
    sysctl -n hw.ncpu
  else
    printf '6\n'
  fi
}

verify_sha256() {
  local digest=$1 file=$2
  if command -v sha256sum >/dev/null 2>&1; then
    printf '%s  %s\n' "$digest" "$file" | sha256sum -c -
  elif command -v shasum >/dev/null 2>&1; then
    printf '%s  %s\n' "$digest" "$file" | shasum -a 256 -c -
  else
    echo "Neither sha256sum nor shasum is installed." >&2
    exit 1
  fi
}

for tool in cmake curl tar unzip; do
  command -v "$tool" >/dev/null 2>&1 || { echo "$tool is required." >&2; exit 1; }
done

if command -v ninja >/dev/null 2>&1; then
  cmake_gen="Ninja"
elif command -v make >/dev/null 2>&1; then
  cmake_gen="Unix Makefiles"
else
  echo "Either ninja or make is required to build native C++ dependencies." >&2
  exit 1
fi

if [[ "$host_os" == Linux ]]; then
  if ! command -v c++ >/dev/null 2>&1 && ! command -v g++ >/dev/null 2>&1 && ! command -v clang++ >/dev/null 2>&1; then
    echo "A C++17 compiler (g++ or clang++) is required on Linux." >&2
    exit 1
  fi
  if [[ -z "${BLOOD_CC:-}" ]] && ! command -v clang >/dev/null 2>&1; then
    echo "Clang 16+ and lld are required on Linux by Blood 0.0.25 (or set BLOOD_CC=/path/to/clang)." >&2
    echo "Ubuntu/Debian: sudo apt-get install -y clang lld" >&2
    echo "Fedora:        sudo dnf install -y clang lld" >&2
    echo "Arch:          sudo pacman -S --needed clang lld" >&2
    exit 1
  fi
  if command -v pkg-config >/dev/null 2>&1; then
    missing_pkgs=()
    for pkg in alsa xkbcommon vulkan wayland-client xcb; do
      if ! pkg-config --exists "$pkg" 2>/dev/null; then
        missing_pkgs+=("$pkg")
      fi
    done
    if [[ ${#missing_pkgs[@]} -gt 0 ]]; then
      echo "Note: Linux system dev libraries missing for cargo build (${missing_pkgs[*]})." >&2
      echo "      Ubuntu/Debian: sudo apt-get install -y libasound2-dev libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libvulkan-dev libwayland-dev" >&2
    fi
  fi
fi

jobs="$(detect_jobs)"

source ./blood.sh
blood=${BLOOD:-"$base/../.scratch/blood"}
if [[ ! -x "$blood" ]]; then
  if command -v blood >/dev/null 2>&1; then
    blood=$(command -v blood)
  else
    echo "Blood 0.0.25 not found. Set BLOOD=/path/to/blood (e.g. from your Blood 0.0.25 Linux/macOS toolchain) or install blood on PATH." >&2
    exit 1
  fi
fi

cp ../wedding/sim/*.blood "$out/sim/"
(
  cd "$out/sim"
  "$blood" test
  "$blood" build . --emit staticlib --emit-header "$out/wedding.h" -o "$out/wedding.a"
)

# The versions and digests match the native game's dependencies. Reuse local
# source archives when possible.
archive() {
  local rel=$1 digest=$2 url=$3
  if [[ ! -e "$out/$rel" ]]; then
    if [[ -e "$base/../.scratch/$rel" ]]; then
      cp "$base/../.scratch/$rel" "$out/$rel"
    else
      curl --retry 3 -fsSL "$url" -o "$out/$rel.tmp"
      mv "$out/$rel.tmp" "$out/$rel"
    fi
  fi
  (cd "$out" && verify_sha256 "$digest" "$rel")
}

archive qjs/q.zip 755a7a2f1c432402e31d7b7e903be09ce30d73a3be6ed4c9f219e1c0621946c7 \
  https://github.com/quickjs-ng/quickjs/releases/download/v0.19.0/quickjs-amalgam.zip
archive nav/nav.tar.gz d48ca0121962fa0639502c0f56c4e3ae72f98e55d88727225444f500775c0074 \
  https://codeload.github.com/recastnavigation/recastnavigation/tar.gz/refs/tags/v1.6.0
archive jolt/src.tar.gz 9a0a405f2375dc4bd9f72486c56e1cbc7794c6a62e42fc48fadea45dfc93dacc \
  https://codeload.github.com/jrouwe/JoltPhysics/tar.gz/refs/tags/v5.7.0
archive effekseer/sdk.zip 4206c2b3704fee9f84331e18c7f80d061f7989910b1fada82c7857b2b5efc035 \
  https://github.com/effekseer/Effekseer/releases/download/1808/EffekseerForCpp1.80.8.zip

unzip -oq "$out/effekseer/sdk.zip" -d "$out/effekseer"
fx="$out/effekseer/EffekseerForCpp1.80.8"
# Use only the CPU effect graph. The portable wgpu path owns the draw pass.
cmake -G "$cmake_gen" -S "$fx" -B "$out/effekseer/build" -DCMAKE_BUILD_TYPE=Release \
  -DBUILD_EXAMPLES=OFF -DBUILD_METAL=OFF -DBUILD_GL=OFF -DBUILD_VULKAN=OFF
cmake --build "$out/effekseer/build" --target Effekseer --parallel "$jobs"
cp "$fx/Examples/Resources/Laser01.efkefc" "$out/effekseer/Burst.efkefc"
cp "$fx/LICENSE.txt" "$out/effekseer/Effekseer-LICENSE.txt"

unzip -oq "$out/qjs/q.zip" -d "$out/qjs"
tar -xzf "$out/nav/nav.tar.gz" -C "$out/nav"
tar -xzf "$out/jolt/src.tar.gz" -C "$out/jolt" JoltPhysics-5.7.0/{Jolt,Build,LICENSE}

cat > "$out/jolt/CMakeLists.txt" <<CMAKE
cmake_minimum_required(VERSION 3.22)
project(VowsNative LANGUAGES CXX)
add_subdirectory(JoltPhysics-5.7.0/Build)
set_target_properties(Jolt PROPERTIES OUTPUT_NAME VowsJolt ARCHIVE_OUTPUT_DIRECTORY "$out/jolt")
file(GLOB DETOUR "$out/nav/recastnavigation-1.6.0/Detour/Source/*.cpp")
add_library(Navigation STATIC \${DETOUR} "$base/../wedding/NavBridge.cpp")
target_compile_features(Navigation PRIVATE cxx_std_17)
target_include_directories(Navigation PRIVATE "$out/nav/recastnavigation-1.6.0/Detour/Include")
set_target_properties(Navigation PROPERTIES ARCHIVE_OUTPUT_DIRECTORY "$out/nav")
CMAKE

cmake -S "$out/jolt" -B "$out/jolt/build" -G "$cmake_gen" -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_POSITION_INDEPENDENT_CODE=ON -DINTERPROCEDURAL_OPTIMIZATION=OFF \
  -DGENERATE_DEBUG_SYMBOLS=OFF -DDEBUG_RENDERER_IN_DEBUG_AND_RELEASE=OFF \
  -DPROFILER_IN_DEBUG_AND_RELEASE=OFF -DENABLE_ALL_WARNINGS=OFF \
  -DENABLE_INSTALL=OFF -DJPH_USE_MTL=OFF -DJPH_USE_VK=OFF -DJPH_USE_DX12=OFF \
  -DUSE_SSE4_1=OFF -DUSE_SSE4_2=OFF -DUSE_AVX=OFF -DUSE_AVX2=OFF \
  -DUSE_F16C=OFF -DUSE_LZCNT=OFF -DUSE_TZCNT=OFF -DUSE_FMADD=OFF
cmake --build "$out/jolt/build" --target Jolt Navigation --parallel "$jobs"

printf 'Native ABI ready in %s (%s, generator=%s, jobs=%s)\n' "$out" "$host_os" "$cmake_gen" "$jobs"
