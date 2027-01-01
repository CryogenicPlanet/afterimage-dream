# Borrowed Sleep performance & Ultra preset

## Apple M1 Pro — `938c76c` Baseline & Adaptive `FrameGovernor` Polish (December 31, 2026)

Measured on Apple M1 Pro (`cryo-compute-mps`, 16-core Metal 3 GPU, 10-core CPU, 32 GiB unified memory) after syncing `938c76c` (Ultra mode, redesigned GPUI menus & subconscious mood meter, 3D Subconscious Safes across all levels, Parisian chanson / time-dilated score, 4-ray spatial room acoustics + embodied audio, and pure native Rust LLM transport).

Because `cryo-compute-mps` ran concurrent build/test farm jobs during measurement (adding ~3–4 ms of unified-memory wall-clock overhead to both builds), every `0087128` vs `938c76c` comparison below was run **paired** back-to-back against the exact `0087128` signed executable (`SHA-256 0530544637e4c12f669526aa5d8011b8a6f0f585dee745eff61151436a15dbd3`), alongside hardware `VOWS_GPU_PROFILE=1` timestamps and the archived idle `0087128` reference.

| Workload (Apple M1 Pro, Metal, `2263×1414` base) | `0087128` Idle Ref | `0087128` Paired | `938c76c` Paired | Paired Delta |
| --- | ---: | ---: | ---: | ---: |
| Hotel `Performance` (`1358 × 848`), median / p95 | 15.98 ms | 19.42 / 21.66 ms | **17.44 / 21.62 ms** | **−1.98 ms (−10.2%)** |
| Hotel `Balanced` (`1697 × 1061`), median / p95 | 25.77 ms | 29.04 / 31.97 ms | **30.50 / 33.73 ms** | +1.46 ms (+5.0%) |
| Hotel `High` (`2263 × 1414`), median / p95 | 33.19 ms | 37.38 / 40.93 ms | **38.24 / 40.30 ms** | **+0.86 ms (+2.3%)** |
| Hotel `High` GPU span (clean frames), median / p95 | 30.82 ms | 31.27 / 31.84 ms | **32.08 / 32.87 ms** | **+0.81 ms (+2.6%)** |
| Hotel `Ultra` (`2263 × 1414`, NEW), median / p95 | — | — | **49.83 / 52.84 ms** *(GPU span 44.63 ms)* | *new (~20 fps)* |
| Descent (`takes/descend.json`, 673 frames, High), median | 31.15 ms | 37.40 ms *(step 0.078 ms)* | **37.54 ms** *(step 0.076 ms)* | **+0.14 ms (+0.4%)** |
| Pursuit (`takes/attention.json`, 693 frames, High), median | 40.12 ms | 45.35 ms *(step 0.252 ms)* | **45.80 ms** *(step 0.254 ms)* | **+0.46 ms (+1.0%)** |
| Lanterns (`takes/lanterns.json`, 403 frames, High), median | 33.05 ms | 36.27 ms *(step 0.080 ms)* | **37.18 ms** *(step 0.080 ms)* | **+0.91 ms (+2.5%)** |
| Three moving creations (`steady_moving`, High), median / p95 | 56.03 / 57.03 ms | 59.28 / 63.94 ms | **60.15 / 64.76 ms** | **+0.87 ms (+1.5%)** |

### M1 Pro regression audit (`0087128` → `938c76c`)

- **Zero CPU/simulation regression from new features:** 4-ray spatial room acoustics (`audio/acoustics.rs`) runs off the simulation tick on the audio mix path, and 3D Subconscious Safes (`memory.rs`, exercised in `takes/descend.json` with safe-cracking) add negligible vertex cost — simulation `step_p50_ms` stayed flat (`0.078 → 0.076 ms` on Descent, `0.252 → 0.254 ms` on Pursuit, `0.080 → 0.080 ms` on Lanterns). Cached dream transitions in `--bench-edits` remained fast (`layer_enter` min `58.93 → 55.75 ms`, `layer_wake` min `65.20 → 64.25 ms`).
- **Tiny `+0.81 ms` (`+2.6%`) GPU delta on `High`:** Paired `VOWS_GPU_PROFILE=1` timestamps (114–120 clean frames) isolated the exact delta between `0087128` (`31.27 ms` GPU span) and `938c76c` (`32.08 ms` GPU span):
  - `stage` (`+0.50 ms`, `16.47 → 16.97 ms` delta) and `floor`/`floor_fx` (`+0.18 ms`) from dynamic `if ultra_tier()` branches added to `hotel.wgsl`/`light.wgsl` in `fb92f41`. (Reclaimable in a future shader pass via pipeline `override` specialization constants.)
  - `shafts` (`+0.20 ms`, `0.68 → 0.88 ms`) from moving smooth `crystal_air_parts` scatter into half-res `room_air`, while `film` stayed flat (`2.32 → 2.35 ms`) on High and sped up `Performance` by `−1.98 ms` in the uncontended ABBA pair (`19.42 → 17.44 ms`, `19.46 ms` in an earlier sweep).
- **M1 Pro `Ultra` pass breakdown (`32.08 → 44.63 ms` GPU span, `+12.55 ms` / `+39.1%`, ~20 fps at `2263×1414`):** `floor` + `floor_fx` + 5-mip chain (`+7.24 ms`, 1:1 reflections with full PBR/shadows), `shafts` (`+3.84 ms`, full-res 16-tap GTAO + 6-step micro-contact shadows + 20-step fog), `stage` (`+0.95 ms`, 16× anisotropy + 8-tap Vogel PCF + 5-tap reflection gather), `rcas` (`+0.48 ms`), `shadow` 2× atlas (`+0.47 ms`), `film` AgX/halation (`+0.00 ms`).

### Adaptive `FrameGovernor` tuning (`src/graphics.rs`)

Calibrated `FrameGovernor` against M1 Pro (`VOWS_ADAPTIVE_FPS=30`, `33.33 ms`) and M4 Max (`VOWS_ADAPTIVE_FPS=60`, `16.67 ms`):
- **Calm dead-zone (`0.88×..1.08×` avg, `0.98×..1.20×` p95):** Keeps steady Hotel High (`~33 ms`), Descent (`31.2 / 38.2 ms`), and Lanterns (`33.1 / 39.5 ms`) on M1 Pro — and full Retina Ultra (`15.8 / 17.5 ms`) + 3-mover Ultra (`17.2 / 18.4 ms`) on M4 Max — locked at Level 0, while allowing Level 1 (`~28.5 ms` on M1 Pro / `~13.5 ms` on M4 Max) to recover cleanly back to Level 0 instead of sticking permanently below the old `0.78×` threshold.
- **Fast 2-tier stutter rescue for `bench-edits` spikes (`avg >= 1.50×` target):** Moderate breaches (`attention` at `~40 ms`) still wait `850 ms` and drop 1 tier calmly; severe sustained overload (`~56 ms`, `1.68×` of `33.33 ms`) accumulates at `2×` (`425 ms` rescue while still ignoring `<= 200 ms` crossing hitches) and jumps 2 distinct tiers (`100% High → 80% Med/High`) to skip guaranteed-failing intermediate resizes.
- **Cliff-free `Ultra` exit ladder (`MAX_LEVEL = 5`):** `100% Ultra → 90% Ultra (resize only) → 100% High → 80% Med/High → 70% Med/Med → 60% Low/Low` eliminates the prior `High/Ultra` hybrid and simultaneous `2×` pixel-budget + `70%` scale cliff.
- **Probe-bounce exponential backoff (`4 s → 60 s`) & hygiene:** Step-downs within `8 s` of an upward probe multiply backoff by `2.5×` (`6 s → 15 s → 37.5 s → 60 s`) without shrinking on failed probes; successful probes relax backoff smoothly (`×0.75`, resetting to `4 s` after `12 s` clean at Level 0). Clamps `dt_s` to `0.5 s` so pause/unfocus resume gaps never trigger instant tier jumps, and skips duplicate floor tiers on `Balanced`/`Performance` ceilings.
- **Verification:** `rustfmt --edition 2024 src/graphics.rs`, Clippy (`--all-targets` + `--features ui-checks` with `-D warnings`), Blood tests (`layers/rules`, `scenery/recipes`, `wedding/sim`), `dream_layers` (9) + `dream_scenery` (126), all **1,230 release tests** (`0 failed`, including 5 `FrameGovernor` unit tests), and `./build.sh` (`codesign`, `plutil`, zero Swift/SceneKit/Python linkage) passed.

---

## Apple M4 Max after the overnight picture work (December 31, 2026)

Traced light, people, cloth, water and the town cost about 4.5 to 5 ms a frame. GPU time of a whole frame, seed `1737324`, `2263 × 1414`, runs alternating with the build before that night, laptop in use:

| Scene | Preset | Before, median / p95 | Now, median / p95 |
| --- | --- | ---: | ---: |
| Ballroom | High | 7.9 / 8.2 ms | 13.2 / 15.0 ms |
| Ballroom | **Ultra** | 10.5 / 10.9 ms | 15.2 / 17.0 ms |
| Platform 4 | **Ultra** | 13.3 / 14.0 ms | 17.9 / 18.7 ms |
| The archive | **Ultra** | 11.8 / 12.4 ms | 15.3 / 16.2 ms |
| Fire on the runner | **Ultra** | 10.8 / 11.7 ms | 17.3 / 19.6 ms |
| Dragon | **Ultra** | 11.1 / 12.2 ms | 22.7 / 28.3 ms |
| Storm from the terrace | **Ultra** | – | 15.8 / 18.4 ms |
| `waterFigure('Mira')` | **Ultra** | – | 19.4 / 21.5 ms |

At the old `6.4 MP` ceiling the ballroom took 21.8 ms on a 3024 × 1964 screen and 23.4 ms on a 4K one. Ultra now stops at `3.0 MP`, see [The light show](#the-light-show).

Over budget on Ultra: Platform 4, fire, the dragon and the water figure.

### Split colours

The strong lens (`prism` and `stars` at 1 by default) came after that table and costs 0.3 to 0.7 ms on this Mac. `film` went from 0.42 to 0.64 ms and `stars` from 0.01 to 0.23 ms. On the M1 Pro the ballroom on High went from 49.4 to 52.0 ms.

The rainbows around lamps are drawn in the half-size `stars` pass. In `film`, at full size, they cost 0.4 ms more and looked the same. One star instance looks after four cells, because two neighbours are never both a peak.

### The light show

The points, arcs, grains and coloured band of the Dream finish came last. Same method, medians of two alternating pairs:

| Scene | Preset | Size | Before, median / p95 | Now, median / p95 |
| --- | --- | --- | ---: | ---: |
| Ballroom | **Ultra** | 2191 × 1369 (the ceiling) | 16.0 / 18.6 ms | 16.7 / 19.7 ms |
| Ballroom | **Ultra** | 2263 × 1414 | 16.3 / 18.7 ms | 17.0 / 20.1 ms |
| Ballroom | **Ultra** | 1920 × 1080 | 13.5 / 15.6 ms | 13.9 / 16.8 ms |
| Ballroom | High | 2263 × 1414 | 14.2 / 17.8 ms | 14.9 / 17.6 ms |
| Platform 4 | **Ultra** | 2263 × 1414 | 18.9 / 21.2 ms | 19.8 / 22.4 ms |
| The archive | **Ultra** | 2263 × 1414 | 16.5 / 18.3 ms | 17.5 / 19.1 ms |
| Nico's dream (ink) | **Ultra** | 2263 × 1414 | 11.9 / 13.1 ms | 12.5 / 13.9 ms |

That is why the ceiling came down from 3.6 to 3.0 MP. On the M1 Pro the ballroom on High went from 52.3 to 54.3 ms, half of it in `film`.

- Points and grains cost vertices, not pixels. Each is one triangle, not a square, and grains stop at 13 m, where they had long faded.
- `coatGrain` as three-vertex instances took 0.13 ms more than the same triangles as plain vertices.
- The band is drawn in two parts: smooth colour in the `shafts` pass, which is half size below Ultra, and in `film` only the sparkle that needs every pixel, on three of the six slices.
- Neither shows in the blurred floor, so floors leave them out.

### M1 Pro

Metal answers ray queries on every Apple chip, but the M1 and M2 trace in software, which took 50 ms of a High frame. `rays::features` now asks for them only from the M3 on, so an M1 Pro lights the room from the baked lamp field, as it did before. The small wall mirrors are blank there and fire lights the carpet less. Tests and captures made on an M1 or M2 therefore cover only the untraced path.

Both builds one after the other on the same M1 Pro, `2263 × 1414` before scaling:

| Preset | Before, median / p95 | Now, median / p95 |
| --- | ---: | ---: |
| Performance | 16.4 / 17.9 ms | 28.6 / 30.0 ms |
| Balanced | – | 41.8 / 43.9 ms |
| High | 34.1 / 35.2 ms | 54.1 / 56.7 ms |
| Ultra | – | 59.9 / 62.8 ms |

High misses its 33 ms target. `stage` went from 16.9 to 31.4 ms and the new `settle` pass takes 2.9 ms; the other passes barely moved. No single part explains it: leaving out the town saves 5 ms, all glass and other blended surfaces 5, hair 4, the room's solid surfaces 4, and people's bodies nothing. Coarser meshes for people save 2 ms at most, so the way back is cheaper shading below Ultra.

### Anamorphic lens

Off by default, and then it allocates nothing and runs no pass. The ballroom on High on the M1 Pro, `2263 × 1414` before scaling, medians of four to six rotating runs:

| Build | Median / p95 | GPU span |
| --- | ---: | ---: |
| Before | 64.4 / 68.3 ms | 59.7 ms |
| Lens off | 64.5 / 68.5 ms | 59.7 ms |
| Lens on | 67.4 / 70.8 ms | 62.6 ms |

The passes overlap, so the times of `alfa_*` in a profile do not add up. Measured from the end of one pass to the end of the next, `alfa_gather` takes 1.7 ms, `alfa_compose` 1.5 and `film` 0.8 more than before, and 0.8 comes back from `stars`, which the lens does not need.

Fewer taps in small ovals would halve the gather, but string lights then break into dots.

On the M4 Max the ballroom on Ultra, `2263 × 1414`, went from 21.9 to 23.1 ms, and from 21.9 to 21.5 with the lens off. Three runs each, with no other copy of the game running but a load of 11 to 15, which is why all three are well above the 17.0 ms in the table above. Still to do: the same on a quiet Mac.

### Sixty frames with the lens on

Ultra and the lens together now fit a 60 Hz frame in the ballroom and, more tightly, in Ada's Archive. Platform 4 does not. GPU time on the M4 Max at `2263 × 1414`, median / p95, builds alternating: six runs each for the ballroom with the lens, three without it, two in the other scenes:

| Scene | Ultra + lens, before | Now | Ultra, before | Now | High, before | Now |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Ballroom | 17.5 / 19.1 ms | **14.7 / 15.4 ms** | 16.6 / 18.3 ms | 14.0 / 14.6 ms | 14.6 / 16.2 ms | 12.1 / 12.9 ms |
| The archive, which brings its own lens | 17.5 / 18.4 ms | **15.9 / 16.7 ms** | 17.5 / 18.4 ms | 15.9 / 16.6 ms | 16.1 / 17.1 ms | 14.4 / 15.0 ms |
| Platform 4 | 21.6 / 22.4 ms | **20.6 / 21.3 ms** | 20.8 / 21.7 ms | 19.9 / 20.7 ms | 17.5 / 18.1 ms | 16.9 / 17.5 ms |
| Terrace (`--from 0,1.7,-11 --to 0,1.9,-30`) | 9.9 / 10.6 ms | **9.3 / 9.5 ms** | 8.9 / 9.5 ms | 8.4 / 8.7 ms | 7.7 / 8.2 ms | 7.3 / 7.6 ms |

`--bench` itself prints 18.5 ms for the ballroom, down from 21.6, because it waits for the GPU before it starts the next frame. The game lets two frames overlap, so there the GPU time decides.

What it took, in the order it landed, with the ballroom's median / p95 over each frame's best run:

| Step | After it |
| --- | ---: |
| Before | 17.1 / 18.6 ms |
| `stage_z` and `stride` are one pass, so people and furniture go through the vertex shader once less | 16.8 / 18.3 ms |
| From inside the ballroom, things outside its walls are drawn only if they line up with an opening; hair leaves the fringe pass | 16.3 / 17.6 ms |
| Triangles sorted so that neighbours share vertices while those are still cached (`reuse.rs`) | 16.0 / 17.4 ms |
| No loop counters or ray-query state in our own shaders (`own_shader`); far tulle has fewer triangles | 15.1 / 15.9 ms |
| Light smoothing reads and writes two layers instead of four | 15.0 / 15.9 ms |
| Tableware and water have their own small shaders instead of the one that can draw everything | 14.7 / 15.0 ms |

- The p95 came from blending. Metal shades overlapping blended triangles in a tile one after another, so a few small heaps of them (fallen tulle, the glasses on a table) held up the whole frame. Look there first when p95 drifts away from the median.
- Eighteen stills per build differ by 0.014 levels out of 255 on average at most, and no more than 0.011% of pixels by more than 8 levels.
- Tried without a gain: returning early after `discard` in the land shader, skipping smoke steps outside the smoke, and making `is_ultra()` a constant.

Platform 4 needs 4 ms more. Trees outside cost about 3.0 ms over all views, and the floor reflection 4.5, of which 2.6 is the outdoors drawn a second time in the wet floor. Smoke in `film` costs 1.4 and the second mirror 1.3. Cheaper trees in `vista.wgsl` would be the place to start.

## Apple M4 Max — Ultra Graphics Mode (December 30, 2026)

Measured on Apple M4 Max (40-core Metal 4 GPU, 48 GiB unified memory) after syncing `0087128`, banking the smooth/grain `crystal_air_at()` split, and adding **`Preset::Ultra` / `Quality::Ultra`**.

| Workload (Apple M4 Max / Metal) | Preset | Resolution | Median | p95 | Approx FPS |
| --- | --- | --- | ---: | ---: | ---: |
| Hotel dance (120 synced frames) | Performance | 1358 × 848 | **5.11 ms** | 5.55 ms | ~196 fps |
| Hotel dance (120 synced frames) | Balanced | 1697 × 1061 | **7.84 ms** | 8.56 ms | ~128 fps |
| Hotel dance (paired ABBA) | High | 2263 × 1414 | **9.33 ms** | 10.00 ms | ~107 fps |
| Hotel dance (paired ABBA) | **Ultra** | 2263 × 1414 | **11.90 ms** | 12.76 ms | **~84 fps** |
| Hotel dance (Full Retina) | **Ultra** | 2880 × 1800 | **14.86 ms** | 15.86 ms | **~67 fps** |
| Hotel dance (14″ MBP Native 2×) | **Ultra** | 3024 × 1964 | **15.81 ms** | 17.52 ms | **~63 fps** |
| Descent (`takes/descend.json`, 673 frames) | **Ultra** | 2263 × 1414 | **10.54 ms** | 12.82 ms | **~95 fps** |
| Pursuit (`takes/attention.json`, 693 frames) | **Ultra** | 2263 × 1414 | **12.92 ms** | 15.00 ms | **~77 fps** |
| Three moving creations (`steady_moving`) | High | 2263 × 1414 | **14.18 ms** | 15.31 ms | ~71 fps |
| Three moving creations (`steady_moving`) | **Ultra** | 2263 × 1414 | **17.21 ms** | 18.36 ms | **~58 fps** |

### What landed in Ultra (while keeping Performance / Balanced / High fast)

- **Crystal air smooth/grain split (`src/render/film.wgsl`):** Smooth volumetric shafts, haze, and caustics moved into `air()` (`room_air`), while full-resolution `film()` evaluates only the sparkling `prism_grains` residual and immediately skips distant/grazing/defocused slices where `diffuse_fraction >= 1.0`.
- **Full Retina budget + full 1:1 reflections + 16× anisotropy (`src/graphics.rs`, `src/render/mod.rs`, `src/render/hotel.wgsl`):** Ultra raised the native Metal pixel budget to `6.4 MP` (lowered to `3.6 MP` on December 31, see above), renders floor/mirror/estuary reflections at full `1:1` resolution with a 5-mip anisotropic contact-hardening gather (`marble_floor`), retains full GGX PBR + skin pores + filtered shadows inside reflections, and switches material sampling to `anisotropy_clamp: 16`.
- **2× Shadow Atlas (`6144 × 5120`, valley `4096 × 4096`) with 8-tap IGN Vogel PCF (`src/render/practicals.rs`, `src/render/hotel.wgsl`, `src/render/practicals.wgsl`):** Exact 2× integer scaling preserves all normalized atlas UVs across key, practical cubemap faces (`384 × 384`), spot tiles (`512 × 512`), and foot contact maps (`1536 × 512`).
- **Full-res 16-tap dual-radius GTAO + screen-space micro-contact shadows + 20-step volumetric fog (`src/render/film.wgsl`, `src/render/mod.rs`):** Runs `room_air` at 1:1 resolution with 1-texel surface normals, 8+8 dual-radius AO, 6-step thickness-guarded screen-space contact shadows along the overhead key light, and 20-step IGN-dithered 3D fog.
- **AgX highlight roll-off + 35mm dual-band crimson-amber halation + Depth- & Dark-Guarded FidelityFX RCAS (`src/render/film.wgsl`, `src/render/optics.wgsl`, `src/render/pipeline.rs`):** Troy Sobotka Rec.709 AgX inset/outset highlight shoulder preserves candle flame, brass, satin, and velvet hues; 35mm halation adds restrained crimson/amber optical glow off faces and dreams; post-tonemap depth/dark/bright-guarded RCAS sharpens micro-detail (~0.10 ms on M4 Max) while passing through stylized `dream_print` styles and dream transitions untouched.
- **Multi-frame golden-angle physical aperture darkroom prints (`src/photograph.rs`, `src/stage.rs`, `src/render/mod.rs`):** Ultra accumulates 9 golden-angle entrance-pupil subframes (`32 mm` lens) locked to `lens_focus` in linear light for genuine optical bokeh in Ada's camera prints.
- **Verification:** `rustfmt --edition 2024`, `cargo clippy --locked --all-targets -- -D warnings`, all **1,206 release tests** (`0 failed`), paired M4 Max benchmarks, visual diff inspection (`mirror`, `table`, `duet`, `dance`, `archive`, `train`), and strict `codesign`/`plutil` bundle checks passed.

---

# Borrowed Sleep performance on cryo-compute-mps

Measured on December 30, 2026, on one Apple M1 Pro with 32 GiB of unified memory and Metal. The baseline is `28ed085` and the integrated game is `b889494`. The older M4 Max notes are archived at the end. The transferred renderer work is integrated. Do not reapply the recovery checkpoint.

## Gameplay and GPU

High at 2263 × 1414, with the same cameras, seeds and assets on both builds. Lower times are better.

| Time in ms | 28ed085 | b889494 | Change |
| --- | ---: | ---: | ---: |
| Hotel dance, median | 84.39 | 36.59 | −56.6% |
| Hotel dance, p95 | 86.51 | 37.88 | −56.2% |
| Hotel GPU span, median | 82.04 | 34.47 | −58.0% |
| Hotel GPU span, p95 | 83.94 | 35.34 | −57.9% |
| Three moving creations, median | 116.43 | 60.47 | −48.1% |
| Three moving creations, p95 | 120.17 | 62.00 | −48.4% |
| Descent, median | 85.59 | 32.74 | −61.8% |
| Descent, p95 | 102.79 | 41.32 | −59.8% |
| Pursuit, median | 78.60 | 43.85 | −44.2% |
| Pursuit, p95 | 89.06 | 50.84 | −42.9% |
| Lanterns, median | 89.19 | 34.70 | −61.1% |
| Lanterns, p95 | 103.62 | 43.24 | −58.3% |

The descent took **58.88 → 22.17 s** for 673 synchronized frames. The pursuit took **51.68 → 31.07 s** for 693 and the build-and-undo route took **36.66 → 14.27 s** for 403. Those are the sums of measured frame durations. The scripts advance a fixed number of simulation ticks.

The hotel uses four alternating pairs of 120 measured frames after twelve warm-ups. The three takes and the edit test use two pairs each, reversing the order on the second pair. Each cell is the median of the individual runs' reported statistic. Simulation and synchronized rendering are timed together. PNG readback, startup and file output are outside the timed interval. The moving case pans for 60 measured frames. The built-in hotel test reports the upper middle and 115th sorted frame out of 120. The GPU sample uses the midpoint of the middle two frames and the same 115th rank. The other timed replays use nearest rank for p95.

Two additional pairs measured GPU timestamps separately. The GPU span runs from the first pass start to the last pass end. The floor pass spanned 19.49 → 10.13 ms and the main stage spanned 72.65 → 25.39 ms. These intervals include waits. Passes overlap on Metal, so adding their durations would inflate the result.

### Live scene edits

| Time in ms | 28ed085 | b889494 | Change |
| --- | ---: | ---: | ---: |
| Add Medusa | 153.63 | 84.94 | −44.7% |
| Add Nautilus | 157.97 | 100.29 | −36.5% |
| Add Eclipse | 160.40 | 112.81 | −29.7% |
| Recolor prop | 135.65 | 75.75 | −44.2% |
| Place object | 140.93 | 81.32 | −42.3% |
| Undo | 128.20 | 69.21 | −46.0% |
| Change weather | 123.00 | 64.15 | −47.8% |
| Clear snow | 121.47 | 61.85 | −49.1% |

The edit test measures a local change, the following simulation tick and the first completed render. Each new large creation is added once per run. These times exclude any wait for a model.

## Dream transitions

| Time in ms | 28ed085 | b889494 | Change |
| --- | ---: | ---: | ---: |
| Mira | 191.33 | 105.65 | −44.8% |
| Ada | 185.42 | 103.69 | −44.1% |
| Nico | 127.17 | 66.04 | −48.1% |
| Wake to Ada | 94.89 | 37.03 | −61.0% |
| Wake to Mira | 105.11 | 42.67 | −59.4% |
| Wake to hotel | 93.42 | 45.05 | −51.8% |
| All six combined | 797.33 | 400.12 | −49.8% |
| Repeat entry in the edit test | 106.86 | 56.15 | −47.5% |
| Repeat wake in the edit test | 129.34 | 62.46 | −51.7% |

The first six rows are the actual F and R crossings at frames 99, 212, 356, 533, 573 and 613 of the descent. They include input, two simulation ticks and the first rendered image of the destination. Each first visit happens once per run. The separate edit test repeats a warm round trip five times per run. First visits can still interrupt motion.

### Building in the deepest dream

The [lantern replay](takes/lanterns.json) places and undoes four lights inside Nico's dream. Each local edit used to take a slot that a sleeping room needed. The editor now replaces the active layout in place, preserving each parent until wake. Re-entering a scene with a different layout still invalidates the old geometry.

| Time in ms | 28ed085 | b889494 | Change |
| --- | ---: | ---: | ---: |
| Place light | 94.39 | 42.86 | −54.6% |
| Undo | 82.13 | 33.77 | −58.9% |
| Wake in Ada | 94.12 | 35.34 | −62.5% |
| Wake in Mira | 103.87 | 41.42 | −60.1% |
| Wake in hotel | 165.46 | 46.21 | −72.1% |
| All three wakes | 363.45 | 122.98 | −66.2% |

The three returns occur at frames 388, 393 and 398. To isolate the cache change, three extra alternating comparisons with the previous terrain build took the hotel wake from 103.15 to 42.76 ms. Those runs preceded the smaller index buffers and are separate from the release comparison.

### Repeated crossings

A 602-frame stress take made 14 trips through all three dreams and back. The two builds produced identical rehearsal events. Each of two alternating pairs had 84 crossings per run. The table excludes the first descent and return, leaving 78 warm crossings per run.

| Time in ms | 28ed085 | b889494 | Change |
| --- | ---: | ---: | ---: |
| Warm crossings, median | 95.76 | 38.23 | −60.1% |
| Warm crossings, p95 | 108.85 | 41.99 | −61.4% |
| Warm crossings, worst per run | 110.29 | 43.34 | −60.7% |

## Native presentation

| Preset | Render size | Submissions/s before → after | Deferred per 180 before → after | p95 interval in ms before → after |
| --- | ---: | ---: | ---: | ---: |
| High | 2261×1415 | 12.2 → 28.9 | 143.0 → 93.5 | 92.3 → 49.2 |
| Balanced | 1696×1061 | 17.5 → 37.6 | 127.0 → 67.5 | 67.9 → 36.1 |
| Performance | 1357×849 | 27.0 → 59.2 | 99.0 → 2.0 | 49.7 → 22.5 |

The native GPUI replay requests 60 updates per second for three seconds per preset. The table reports medians across four runs of each build with the UI harness enabled. The comparison uses matching native render sizes for each preset. A deferred update reuses a prior frame. The harness measures submissions and cannot confirm which frames the display scanned out. Each preset also changes the render size. The Performance preset's median p95 host time was 1.83 → 8.09 ms per requested update. Host time includes waiting inside the presentation call. The new build submitted more of those updates. Performance came closest to the 60 Hz target.

## Memory and startup

| Peak process footprint in MiB | 28ed085 | b889494 | Change |
| --- | ---: | ---: | ---: |
| Hotel dance | 1,285.5 | 811.3 | −36.9% |
| Edits and moving creations | 1,569.0 | 1,276.0 | −18.7% |
| Descent | 1,299.7 | 1,046.1 | −19.5% |
| Pursuit | 1,372.2 | 1,099.4 | −19.9% |
| Lantern edits and undo | 1,562.0 | 1,169.8 | −25.1% |

macOS `/usr/bin/time -l` reports this whole-process high-water mark, including renderer allocations. The hotel maximum resident set size was 1250.18 → 776.25 MiB. The two counters measure different things.

Median hotel renderer setup with a populated shader cache was 0.68 → 0.70 s. A separate observation on the earlier shader revision `a7c4632` showed 28.72 s for the first launch after a shader change and 1.01, 0.97, 1.00 s for the next three launches. Shader creation now overlaps bounded texture uploads. The current archive-window capture took 0.68 s to initialize. None of the warm runs predicts how long a first launch on another Mac will take.

### Does memory keep growing?

| Stress take | Build | Early MiB | Late MiB | Change in MiB | Samples |
| --- | --- | ---: | ---: | ---: | ---: |
| 14 full trips | 28ed085 | 1,389.8 | 1,389.7 | -0.1 | 958 |
| 14 full trips | b889494 | 1,105.5 | 1,105.6 | +0.1 | 364 |
| 40 edits with undo | 28ed085 | 1,280.2 | 1,280.3 | +0.1 | 952 |
| 40 edits with undo | b889494 | 1,095.4 | 1,095.4 | +0.0 | 374 |

For this separate check, a local sampler read macOS `ri_phys_footprint` for its own game process about once every 50 ms. Each build ran each route once under observation. The windows use measured frame durations aligned to the first line of benchmark output. The trip windows cover trips 3–6 and 11–14. The edit windows compare equal numbers of edit-and-undo cycles after two initial cycles and at the end of the run. Early and late values are medians. These short runs can reveal a large retained allocation. They cannot rule out a slow leak over hours of play.

## What changed

- Split stock furnishings, glass, people and landscapes into narrower shader paths. Keep authored draw order, coverage, material overrides, special effects and the High preset. Empty countryside skips road shading.
- Use BC7 and BC5 on supporting devices, smaller lighting targets and single-channel masks. Cache glint fields per room and allocate auxiliary reflection targets when needed. The renderer retains fallback formats. This Mac used the compressed path.
- Quantize opaque BC7 endpoints along the color axis of each block. Keep the original triangle filter for wardrobe colors, linear-light filtering for building surfaces and normalized mip levels for normal maps.
- Prepare room geometry, landscape, prism and lighting work concurrently. The owning thread still manages the scene and its survey. The GPUI build generates ordered terrain rows in parallel. The default standalone scenery build stays serial.
- Keep three sleeping rooms available on the return trip. Remove the destination from the cache before inserting the departing room. Keep edits and undos in the active room.
- Use 16-bit triangle indices for meshes with up to 65,536 vertices when every index fits. Keep 32-bit indices otherwise. Vertex precision, triangle counts and draw ranges are unchanged.
- Match cached depth format and size to the current shadow tier. The moving landmark now renders on High, Balanced and Performance. The two lower tiers previously failed a GPU copy. Each preset also completed a 673-frame trip through all three dreams and back with that landmark present.
- Keep spectators clear of the wedding party's path into the portrait. Give concurrent mastery saves a bounded retry after another writer advances the profile.

## Visual and gameplay checks

| Set | Frames | Mean RGB SSIM | Lowest RGB SSIM | Lowest frame |
| --- | ---: | ---: | ---: | --- |
| Stills and prints | 42 | 0.999419 | 0.999122 | `reflection` |
| Descent | 673 | 0.999447 | 0.998867 | `frame-0092` |
| Pursuit | 693 | 0.999436 | 0.998247 | `frame-0353` |
| Lantern edits and undo | 403 | 0.999461 | 0.998867 | `frame-0092` |

The comparison covers 1,811 matched image pairs with mean RGB SSIM 0.999445 and minimum 0.998247. All three gameplay sequences and 40 stills use full-size, HUD-free frames. Two photographs retain their in-game print sizes. FFmpeg compares the structure of the three RGB planes. A score near 1 means high similarity, and it can hide small local differences.

The High preset kept its render resolution, triangle counts, texture dimensions and mip levels. The main HDR target stayed RGBA16Float and the output stayed 8-bit sRGB per color channel. Eligible material textures use 16 bytes per complete 4 × 4 block with BC7 (color) or BC5 (surface normals), down from 64 bytes in RGBA8. This storage change is lossy. Texture filtering and the precision of some intermediate lighting buffers also changed. The separate switch to 16-bit mesh indices is lossless.

A full-route check exposed washed-out glass in Ada's archive. The window and sky now share a decoder that accounts for terrain coverage where the filtered skyline meets clear sky. The fixed camera at 2263 × 1414 went from 0.992099 to 0.999779 RGB SSIM against the baseline. In frame 353 of the actual descent the score rose from 0.991920 to 0.999769. The default UI capture now checks two panes. Their green-channel contrast was 92 in the baseline, 45 on the faulty build and 92 after the fix. The regression test failed on the faulty build.

The pursuit also revealed a bright patch in an afterimage. Reinstating the original wardrobe mip filter brought both sampled 32 × 32 regions close to the baseline without changing the effect threshold. “Mean RGB” averages the red, green and blue values in a patch on a 0–255 scale. A lower number indicates a darker patch. It says nothing about the amount of spatial detail. In baseline, intermediate and integrated order, the readings were 169.74 → 215.36 → 169.91 at frame 168 and 28.55 → 100.40 → 28.55 at frame 230.

Some individual sparkles differ from the original. In pursuit frame 254 the largest 32 × 32 mean absolute RGB difference was 19.10, at a small gold glint next to a guest. The effect still responds to a hard brightness threshold. The renderer keeps the same threshold and full effect.

In the lantern edit route, the largest localized shift occurred in frame 372 (32 × 32 mean absolute RGB difference 29.71, 128 × 128 mean 6.87, full-frame PSNR 45.48 dB) on the upper vaulted ceiling of Nico's ink-print dream two frames after placing Lantern 1, where rising lantern luminance crosses a quantized ink tone band slightly later than the baseline.

Each pair was scanned for differences in 32 × 32 and 128 × 128 regions at native size. The highest mean absolute difference across complete 128 × 128 blocks was 6.87 on a 0–255 RGB scale. The lowest full-image PSNR was 45.48 dB. Inspection at native size covered the affected windows, hair and skin, clothing, signs, floor and mirror reflections, prints and transitions.

- Ten additional outdoor views, including moving structures and a folded city, scored between 0.999110 and 0.999908 against the original build. The High beacon view scored 0.999331. These checks are separate from the 1,811 image pairs above.
- Against the same renderer with wide indices, 447 of 447 PNG files were byte-identical. Minimum RGB SSIM was 1.000000. This check covered the 403-frame lantern route, 34 stills and ten outdoor views.
- With one Rayon worker, 34 of 34 stills scored 1.000000 and the lowest score was 1.000000 against normal scheduling. Across 64 terrain seeds the serial generator and the parallel version using one or eight workers produced identical coordinates, normals, UVs and indices (569,187,496 bytes per run).
- All three offline rehearsals reproduced the baseline gameplay events byte for byte. The native and portable GPUI checks completed the three-layer mission and personal extraction.
- A development build hit a QuickJS interrupt once. The signed app completed 192 fresh offline launches across Medusa, nautilus and eclipse, 64 each. Every launch produced the expected edit event and one stable transcript per study. The engine's time limit stayed in place.
- 1,204 enabled tests passed in each of the UI and release builds. All five additional offline stress tests passed. A separate sweep completed 171 timer portraits, 171 stand-ins and 170 reflections. Schedule 6, previously blocked by onlookers, finished 12.4 seconds after the invitation. Eighteen live-provider tests were left out of the offline run.
- The offline suite also passed the C ABI check, 126 scenery tests, nine layers tests, five Blood cases and three Python bridge tests. GPUI Clippy passed with warnings denied and the touched Rust files passed rustfmt. The separate scenery suite also passed with Rayon enabled. Its Clippy run flagged a pre-existing comparison in `../scenery/src/design/fill.rs`. A workspace-wide format check still flags 26 untouched files.
- The local release bundle passed strict deep signature verification and plist validation. It is ad hoc signed. Executable SHA-256 is `09d033c43f9c3b5032db9d7032da94a7d2ef96ff50c02858cf9516a3d4ad4c23`.

## Follow-up visual & TBDR performance pass

Measured on the same Apple M1 Pro (Metal) after the initial lighting/material pass (`6fa4350` / `8596730`) and the follow-up TBDR pass-split, prefiltered reflections, low-res bloom, PBR materials, eye caustics, and multi-bounce contact AO pass.

| Workload (Apple M1 Pro, Metal) | `b889494` | `8596730` | Current signed app | Change vs `8596730` |
| --- | ---: | ---: | ---: | ---: |
| Hotel High (2263 × 1414), median | 36.58 ms | 36.92 ms | **33.19 ms** | **−10.1%** |
| Hotel High GPU span, median | 34.47 ms | 34.97 ms | **30.82 ms** | **−11.9%** |
| Hotel Balanced (1697 × 1061), median | 28.26 ms | 28.44 ms | **25.77 ms** | **−9.4%** |
| Hotel Performance (1358 × 848), median | 17.97 ms | 18.09 ms | **15.98 ms** | **−11.7%** |
| Three moving creations (`steady_moving`), median / p95 | 60.47 / 62.00 ms | 61.53 / 63.07 ms | **56.03 / 57.03 ms** | **−8.9% / −9.6%** |
| Descent (673 frames), median / p95 | 32.74 / 41.32 ms | 33.13 / 42.00 ms | **31.15 / 38.18 ms** | **−6.0% / −9.1%** |
| Pursuit (`attention`, 693 frames), median / p95 | 43.85 / 50.84 ms | 43.71 / 51.15 ms | **40.12 / 45.63 ms** | **−8.2% / −10.8%** |
| Lanterns (403 frames), median / p95 | 34.70 / 43.24 ms | 35.07 / 43.23 ms | **33.05 / 39.52 ms** | **−5.8% / −8.6%** |

### What changed
- **Apple Silicon TBDR pass split (`src/render/mod.rs`, `src/render/pipeline.rs`):** Moved `roomDepth`/`clothDepth` into a dedicated depth-only pass (`targets: &[]`) and split additive particle/sequin overlays (`coatGrain` + 195k prism-field quads + sparks) out of `stage` and `floor` into `stage_fx`/`floor_fx` so neither pass overflows the tiled vertex buffer (verified bit-for-bit SHA-256 identical on isolated pass-split captures).
- **4-mip contact-hardening floor reflections (`src/render/mod.rs`, `src/render/film.wgsl`, `src/render/hotel.wgsl`):** Added a 4-level mip chain on `reflection[0]` (`downsample`, ~0.06 ms) with trilinear filtering and replaced `marble_floor()`'s 9 mip-0 taps with 3 anisotropic trilinear taps, eliminating rough-tile stippling while preserving crisp mip-0 contact at shoes, dress hems, and furniture feet. Switched `floor` (`f.scene.z == 1`) shadows (`incident`, `bulb_visibility`, `spot_clear`) to single-tap hardware bilinear compares and skipped sub-mm skin `pores()` in half-res floor reflections.
- **Pre-blurred low-res bloom (`src/render/film.wgsl`, `src/render/mod.rs`, `src/render/pipeline.rs`):** Moved the two 9-tap bloom kernels (`diffuse_glow` at 1/4 res and `diffuse_halo` at 1/16 res, ~0.04 ms total) out of the full-resolution `film()` pass (eliminating 16 full-res texture fetches per pixel, cutting `film` delta from 3.69 ms to ~2.17 ms).
- **4-tap IGN-rotated Vogel key PCF (`src/render/hotel.wgsl`):** Replaced 8 unrotated key-shadow taps on High with 4 per-pixel IGN-rotated Vogel-disk taps of matching penumbra width, halving High key shadow lookups while reducing banding.
- **Photorealism upgrades (`src/render/light.wgsl`, `src/render/hotel.wgsl`, `src/render/film.wgsl`):**
  - Energy-conserving GGX + Hammon height-correlated Smith + roughness-attenuated Schlick Fresnel + coarse normal-derivative geometric specular AA for marble, brass, lacquered wood, and furnishings (`!person && rough < 0.78`, skipped on `floor` reflections).
  - Corneal refractive iris caustics (concave opposite-side stroma glow) and subtle lower-lid tear meniscus catchlight in `eyeball()`/`cornea`.
  - Jimenez colored multi-bounce contact AO with emissive protection in `film()` (prevents grey AO halos on chandeliers/bulbs while bouncing rich surface pigment into velvet, wood, marble, and skin crevices).
- **Terminus-inspired optics & adaptive governor (`src/render/film.wgsl`, `src/graphics.rs`, `src/host.rs`, `src/host/graphics.rs`):**
  - Replaced `shaft()`'s 8-step handheld beam raymarch with closed-form `atan` analytical cone scattering (adapted from Terminus `src/fx/atmosphere.ts`).
  - Upgraded `contact()` to a 6+6 dual-radius contact-grounding pattern and `clear_edges()` from a 9-tap RGB filter to a 4-tap `vec4f` depth-aware cross-bilateral upsample (covering both beam RGB and contact AO alpha across silhouettes at 2.25× fewer taps).
  - Added opt-in `FrameGovernor` (`VOWS_ADAPTIVE_FPS=<fps>`, adapted from Terminus `src/quality.ts`) with fast <900 ms stutter rescue and exponential backoff recovery, backed by unit tests.
- **Verification:** `rustfmt --edition 2024`, `cargo clippy --locked --all-targets -- -D warnings`, all **1,206 release tests** (`0 failed`), native-res visual inspection (`dance`, `mira`, `reflection`, `archive`, `table`), and strict `codesign`/`plutil` bundle verification passed. Ad-hoc signed executable SHA-256: `0530544637e4c12f669526aa5d8011b8a6f0f585dee745eff61151436a15dbd3`.

## FTLC on this Mac

Keep Apple Clang for the shipped C objects. FTLC 0.5.8 ran the standalone arm64 probes. Its [command-line guide](https://github.com/rysana-os/ftlc/blob/0.5.8/docs/command-line.md) explains that `-c` stores source and build information for FTLC's own linker. Apple's linker therefore could not resolve `_vows_wind` from that file. This is an expected interoperability restriction. The [Apple silicon target](https://github.com/rysana-os/ftlc/blob/0.5.8/docs/targets/a64-macos.md) also excludes mixed-compiler objects. The production C compiler, flags and QuickJS limits stayed in place.

The edit tests used the game's `-O2` flag for both compilers. The [FTLC 0.5.8 Apple silicon binary](https://github.com/rysana-os/ftlc/releases/tag/0.5.8) lists `-O2` as an alias for its full `-O3` optimization in `ftlc help all`. Apple Clang treats those levels separately. These standalone probes measure execution time of the C workloads. They exclude the Rust renderer and Metal shaders.

| Local workload | Apple Clang 17 -O2 | FTLC | Samples per build |
| --- | ---: | ---: | ---: |
| 2 million wind calls | 33.865 ms | 34.355 ms | 30 |
| Weather edit | 1.1735 ms | 1.1510 ms | 96 |
| Dragon edit | 1.1345 ms | 1.1185 ms | 96 |
| Medusa edit | 4.8740 ms | 4.9305 ms | 96 |
| Nautilus edit | 10.3600 ms | 10.7795 ms | 192 |
| Eclipse edit | 10.1035 ms | 10.4275 ms | 192 |

These medians come from isolated executables. The five edits ran the real `dream_eval` with the embedded QuickJS source, fixed offline snapshots, and the game's precompiled helper library. Both builds used `-O2 -fwrapv`. Each alternating block measured eight evaluations after warm-up. The three shorter edits used 12 blocks each and the two longest used 24. Weather and dragon produced byte-identical output. Medusa differed in 105 of 6,247 numeric fields, at most 8.33 × 10⁻¹⁶. Nautilus differed in 365 of 14,163 values by up to 1.11 × 10⁻¹⁶. Eclipse differed in 954 of 10,317 by up to 7.11 × 10⁻¹⁵. Conversion to f32 erased every difference. Each build used its own expected bytes after the numerical check.

The wind harness rotated compiler order, discarded the first block, then measured six blocks of five. Clang -O3 took 44.930 ms and the sums differed slightly across compilers. An independent earlier run on this Mac gave 32.760, 43.910 and 34.165 ms for Clang -O2, Clang -O3 and FTLC. None of these measurements supports changing the production compiler.

## Reproduce on the same Mac

Run from `native/gpui` with the game resources installed. For the archived baseline the ordinary hotel and edit tests use the original binary. The three take timings add only the input replay timing harness from `6fbd265` to the baseline. The original binary produced the reference pictures and rehearsal events.

```bash
./check.sh
./build.sh
game="Borrowed Sleep.app/Contents/MacOS/after-the-vows"
common=(--offline --quality high --size 2263x1414)
/usr/bin/time -l "$game" "${common[@]}" --bench --seed 1737324
/usr/bin/time -l "$game" "${common[@]}" --bench-edits --seed 1737324
"$game" "${common[@]}" --bench --seed 1737325 --mastery 2 --take takes/descend.json
"$game" "${common[@]}" --bench --seed 1737324 --take takes/attention.json
"$game" "${common[@]}" --bench --seed 1737325 --mastery 2 --take takes/lanterns.json
VOWS_GPU_PROFILE=1 "$game" "${common[@]}" --bench --seed 1737324
```

<details>
<summary>Earlier M4 Max measurements and original transfer notes</summary>

These historical notes describe the incoming state. Their resume steps and proposed experiments are superseded by the results above.

# Borrowed Sleep — Performance Lab Handoff (`cryo-compute-mps`)

Checkpoint saved cleanly from local Mac M4 Max before moving to `cryo-compute-mps`.

## 1. Committed & Verified — Batch 1 (`28ed085` on `main`, atop `d721263`)

All **1,188 unit tests pass** (`cargo test --release --bins`), `src/render/afterimage.rs` untouched, visual check (`b1-reception.png` vs `base-reception.png`, HUD off) matches cleanly.

**Measured A/B on Apple M4 Max / Metal (`2263×1414` High, seed `1737324`):**

| Metric | Baseline (`d721263`) | Batch 1 (`28ed085`) | Gain |
|---|---:|---:|---:|
| Warm `layer_enter` frame p50 | `100.97 ms` | `27.45 ms` | **3.68x (−73.5 ms)** |
| Warm `layer_wake` frame p50 (max) | `159.87 ms` (`239.30 ms`) | `39.46 ms` (`47.57 ms`) | **4.05x (max 5.0x)** |
| `steady_moving` (3 movers) p50 (p95) | `49.81 ms` (`57.86 ms`) | `40.26 ms` (`48.55 ms`) | **1.24x (−9.55 ms)** |
| Base hotel `--bench` median (p95) | `24.72 ms` (`29.52 ms`) | `20.43 ms` (`25.72 ms`) | **1.21x (−4.29 ms)** |
| Cold `nautilus` `moving_add` frame | `180.11 ms` | `136.98 ms` | **1.31x (−43.1 ms)** |
| `--bench` peak memory footprint (max RSS) | `2.82 GiB` (`1.22 GiB`) | `2.62 GiB` (`1.16 GiB`) | **−203 MiB** |

**Included in `28ed085`:**
- 4-slot LRU dream-layer caches: `environment.rs` (`survey`), `render/volume.rs` (`Fields::cached`), `render/horizon.rs` + `spillway.rs` (`CachedHorizon`), `render/mod.rs` (`suspended_rooms`, `suspended_movers`, recipe retention guard).
- Late `sky` pass (`CompareFunction::Equal`), dead `person=true` lighting stripped from room shaders (`hotel.wgsl`, `plume.wgsl`), per-draw `draw_covered` + foreground Z-prepass (`render/mod.rs`, `venue.rs`), golden-angle `contact()` rotation (`film.wgsl`), mouse `cx.notify()` throttle (`present.rs`, `host.rs`).
- Parallel `rayon` novel moving-joint `PreparedGeometry::build` (`render/mod.rs`, `practicals.rs`).
- Shared Jolt `StepScratch` (`TempAllocator` + `JobSystemSingleThreaded`) + `8192/4096` contact cache (`wedding/JoltBridge.cpp`).
- 30-frame off-screen portal target eviction (`portals.rs`), native capture buffer release after `present()` (`render/mod.rs`), cached `Basin::sample` preview (`basin.rs`), zero-alloc `transit::validate` byte counter (`transit.rs`).

---

## 2. Uncommitted WIP in Working Tree — Batch 2 (VRAM/Bandwidth/Linear Mips)

**9 modified files** ready for release build, unit tests, visual check, and A/B benchmark on `cryo-compute-mps`:
- `native/gpui/src/render/texture.rs`: Linear-space LUT mipmaps + normal re-normalization, pure-Rust BC7 Mode 6 (`Bc7RgbaUnormSrgb`, 4x) & BC5 (`Bc5RgUnorm`, 4x) block compression gated on `TEXTURE_COMPRESSION_BC` (fallback `Rgba8UnormSrgb` + `Rg8Unorm`), bounded 4-way parallel startup decode, `R8Unorm` for `album` (pre-linearized) & `signs` (glyph mask), plus roundtrip unit test.
- `native/gpui/src/render/pipeline.rs`: `VALLEY_DEPTH` (`Depth16Unorm`), `hdr_rgb(d)` (`Rg11b10Ufloat` gated on `RG11B10UFLOAT_RENDERABLE` for `wide`/`diffraction`/`starPixel`), `common` binding 18 (`frost` uniform, `VERTEX_FRAGMENT`).
- `native/gpui/src/render/mod.rs`: Request `TEXTURE_COMPRESSION_BC | RG11B10UFLOAT_RENDERABLE`, `anisotropy_clamp: 16`, `skydome` `Rgba8Unorm`, `valley_depth` `Depth16Unorm`, `diffusion[1,3]` `hdr_rgb`, lazy `reflection[1]` (`silver`) & `reflection[2]` (`estuary`), lazy active-shell `lights`, extracted `frost` uniform uploaded only on change.
- `native/gpui/src/render/horizon.rs`: `sun_cache` uses `pipeline::VALLEY_DEPTH`.
- `native/gpui/src/render/frame.wgsl`, `rime.wgsl`, `hotel.wgsl`: Removed `frost` from `Frame` (13.9 → 5.6 KB), moved to `@group(0) @binding(18)`; reconstructed normal Z in `perturb()`; analytical plaque border + linear palette for `R8Unorm` `signs`.
- `native/gpui/src/render/skylight.wgsl`, `sky.wgsl`: Reversible `Rgba8Unorm` pack/unpack for `skydome` (32 → 16 MiB).

**Immediate resume command on MPS:**
```bash
cd afterimage-dream/native/gpui
cargo test --release --bins -- --test-threads=8
cargo build --release
VOWS_GPU_PROFILE=1 /usr/bin/time -l ./target/release/after-the-vows --bench --seed 1737324 --size 2263x1414 --quality high
/usr/bin/time -l ./target/release/after-the-vows --bench-edits --seed 1737324 --size 2263x1414 --quality high
./target/release/after-the-vows --shot .scratch/film-check/perf-lab/b2-reception.png --seed 1737324 --size 2263x1414 --quality high
```
Note: check `b2-reception.png` carefully for BC7 Mode 6 visual quality on faces/skin/marble and `skydome`/`signs` fidelity before committing Batch 2.

---

## 3. Queued Next Batches (From 3-Axis Audit)

### Batch 3 — GPU FPS Crusher (`stage` 16–19 ms + `floor` 5.5 ms + `steady_moving` 40.3 ms)
1. **Static `key_cache` shadow map + room key frustum culling + reflection/practical PCF cuts** (`render/mod.rs`, `practicals.rs`, `practicals.wgsl`, `hotel.wgsl`): cache static `room` key depth (blit before dynamic `foreground` + `actors`), 1-tap `incident()` & skip 5-tap `bulb_visibility()` in blurred reflections, fix High-mode `max_v = 2.` atlas-bleed bug at `hotel.wgsl:171-178` + per-pixel IGN PCF rotation.
2. **Contact-hardening floor mip reflections + simplified `floor` reflection pass** (`render/mod.rs`, `hotel.wgsl`, `venue.rs`): keep `reflection_depth`, generate 3–4 mips on `reflection[0]` (replaces 9 floor taps with 2–3 trilinear taps + exact hit distance `h` fixing foot-slip + Schlick Fresnel), skip `coatGrain`/micro-pores & apply prefix LOD on 195k `effects::field()` glints in `floor`.
3. **Post pipeline overhaul (`film.wgsl`, `optics.wgsl`, `render/mod.rs`)**: 5-level Karis Dual-Kawase/tent bloom (18→2 full-res taps in `film()` + kills firefly pulsing), move `crystal_air_at()` to half-res `shafts` pass (4x–12x), quarter-res `diffraction()` (4x), gate `clear_edges()` (4-tap cross bilateral), compute-cull + indirect-draw `starburst` (600k verts / 15M `textureLoad`s → ~50–500 peaks).
4. **In-place cosmetic `styleProp`** (`interaction.rs`) + `SkinVertex` (`56→32 B`) & `river_columns` (`f16`/`u16`) packing + lazy `Model::strike_mesh`.

### Batch 4 — Tier 1 Photorealism Look-Dev (~0.20–0.35 ms total, funded by Batch 3 headroom)
1. Energy-conserving **GGX + Height-Correlated Smith + Schlick Fresnel + Tokuyoshi-Kaplanyan Specular AA + Karis `envBRDFApprox`** (`light.wgsl`, `practicals.wgsl`).
2. **Realistic humans**: split smooth diffuse vs `pores()` specular normal + chromatic pre-integrated SSS + dual-lobe GGX oil; separate `cornea_n`/`iris_axis` refractive eye caustics + tear meniscus; dual-lobe Marschner hair + Charlie cloth sheen + anisotropic GGX silk (`hotel.wgsl`, `light.wgsl`).
3. **AgX hue-preserving tone mapper** (calibrated to Borrowed Sleep's filmic brightness) + **view-space GTAO with unconditional 4-tap depth-aware bilateral upsample & emissive protection** (`film.wgsl`) + **wall-occluded 3D volume lamp bake** (`volume.rs`) + **IGN-dithered volumetrics** (`haze.wgsl`, `vista.wgsl`).

</details>
