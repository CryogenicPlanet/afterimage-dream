#!/bin/bash
# Optional standalone build of the same ABI, for machines without the sibling
# build's static libraries. All intermediate sources and outputs stay local.
set -euo pipefail
cd "$(dirname "$0")"
base="$PWD"
out="$base/.scratch/native"
mkdir -p "$out"/{sim,qjs,jolt,nav,effekseer}
source ./blood.sh
blood=${BLOOD:-"$base/../.scratch/blood"}
if [[ ! -x "$blood" ]]; then
  blood=$(command -v blood) || { echo "Set BLOOD to an absolute path to Blood 0.0.25." >&2; exit 1; }
fi
cp ../wedding/sim/*.blood "$out/sim/"
(
  cd "$out/sim"
  "$blood" test
  "$blood" build . --emit staticlib --emit-header "$out/wedding.h" -o "$out/wedding.a"
)
# The versions and digests match the native game's dependencies. Reuse local
# source archives when possible. Never run the Swift build or unpack into it.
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
  (cd "$out"; printf '%s  %s\n' "$digest" "$rel" | shasum -a 256 -c -)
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
cmake -G Ninja -S "$fx" -B "$out/effekseer/build" -DCMAKE_BUILD_TYPE=Release \
  -DBUILD_EXAMPLES=OFF -DBUILD_METAL=OFF -DBUILD_GL=OFF
cmake --build "$out/effekseer/build" --target Effekseer --parallel "${JOBS:-6}"
cp "$fx/Examples/Resources/Laser01.efkefc" "$out/effekseer/Burst.efkefc"
cp "$fx/LICENSE.txt" "$out/effekseer/Effekseer-LICENSE.txt"
unzip -oq "$out/qjs/q.zip" -d "$out/qjs"
tar -xzf "$out/nav/nav.tar.gz" -C "$out/nav"
tar -xzf "$out/jolt/src.tar.gz" -C "$out/jolt" JoltPhysics-5.7.0/{Jolt,Build,LICENSE}
cat > "$out/jolt/CMakeLists.txt" <<CMAKE
cmake_minimum_required(VERSION 3.22)
project(VowsNative LANGUAGES CXX)
add_subdirectory(JoltPhysics-5.7.0/Build)
target_sources(Jolt PRIVATE "$base/../wedding/JoltBridge.cpp")
set_target_properties(Jolt PROPERTIES OUTPUT_NAME VowsJolt ARCHIVE_OUTPUT_DIRECTORY "$out/jolt")
file(GLOB DETOUR "$out/nav/recastnavigation-1.6.0/Detour/Source/*.cpp")
add_library(Navigation STATIC \${DETOUR} "$base/../wedding/NavBridge.cpp")
target_compile_features(Navigation PRIVATE cxx_std_17)
target_include_directories(Navigation PRIVATE "$out/nav/recastnavigation-1.6.0/Detour/Include")
set_target_properties(Navigation PROPERTIES ARCHIVE_OUTPUT_DIRECTORY "$out/nav")
CMAKE
cmake -S "$out/jolt" -B "$out/jolt/build" -G Ninja -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_POSITION_INDEPENDENT_CODE=ON -DINTERPROCEDURAL_OPTIMIZATION=OFF \
  -DGENERATE_DEBUG_SYMBOLS=OFF -DDEBUG_RENDERER_IN_DEBUG_AND_RELEASE=OFF \
  -DPROFILER_IN_DEBUG_AND_RELEASE=OFF -DENABLE_ALL_WARNINGS=OFF \
  -DENABLE_INSTALL=OFF -DJPH_USE_MTL=OFF -DJPH_USE_VK=OFF
cmake --build "$out/jolt/build" --target Jolt Navigation --parallel "${JOBS:-6}"
printf 'Native ABI ready in %s\n' "$out"
