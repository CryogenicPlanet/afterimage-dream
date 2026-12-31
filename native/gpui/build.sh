#!/bin/bash
# Build the shipping binary without the GPUI test harness and stage the
# macOS `.app` bundle or Linux `dist/` package beside this script.
set -euo pipefail
cd "$(dirname "$0")"
source ./env.sh
cargo build --release --locked
mkdir -p .scratch
stage=$(mktemp -d "$PWD/.scratch/package.XXXXXX")
trap 'rm -rf "$stage"' EXIT
name="Borrowed Sleep"
host_os="$(uname -s)"

if [[ "$host_os" == Darwin ]]; then
  bundle="$name.app"
  contents="$stage/$bundle/Contents"
  bin="$contents/MacOS"
  mkdir -p "$bin" "$contents/Resources" "$stage/Moongate.iconset"
  sips -s format png ui/moongate.svg --out "$stage/icon.png" >/dev/null
  for size in 16 32 128 256 512; do
    base="$stage/Moongate.iconset/icon_${size}x${size}"
    sips -z "$size" "$size" "$stage/icon.png" --out "$base.png" >/dev/null
    sips -z "$((size*2))" "$((size*2))" "$stage/icon.png" --out "$base@2x.png" >/dev/null
  done
  iconutil -c icns "$stage/Moongate.iconset" -o "$contents/Resources/Moongate.icns"
  cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleName</key><string>$name</string>
<key>CFBundleDisplayName</key><string>$name</string>
<key>CFBundleIconFile</key><string>Moongate.icns</string>
<key>CFBundleVersion</key><string>$(date +%Y%m%d%H%M%S)</string>
<key>CFBundleShortVersionString</key><string>0.1.0</string>
<key>CFBundleExecutable</key><string>after-the-vows</string>
<key>CFBundleIdentifier</key><string>wtf.cryo.afterthevows.gpui</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
else
  bundle=dist
  contents="$stage/$bundle"
  bin="$contents/bin"
  mkdir -p "$bin"
fi

r="$contents/Resources"
mkdir -p "$r/materials"
cp target/release/after-the-vows "$bin/"
chmod +x "$bin/after-the-vows"
cp -R ../wedding/anatomy/Wardrobe "$r/"
cp ../wedding/materials/*.{jpg,png,md} "$r/materials/"
cp ../wedding/vendor/FastNoiseLite.h "$r/"
cp "$VOWS_NATIVE_LIBS/effekseer/Effekseer-LICENSE.txt" "$r/"
cp "$VOWS_NATIVE_LIBS/qjs/quickjs.h" "$r/QuickJS-Notices.txt"
cp "$VOWS_NATIVE_LIBS/jolt/JoltPhysics-5.7.0/LICENSE" "$r/Jolt-LICENSE.txt"
cp "$VOWS_NATIVE_LIBS/nav/recastnavigation-1.6.0/License.txt" "$r/RecastNavigation-LICENSE.txt"

if [[ "$host_os" == Darwin ]]; then
  plutil -lint "$contents/Info.plist"
  codesign --force --sign - "$stage/$bundle"
  codesign --verify --strict "$stage/$bundle"
  if otool -L "$bin/after-the-vows" | grep -Eiq 'libswift|SceneKit'; then
    echo "Unexpected Swift or SceneKit runtime dependency" >&2
    exit 1
  fi
elif [[ "$host_os" == Linux ]]; then
  if [[ -f ui/moongate.svg ]]; then
    cp ui/moongate.svg "$r/moongate.svg"
  fi
  if command -v ldd >/dev/null 2>&1; then
    ldd_out="$(ldd "$bin/after-the-vows")"
    if printf '%s\n' "$ldd_out" | grep -Fq 'not found'; then
      echo "Unresolved shared library dependencies in $bin/after-the-vows:" >&2
      printf '%s\n' "$ldd_out" | grep -F 'not found' >&2
      exit 1
    fi
    if printf '%s\n' "$ldd_out" | grep -Eiq 'libswift|SceneKit'; then
      echo "Unexpected Swift or SceneKit runtime dependency" >&2
      exit 1
    fi
  fi
fi

# Replace our generated artifact only once the new copy is complete.
if [[ -e "$bundle" ]]; then mv "$bundle" "$stage/previous"; fi
if ! mv "$stage/$bundle" "$bundle"; then
  if [[ -e "$stage/previous" ]]; then mv "$stage/previous" "$bundle"; fi
  exit 1
fi
printf 'Built %s/%s\n' "$PWD" "$bundle"
