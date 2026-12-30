#!/bin/bash
set -eu
cd "$(dirname "$0")/.."
if ! test -x .scratch/blood || ! test -f .scratch/qjs/q.o; then ./build.sh; fi
(cd wedding/sim && ../../.scratch/blood test && ../../.scratch/blood build . --emit staticlib --emit-header ../../.scratch/wedding.h -o ../../.scratch/wedding.a)
clang -O2 -I.scratch/qjs -c Rules.c -o .scratch/wjs.o
bash wedding/jolt.sh
bash wedding/voxel.sh
bash wedding/nav.sh
bash wedding/effekseer.sh
clang -O3 -fwrapv -c wedding/Wind.c -o .scratch/wind.o
name=AfterVows
bundle="After the Vows.app"
if [ "$#" -gt 0 ]; then name=VowChecks; bundle=".scratch/$name.app"; fi
app="$bundle/Contents"
mkdir -p "$app/MacOS" "$app/Resources"
xcrun metal -c wedding/Prism.metal -o .scratch/Prism.air
xcrun metallib .scratch/Prism.air -o "$app/Resources/Prism.metallib"
cp .scratch/jolt/JoltPhysics-5.7.0/LICENSE "$app/Resources/Jolt-LICENSE.txt"
cp .scratch/nav/recastnavigation-1.6.0/License.txt "$app/Resources/RecastNavigation-LICENSE.txt"
cp .scratch/effekseer/{Burst.efkefc,Effekseer-LICENSE.txt} "$app/Resources/"
cp .scratch/voxel-LICENSE.md wedding/vendor/FastNoiseLite.h wedding/materials/*.jpg "$app/Resources/"
cp wedding/materials/maker*.png wedding/materials/maker-LICENSE.md "$app/Resources/"
cp -R wedding/anatomy/Wardrobe "$app/Resources/"
cp bridge.py wedding/missions.json wedding/situations.json wedding/world.js .scratch/qjs/quickjs.h "$app/Resources/"
cat >"$app/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleVersion</key><string>$(date +%Y%m%d%H%M%S)</string>
<key>CFBundleExecutable</key><string>$name</string>
<key>CFBundleName</key><string>$name</string>
<key>CFBundleIdentifier</key><string>wtf.cryo.$name</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
swiftc -O -j 6 -import-objc-header wedding/API.h wedding/*.swift Agent.swift .scratch/qjs/q.o .scratch/wjs.o .scratch/wedding.a .scratch/wind.o .scratch/jolt/libVowsJolt.a .scratch/voxel.a .scratch/nav/libNavigation.a .scratch/effekseer/libFX.a -lc++ -o "$app/MacOS/$name"
codesign --force --sign - "$bundle"
if [ "$#" -gt 0 ]; then exec "$app/MacOS/$name" "$@"; fi
