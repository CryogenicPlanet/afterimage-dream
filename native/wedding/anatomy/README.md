# Rebuilding the character library

Ordinary game builds copy the ready-to-use `Wardrobe/` folder. No network connection, Python package installation or avatar service is needed to play.

## Change the cast

Use a dedicated source cache for the optional authoring step. The source archives and garment data are several hundred MB. Download once. Run these commands in the folder containing this file.

```sh
uv venv --python 3.12 .venv
uv pip install --python .venv/bin/python numpy==2.5.5 pillow==13.0.0 scipy==1.18.1
.venv/bin/python fetch.py .sources
.venv/bin/python build.py .sources --output NewWardrobe
```

`fetch.py .sources --check` verifies the source files without downloading anything. Pass `--offline` to unpack an existing verified cache. The pinned URLs and hashes live in `sources.json`. The expected data includes matching MPFB hm08 geometry, macro targets, game weights, clothing bindings, an eye model and the two animation sources. If an upstream file changes, verify provenance, version, rig and license before changing its hash. See [the credits](Wardrobe/CREDITS.md).

Each tuple in `CAST` in `build.py` selects height, MakeHuman adult morph weights, build, age, clothing ID, hairstyle and eye color. Even slots use the feminine fit and motion reference, odd slots the masculine fit. The first two provide reference skeletons for retargeting. Keep the native actor IDs aligned with the role bindings. Keep a copy of the old library for visual comparisons. Copy `Wardrobe/CREDITS.md` into a new output folder and update it for changed assets.

## Runtime layout

- The versioned `index.json` supplies parent indices, absolute bind pivots and per-actor materials. Its 33 body and hand joints are followed by six small facial controls. All bone translations are in metres.
- `actorNN.mesh` stores one 56-byte little-endian record per vertex. Float32 position, normal, UV and four weights occupy offsets 0, 12, 24 and 32. Four UInt16 joint indices start at 48. UInt16 triangle lists follow in material order. Keep separate tightly packed bone weight and index sources for SceneKit. Share the geometric data, instantiate the skeleton for each person.
- `movement.json` indexes `movement.bin` in 16-byte vectors. Each frame has local XYZW quaternions in bone order and one root XYZ offset with padding. Interpolate rotations with shortest-arc slerp. Use the captured stride for the walk. The root translation has no net travel.
- For gestures, apply movement first, then solve for hand targets in the shoulder parent's coordinate system. Apply each elbow relative to the rotated upper arm. Attach the prop to the same grip and inspect it in the rendered image.
- In After the Vows, `wedding/build.sh --test --people --situations --gpu` captures close-ups, gait, the toast and the paired hold. The original bug passed a joint-distance test while the rendered body remained in the bind pose. Verify both the model and the action after changing the importer.
