#!/bin/bash
# Re-bake the bundled Material Maker maps on macOS. No runtime network dependency.
# Requires ImageMagick 7 and FFmpeg with OpenEXR support.
set -euo pipefail
dest=$(cd "$(dirname "$0")" && pwd)
work="$dest/../../.scratch/maker"
mkdir -p "$work"
cd "$work"
work=$(pwd -P)
repo=RodZill4/material-maker
revision=7d6daae3c74c09720afe4138ce09699ab3591ce1 # 1.8
if [[ ! -f material_maker_1_8.dmg ]]; then
  curl -fsSL --retry 3 "https://github.com/$repo/releases/download/1.8/material_maker_1_8.dmg" -o material_maker_1_8.dmg
fi
for graph in stone_wall marble; do
  curl -fsSL --retry 3 "https://raw.githubusercontent.com/$repo/$revision/material_maker/examples/$graph.ptex" -o "$graph.ptex"
done
shasum -a 256 -c - <<'SUM'
2549aa9c18b71550355b752e03a1afd5a199dc7f56eafb371c06b721182ef3d8  material_maker_1_8.dmg
82809773150ab18a70ed5c38885be2b501cd65fe30f859cbb3c176c40f2c969f  marble.ptex
32ef1d71952d860d52a1db65c8eb9ed12af556b06e896baedfb602fe13286e85  stone_wall.ptex
SUM
out=$(mktemp -d "$work/bake.XXXXXX")
hdiutil attach -readonly -nobrowse -mountpoint "$work/volume" material_maker_1_8.dmg
trap 'hdiutil detach "$work/volume"' EXIT
# Keep the Metal renderer alive. Godot headless mode disables it.
open -gj -n -W "$work/volume/Material Maker.app" --stdout "$out/export.log" --stderr "$out/errors.log" --args   --position -12000,-12000 --export-material --target Blender -o "$out" "$work/stone_wall.ptex" "$work/marble.ptex"
for graph in marble stone_wall; do
  for type in albedo normal; do
    magick "$out/${graph}_${type}.png" -alpha off -resize 1024x1024 -strip PNG24:"$out/maker_${graph}_${type}.png"
  done
  ffmpeg -loglevel error -i "$out/${graph}_rough.exr" -vf 'extractplanes=r,scale=1024:1024,format=gray' -frames:v 1 "$out/maker_${graph}_rough.png"
done
cp "$out"/maker_*.png "$dest/"
