#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
dir=.scratch/effekseer
sdk="$dir/EffekseerForCpp1.80.8"
mkdir -p "$dir"
if ! test -f "$sdk/src/Effekseer/Effekseer.h"; then
  curl -fsSL --retry 3 https://github.com/effekseer/Effekseer/releases/download/1808/EffekseerForCpp1.80.8.zip -o "$dir/sdk.zip"
  echo "4206c2b3704fee9f84331e18c7f80d061f7989910b1fada82c7857b2b5efc035  $dir/sdk.zip" | shasum -a 256 -c -
  unzip -qo "$dir/sdk.zip" -d "$dir"
fi
cp "$sdk/Examples/Resources/Laser01.efkefc" "$dir/Burst.efkefc"
cp "$sdk/LICENSE.txt" "$dir/Effekseer-LICENSE.txt"
if [[ ! "$dir/libFX.a" -nt wedding/FXBridge.cpp || ! "$dir/libFX.a" -nt wedding/FXBridge.h || ! "$dir/libFX.a" -nt wedding/effekseer.sh ]]; then
  cmake -G Ninja -S "$sdk" -B "$dir/build" -DCMAKE_BUILD_TYPE=Release -DBUILD_EXAMPLES=OFF -DBUILD_METAL=OFF -DBUILD_GL=OFF
  cmake --build "$dir/build" --target Effekseer --parallel 8
  clang++ -std=c++17 -DNDEBUG -O2 -I"$sdk/src/Effekseer" -c wedding/FXBridge.cpp -o "$dir/bridge.o"
  xcrun libtool -static -o "$dir/libFX.a" "$dir/bridge.o" "$dir/build/src/Effekseer/libEffekseer.a"
fi
if [[ "${1:-}" == "--test" ]]; then
  clang++ -std=c++17 wedding/fx/check.cpp "$dir/libFX.a" -o "$dir/check"
  "$dir/check" "$dir/Burst.efkefc"
fi
