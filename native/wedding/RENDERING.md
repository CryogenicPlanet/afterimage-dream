# After the Vows rendering

Blood owns reception rules. The native macOS host owns scene traversal, character animation, input and rendering. Keep the game state independent of the graphics API. [Blood's GPU package](https://github.com/anomalyco/blood/blob/v0.0.25/pkg/gpu/README.md) leaves the actual driver to the host. [Blood Tetris](https://github.com/varyform/blood-tetris) uses a native Metal host. [Bitey's Rover and Skirmish](https://github.com/tinrab/bitey/tree/HEAD/examples) use [SDL3 and wgpu-native](https://github.com/tinrab/bitey). [Systole](https://github.com/gensprite-org/systole/blob/HEAD/DESIGN.md) describes a separate graphics host as well.

## Point field

PointField.swift generates two static batches. Each uses two little-endian float32x4 streams with a 16-byte stride. The first holds world position in metres (Y up, W = 1). The second holds linear HDR RGB and signed world diameter. Negative diameter enables airborne drift. Diameters at least 0.19 metres in magnitude use a soft halo. Use additive blending with depth testing and depth writes disabled for the points. Opaque geometry supplies depth.

Prism.metal draws native points. Prism.wgsl expands each instance to two triangles with the same projected diameter, falloff and motion. Camera data is an 80-byte uniform containing a column-major view-projection matrix, viewport width and height in pixels, vertical projection scale and time in seconds. The fixture stores all position batches followed by all colour batches. Divide the file length by 32 for the instance count.

Run from native on macOS with Xcode and its Metal toolchain installed.

```sh
wedding/build.sh --test --bench
python3 -m venv .scratch/wgpuenv
.scratch/wgpuenv/bin/pip install wgpu==0.33.0
.scratch/wgpuenv/bin/python wedding/check_field.py
```

The first test checks routes, interaction, distrust and the native point layer. It reports median snapshot wall time including readback over 15 samples per setting. The second draws the exported buffers offscreen and checks pixel coverage. To exercise another GPU, copy the fixture to .scratch/points.bin there and run the Python test with a supported wgpu adapter. This tests only the point field. Porting the game still requires a window and input host, scene mesh rendering, lighting, depth and postprocessing. Target Vulkan or D3D12 on NVIDIA hardware. CUDA could produce point buffers later if simulation becomes expensive.

## Local generators

The native host creates props offline in metres with Y up. The origin is the centre of the ground contact patch. Assets.spawn caches a bounded set of masters and clones them. Cars and luggage face negative Z. A summoned variant comes from the dream seed and original placement so removing and restoring a prop preserves the design.

- Motor builds three roof profiles from surface patches with separate glass, coachwork, hardware, wheels and lamps. Luggage assembles hard shells, ribs, hardware and casters.
- Joinery divides a span into bays and locates the lights from the same spacing. The editable garage partition clips its own mouldings against the voxel skin on each face. Its remaining strips drive player collision and Jolt.
- Register new names in Assets, add their footprint to Catalog and exercise placement, removal and restoration with a loose object already in motion. Render from an ordinary approach and from touching distance. Human characters use the separate Cast and Anatomy pipeline.
- Architect scripts support create("car",x,z), create("wall",x,z), create("case",x,z), removeProp("wall",x,z) and undoRemoval(). Removal finds the closest matching summoned prop by spawn location. Reinstating a removed dynamic prop drops it again. The original hotel and parked cars are fixed scenery.

Run the integrated checks with DREAM_SEED=1737324 wedding/build.sh --test --world --seeds --gpu. The facade, screen, passage, cars and bags PNGs under .scratch are repeatable visual checks. The additional --live option contacts the locally configured agents.

## Fountain

Water.swift shares one clock and three basin grids across fountain instances. Basin.swift advances a damped linear wave equation with reflecting edges, driven at the 12 landing points on each tier. A linear texture carries signed surface slopes to SceneKit. The air phase uses curved translucent streams, impact spray and a single additive Metal point batch for the fine droplets. Gravity changes the rate and arc height, with a cap on the extra lift. The paths remain aimed at the bowls. There is no volume transfer, overflow or collision with moving objects.

The --world checks save fountain, plume and fountain-low views and exercise the wave field at multiple gravity scales. The same run captures the buffet, tree and wick views from saved gameplay poses.

## Building for arbitrary dream requests

The Architect selects a supported generator and supplies intent, position and parameters. The engine owns geometry, physical state, timing and the resulting facts. An announcement by itself is rejected for physical requests. Unsupported geometry fails validation. The current catalog is finite.

Use a new generator family when the motion or contact model changes. Reuse a family for differences in style, scale and seed.

| Family | Construction | Runtime evidence |
| --- | --- | --- |
| Architecture | Fit bays to spans, subtract openings, attach trim to remaining surfaces | The same opening admits the camera, a body and a planned route |
| Articulated creature | Sweep tapered sections along a spine, attach limbs to joints and span ribs with membrane patches | Sample the entire pose envelope, check silhouette and wing clearance, mount highlights in joint space |
| Combustion | Resolve the fuel surface and simulate the ignition event before rendering the flame front | Falling, impact and burning are separate. Light, smoke, embers and witnesses share the actual contact point |
| Precipitation | Advect particles in world space, classify sheltered surfaces, accumulate deposits | Wind changes drift, gravity changes arrival, shelter blocks accumulation and snow melts |
| Fountain | Solve the basin response at fixed resolution, then sample flight paths and impact spray | Impacts and wave sources coincide across gravity settings |

For a new family, start with one reproducible scene. Record the seed, view, request and applied operation. Check a near view, normal approach, side silhouette and peak animation poses. Exercise deletion, restoration, unrelated edits and restart. Budget simultaneous instances separately from triangle count. Mesh sharing helps static furniture, while animated creatures also cost joint updates and draw calls.

The first dragon is a hovering visual actor with a three-instance budget. It uses a clear sightline for quick placement and a separation check between dragons. Full swept-volume collision, creature decision making and flight navigation are future work. The snow field covers the hotel terrace. To generalize that field across generated venues, derive an exposure map from the same roof and terrain geometry used for collisions.

The world checks capture dragon, dragonHall, pursuit, snow, carpetFire and tableFire in the native scratch directory. The pursuit checks also exercise a dodge, obstruction during a swing, three impacts and reset.


## Fixtures and fire

The Architect and a sprint collision both release the same Jolt compound body. When the frame tips past the cup retention angle, the five candles become independent cylinders. Each starts with the frame's orientation, angular velocity and linear velocity at its own centre. Wicks heat dry fuel only while close enough. The stand and wax remain in the world after extinguishing. Restoring an unoccupied stand removes its fragments and leaves the fabric damage intact.

The game runs a separate surface heat simulation at 20 Hz. Register a FuelSurface when placing a combustible horizontal surface. The runner and four round tablecloths each have 12.5 cm cells with heat, fuel and moisture. Burning cells heat their neighbours, with some variation from wind and the material. Each patch burns out as its fuel runs out. A wet strip interrupts spread. Heat does not jump gaps or transfer between separate surfaces. There is no structural combustion or smoke injury. An explicitly conjured flame away from fabric uses its own limited fuel.

Metal reads these cells for scorch marks, embers and flame motion. Navigation avoids hot cells while the fire moves. The game log records ignitions, fallen stand positions, burning cell counts and cumulative damaged area. The world checks save tipping, carpetFire, spread, front, embers and scorch views, and check wet fabric, gravity changes, collision, deletion, restoration and burnout.
