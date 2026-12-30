#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
# meshoptimizer v0.23, MIT. Keep builds offline after the first download.
rev=3e9d1ff3135794f519f3237515277c8d9a3fd3f2
dir=.scratch/meshoptimizer-$rev
mkdir -p .scratch
if [[ ! -f "$dir/.ready" ]]; then
  archive=$(mktemp .scratch/meshoptimizer.XXXXXX)
  trap 'rm -f "$archive"' EXIT
  curl -fsSL --retry 3 "https://codeload.github.com/zeux/meshoptimizer/tar.gz/$rev" -o "$archive"
  echo "e0f95438f820366b11fd108f659209fdf1f3ed4185c287f6d34bb5630c8d257f  $archive" | shasum -a 256 -c -
  tar -xzf "$archive" -C .scratch
  touch "$dir/.ready"
fi
cp "$dir/LICENSE.md" .scratch/voxel-LICENSE.md
if [[ .scratch/voxel.a -nt "$dir/.ready" && .scratch/voxel.a -nt wedding/voxel.sh && .scratch/voxel.a -nt wedding/VoxelBridge.cpp && .scratch/voxel.a -nt wedding/VoxelBridge.h ]]; then exit 0; fi
objects=()
for file in wedding/VoxelBridge.cpp "$dir"/src/{indexgenerator,vcacheoptimizer,vfetchoptimizer}.cpp; do
  obj=".scratch/voxel-$(basename "$file" .cpp).o"
  clang++ -O3 -DNDEBUG -std=c++17 -I"$dir/src" -c "$file" -o "$obj"
  objects+=("$obj")
done
ar rcs .scratch/voxel.a "${objects[@]}"
