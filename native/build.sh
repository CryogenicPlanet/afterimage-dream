#!/bin/bash
set -eu
cd "$(dirname "$0")"
mkdir -p .scratch
if ! test -x .scratch/blood; then
  (cd .scratch
   url=https://github.com/anomalyco/blood/releases/download/v0.0.25
   f=blood-0.0.25-macos-arm64.tar.gz
   curl -fsSL "$url/$f" -o "$f"
   curl -fsSL "$url/SHA256SUMS.txt" | grep "$f" | shasum -a 256 -c -
   tar xzf "$f")
fi
mkdir -p .scratch/qjs
if ! test -f .scratch/qjs/q.o; then
  (cd .scratch/qjs
   curl -fsSL https://github.com/quickjs-ng/quickjs/releases/download/v0.19.0/quickjs-amalgam.zip -o q.zip
   echo '755a7a2f1c432402e31d7b7e903be09ce30d73a3be6ed4c9f219e1c0621946c7  q.zip' |shasum -a 256 -c -
   unzip -oq q.zip
   clang -O2 -c quickjs-amalgam.c -o q.o)
fi
clang -O2 -I.scratch/qjs -c Rules.c -o .scratch/rules.o
(cd station
 ../.scratch/blood check
 ../.scratch/blood test
 ../.scratch/blood build . --emit staticlib --emit-header ../.scratch/station.h -o ../.scratch/libstation.a)
bundle="Night Service.app"
name=NightService
identifier=wtf.cryo.nightservice
case "${1:-}" in
  --input-test|--test|--snapshot)
    name=NightServiceChecks
    bundle=".scratch/$name.app"
    identifier="$identifier.checks";;
  "") ;;
  *) echo "Expected --input-test, --test or --snapshot" >&2; exit 2;;
esac
app="$bundle/Contents"
mkdir -p "$app/MacOS"
mkdir -p "$app/Resources"
cp -R roles bridge.py assets rules.js "$app/Resources/"
cat >"$app/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleVersion</key><string>$(date +%Y%m%d%H%M%S)</string>
<key>CFBundleExecutable</key><string>$name</string>
<key>CFBundleName</key><string>$name</string>
<key>CFBundleIdentifier</key><string>$identifier</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
cp .scratch/qjs/quickjs.h "$app/Resources/QuickJS-Notices.txt"
swiftc -import-objc-header Rules.h Rules.swift Environment.swift Routine.swift Journal.swift .scratch/qjs/q.o .scratch/rules.o main.swift Agent.swift Station.swift .scratch/libstation.a -o "$app/MacOS/$name"
codesign --force --sign - "$bundle"
if [[ $# -gt 0 ]]; then exec "$app/MacOS/$name" "$1"; fi
