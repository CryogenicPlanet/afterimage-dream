# Dream scenery

A small procedural library from After the Vows. Build furniture, lights, costumes' surroundings, plants, water, vehicles and working photographic props in memory. This library does not make human bodies. The neighbouring People kit contains skinned actors.

## Try it

Use the pinned Cargo lockfile and Blood 0.0.25. Set `BLOOD` to an absolute executable path, put `blood` on PATH, or run the setup script once on an Apple silicon Mac. The script installs the verified release, tools and standard library in a local cache. Tests and generation work offline once dependencies are cached.

```sh
./get-blood.sh
cargo test --locked --tests
SCENE_OUT=/tmp/studio cargo run --locked --example studio -- car chair tree fountain flame camera train examples/orrery.json
```

The example draws a contact-shadow study with wgpu. Images go to the chosen folder. Other controls include `SCENE_SEED`, `SCENE_GRAVITY` from 0 to 4, `SCENE_TIME` in seconds, `SCENE_AZIMUTH` in degrees, `SCENE_ELEVATION` for the eye vector, `SCENE_ZOOM`, target `SCENE_X`, `SCENE_Y`, `SCENE_Z` and `SCENE_FAR=1`.

## Use it

Add this folder as a Cargo path dependency named `dream_scenery`. Call `build(kind, seed, gravity, detail)` or keep a `Library` alive and use `get` for memory-bounded shared templates. A seed is stable per instance. Decide it once, store it with the placement and use the same value when restoring an object. Blood sets dimensions and variation and computes the canopy, free streams and wick positions. Rust builds indexed meshes and collision boxes. Use `asset.placed_boxes(origin, yaw_radians, scale)` for the world boxes of the same instance. Bodies are in metres, +Y up, +Z front. The pivot is normally at the floor. Hanging fixtures start at their lowest point. The repeating roof bays place pillars along the back edge and rely on the next bay to support their forward edge. Finish the last bay at the end wall.

| Family | Generator names |
| --- | --- |
| Hotel | chair, table, rug, runner, door, bell |
| Lighting | candelabra, candle, chandelier, sconce, clock, safelight |
| Garden | tree, waterfall, fountain, greenhouse |
| Travel | car, train, suitcase, camera, bench, concourse |
| Studio | prints, enlarger, mirror, cabinet, rangefinder |
| Performance | microphone, piano |

Each of the 29 kinds uses the same seed and dimensions at every detail level. The [piano](src/piano.rs) has key and seat positions for fitting hands and feet. The tripod camera and handheld rangefinder are separate assets. [Vista](src/vista.rs) provides an instanced hillside town outside the playable floor.

For a destructible wall, pass the panel width, height, thickness and local circles to [`cutout::partition`](src/cutout.rs). The origin is the bottom centre. It returns a mesh for the surviving surface and reveals, plus a list of conservative collision boxes in the same coordinate system. Commit the visual and physical representations together. Replan the affected routes on success. Check sight through a peephole separately from the clearance needed to walk through it. Keep the uncut wall dimensions and the list of circles to rebuild it or restore it exactly.

Use `jamb` and `leaf` to animate a door, or `stand` and the five `wick` sockets to detach individual tapers. Odd seeds on a cabinet show the open drawer. Every part supplies sRGB color, roughness, metalness, emission, explicit position, normal and UV values and triangle indices. The supplied WGSL library `MATERIALS` expects linear lighting. Pass `material_id` to `scenery_motion` in vertex and shadow passes, `surface_tint` before lighting and `scenery_finish` afterwards. Draw translucent batches after opaque ones. The studio example uses an analytic light environment. A scene renderer can replace reflections and the contact-sheet texture using its own camera passes.

## Let a model invent an object

`Design::parse(text)` followed by `design.generate(detail)` in `dream_scenery::design` builds a new mesh from bounded shape data. See [the orrery](examples/orrery.json). Each piece takes a finish, a form, and optional `at`, `angles` (degrees about X, Y, Z), `color` (six hex digits), `orbit` and `repeat` (radial copies). Boxes and ovals take full size. A ring starts horizontally, a turned profile is a list of radius/height pairs, and a tube takes a path of XYZ points, radius and optional tip radius. A malformed piece rejects the entire edit. Check clearance, resource budgets and host permissions before installing it. The object must fit inside a 10 by 7 by 10 metre volume above ground. There are limits of 24 KiB per design, 48 source pieces, 192 expanded instances and 105,000 triangles.

The design describes physical form. Assign interactions, animations and simulation rules separately. Use explicit simulation code for actuators, NPCs, fire and water. Water streams use bounded ballistic paths, splash impacts and shader droplets. They do not conserve a fluid volume. New shapes can be invented quickly, but the library cannot infer arbitrary mechanics or create a production character from text.

For a spatial flame field append `FIRE` to your WGSL module. Call `march_flame` on the outward facing front of the cell with a local point, a direction towards the eye, time, the persistent cell identity and a positive step count. Only the simulation can provide burning locations. Discard extinguished volumes and reduce sampling for distant cells.
For a live model, include `CRAFT_INSTRUCTIONS` in its world-edit tool description. Append `CRAFT_JS` to the isolated in-memory script after defining `w.props`. The script emits the same JSON shapes. In particular `spindle(start, end, bands)` turns a row of sections about one shared axis with caps and edge bevels. This is useful for glass, sleeves, metal trim and end fittings which would otherwise need separate orientation math. For angled equipment, use the same section list in `mounted("wood",1.25,0.8,35,180,bands)`. Its legs meet a swivel with 35° elevation, facing toward −Z. The host receives ordinary geometry with the same contact validation. Validate the complete result before publishing it or replying to the model.
