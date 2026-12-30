#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p .scratch/jolt
cd .scratch/jolt
src=JoltPhysics-5.7.0
if ! test -f "$src/Jolt/Jolt.h"; then
  curl -fsSL --retry 3 https://codeload.github.com/jrouwe/JoltPhysics/tar.gz/refs/tags/v5.7.0 -o src.tar.gz
  echo "9a0a405f2375dc4bd9f72486c56e1cbc7794c6a62e42fc48fadea45dfc93dacc  src.tar.gz" | shasum -a 256 -c -
  tar -xzf src.tar.gz "$src/Jolt" "$src/Build" "$src/LICENSE"
fi
cat > CMakeLists.txt <<CMAKE
cmake_minimum_required(VERSION 3.22)
project(VowsJolt LANGUAGES CXX)
add_subdirectory($src/Build)
target_sources(Jolt PRIVATE "../../wedding/JoltBridge.cpp")
set_target_properties(Jolt PROPERTIES OUTPUT_NAME VowsJolt ARCHIVE_OUTPUT_DIRECTORY "$PWD")
CMAKE
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release \
  -DINTERPROCEDURAL_OPTIMIZATION=OFF -DGENERATE_DEBUG_SYMBOLS=OFF \
  -DDEBUG_RENDERER_IN_DEBUG_AND_RELEASE=OFF -DPROFILER_IN_DEBUG_AND_RELEASE=OFF \
  -DENABLE_ALL_WARNINGS=OFF -DENABLE_INSTALL=OFF -DJPH_USE_MTL=OFF -DJPH_USE_VK=OFF
cmake --build build --target Jolt --parallel 8
