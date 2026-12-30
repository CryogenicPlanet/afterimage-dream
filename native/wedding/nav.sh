#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
dir=.scratch/nav
mkdir -p "$dir"
root=$dir/recastnavigation-1.6.0
if [[ ! -f "$root/License.txt" ]]; then
  curl --retry 3 -fsSL https://codeload.github.com/recastnavigation/recastnavigation/tar.gz/refs/tags/v1.6.0 -o "$dir/nav.tar.gz"
  echo "d48ca0121962fa0639502c0f56c4e3ae72f98e55d88727225444f500775c0074  $dir/nav.tar.gz" | shasum -a 256 -c -
  tar -xzf "$dir/nav.tar.gz" -C "$dir"
fi
lib="$dir/libNavigation.a"
for src in "$root"/Detour/Source/*.cpp wedding/NavBridge.cpp; do
  file=$(basename "$src" .cpp)
  obj="$dir/$file.o"
  if [[ "$src" -nt "$obj" || wedding/nav.sh -nt "$obj" || wedding/NavBridge.h -nt "$obj" ]]; then
    clang++ -std=c++17 -O2 -I"$root/Detour/Include" -c "$src" -o "$obj"
  fi
  objects+=("$obj")
done
ar rcs "$lib" "${objects[@]}"

if [[ "${1:-}" == --test ]]; then
  cat > "$dir/main.swift" <<'SWIFT'
typealias Point = SIMD2<Double>
let start = Point(-4,0), end = Point(4,0)
var open = Set(0..<97*69)
let all = Navigation(open:open)
precondition(all.path(start,end)==[end])
precondition(all.path(start,start)==[])
for z in 0..<69 { open.remove(z*97+48) }
precondition(Navigation(open:open).path(start,end)==nil)
open.insert(40*97+48)
let route = Navigation(open:open).path(start,end)!
print(route)
precondition(route.first==end && route.count>=3 && route.contains(where:{$0.y>=3}))
precondition(Navigation(open:[0,98]).path(Point(-24,-17),Point(-23.5,-16.5))==nil)
precondition(Navigation(open:[]).path(start,end)==nil)
precondition(Navigation(open:[0]).path(Point(-24,-17),Point(-24,-17))==[])
SWIFT
  swiftc -import-objc-header wedding/NavBridge.h wedding/Navigation.swift "$dir/main.swift" "$lib" -lc++ -o "$dir/check"
  "$dir/check"
fi
