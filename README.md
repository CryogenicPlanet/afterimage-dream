# Borrowed Sleep

**Borrowed Sleep** (`afterimage-dream`) is a native first-person dream-extraction and inception mystery built in **Rust**, **GPUI**, **wgpu** (Metal on Apple Silicon), **Blood 0.0.25**, **Jolt Physics**, **Recast/Detour**, **Effekseer**, and **QuickJS-ng**.

Enter a wedding reception inside a shared dream, interrogate guests who carry independent routines and secrets, bend the physical room through your private Architect, dive into guests' nested dreams, and crack their **Subconscious Safes** before the subconscious turns on you or the clock runs out.

> For the full in-game field guide (scripting reference, Architect examples, queueing, and playtest notes), see [native/gpui/README.md](native/gpui/README.md).

---

## Gameplay Overview

### Three Extraction Stories

Each extraction story plays out inside the seeded wedding hotel with a randomized culprit (`--seed`), scheduled performances (toast, group photograph, first dance, last cars), and multiple ways to solve the mystery without relying on a single linear path:

| Story | Objective |
| --- | --- |
| **1 · After the Vows** | Identify who Mira plans to leave with before the last car goes — breach the sealed garage wall or dive into a guest's dream and crack their Subconscious Safe. |
| **2 · The Glass Negative** | Uncover who stole the photograph of Mira's mother — crack the Suite 302 strongbox or dive into a guest's dream to extract the memory. |
| **3 · Dead Air** | Expose who wired the wedding toast for a hidden broadcast — trace the microphone, breach the sealed garage wall for the backup tape, or crack a guest's Subconscious Safe. |

### Nested Dreams, Subconscious Safes & Inception

- **Dream diving (`F` / `R`)**: Approach any of the eight named guests and press **F** to descend into their personal dream world. Press **R** to wake one layer at a time. Parent layers remain suspended with their clocks, physics, and physical changes intact.
- **3D Subconscious Safes**: Inside a guest's dream, their keepsake is sealed inside a forged-steel **Subconscious Safe**. Open **Tab** to shape the dream and crack it open (blast, melt, lower gravity, or craft a breaching tool), then inspect the keepsake with **E** to recover the clue.
- **Sedative progression (`C` on the invitation)**:
  - **Light** (default): 1 guest layer deep, 60 s per guest.
  - **Sustained**: 2 guest layers deep, 90 s per guest (earned by solving 2 distinct missions with keepsakes from 2 dreamers).
  - **Deep**: 3 guest layers deep, 120 s per guest (earned by solving 3 distinct missions with depth-2 keepsakes from 4 dreamers).
- **4 · In the Frame** *(Inception — requires Sustained or Deep)*: A fixed three-layer planting mission (Hotel → Mira's Station → Ada's Darkroom Archive). Leave physical changes across worlds so the station shutter and darkroom prints alter what Mira wants out of the wedding portrait.

### Live World-Shaping (The Architect) & Subconscious Mood

- **Architect (`Tab`)**: Describe a change in natural language (via local Codex/Claude Code sessions or offline local rules) or run explicit sandboxed QuickJS (`js:...`). Alter gravity, time scale, weather, lighting, and visual lenses (`cyanotype`, `noir`, `ink`, `gouache`, `afterglow`, `stained_glass`, `gilded`, `neon`); carve passages through walls; queue timed or event-driven changes (`after("portrait", ...)`, `onStart("dance", ...)`); or craft custom 3D props, handheld tools, mechanisms, and throwable physics bodies.
- **Subconscious Mood Meter**: Displayed beneath the dream clock with a pursuit threshold tick. As guests witness impossible edits or confrontations, the meter fills and a crimson vignette closes in as the subconscious shifts from calm to suspicious, angry, and actively hunting. Undo edits with **Z**, dodge windups, or break line of sight to escape pursuit.

### Quick Controls

| Key | Action |
| --- | --- |
| `WASD` / `Shift` / `Space` / `Hold C` | Walk, sprint, jump, crouch |
| Mouse / Arrows | Look around (click to capture mouse) |
| `E` | Talk to a named guest or inspect an object |
| `Tab` | Open private Architect prompt (or press twice for Dream Book) |
| `F` / `R` | Enter a nearby guest's dream / wake one layer |
| `Q` / `X` / `V` | Pick up or drop loose object / stow or draw tool / throw or use tool |
| `N` | Pause and open evidence notes & extraction answer |
| `Z` | Undo last Architect edit |
| `G` or `F3` / `P` / `M` / `Esc` | Graphics settings / Agent model presets / Mute / Pause |

---

## Repository Structure

The repository is 100% native — all legacy web and Swift/SceneKit prototypes have been removed.

```text
.
├── README.md                  # Project overview and quickstart (this file)
├── AGENTS.md                  # Contributor & AI agent engineering guide
└── native/
    ├── bridge.py              # Sandboxed Python 3 transport for live LLM sessions (Codex / Claude Code)
    ├── test_bridge.py         # Offline unit tests for bridge.py tool boundaries
    ├── gpui/                  # Main native game crate (Rust + GPUI + wgpu/Metal + cpal audio)
    │   ├── setup.sh           # One-shot dependency bootstrap (Rust toolchain, Blood, native libs, bundle)
    │   ├── native.sh          # Builds Jolt, Recast/Detour, Effekseer, QuickJS-ng, and Blood static libs
    │   ├── env.sh             # Sets CARGO_TARGET_DIR, RUSTUP_HOME, BLOOD, VOWS_NATIVE_LIBS
    │   ├── build.sh           # Builds signed Borrowed Sleep.app (macOS) or dist/ bundle
    │   ├── run.sh             # Release runner forwarding CLI flags
    │   ├── check.sh           # Full offline QA suite (Blood, Python, Rust, captures, GPUI smoke, bench)
    │   ├── src/               # Game loop, WGSL renderer, physics/nav/FX FFI, QuickJS realm, HUD, tests
    │   ├── audio/             # Compiled PCM audio assets & preparation script
    │   ├── takes/             # Deterministic gameplay rehearsal scripts (descend, lanterns, attention)
    │   ├── README.md          # Detailed player manual & Architect scripting guide
    │   ├── PLAYTEST.md        # Playtest scenarios and recorded QA baselines
    │   └── perf-handoff.md    # Apple Silicon performance benchmarks (M4 Max & M1 Pro)
    ├── scenery/               # dream_scenery crate: procedural 3D assets, custom Design meshes, vistas (Rust + Blood)
    ├── layers/                # dream_layers crate: multi-layer inception rules & in_frame.json (Rust + Blood)
    └── wedding/               # Shared simulation, authored data, C/C++ FFI bridges, character meshes & materials
        ├── sim/               # Core hotel reception Blood package
        ├── missions.json      # Authored extraction stories, clues, safes, and 8-host memory clues
        ├── situations.json    # Scheduled wedding events, roles, and dialogue aliases
        ├── rounds.json        # Ambient guest routines
        ├── world.js           # Built-in QuickJS world-editing API
        ├── JoltBridge.{cpp,h} # Isolated multi-world Jolt Physics C ABI
        ├── NavBridge.{cpp,h}  # Recast/Detour grid pathfinding C ABI
        ├── FXBridge.{cpp,h}   # CPU Effekseer particle graph C ABI
        ├── Wind.c             # Procedural wind field (uses vendor/FastNoiseLite.h)
        ├── anatomy/           # Prebuilt skinned cast (Wardrobe/) + reproducible Python authoring scripts
        └── materials/         # Bundled PBR surface textures + Material Maker bake script
```

---

## Build, Run & Bundle

### Prerequisites (macOS Apple Silicon)

- Xcode Command Line Tools (`clang`, `clang++`, `sips`, `iconutil`, `codesign`)
- `rustup` & `cargo` (toolchain version pinned in `native/gpui/rust-toolchain.toml`)
- `cmake`, `ninja`, `python3`, `curl`, `tar`, `unzip`, `shasum`
- **Blood 0.0.25** — automatically installed into a local cache by `./setup.sh` on Apple Silicon, or set `BLOOD=/absolute/path/to/blood`

### First-Time Setup & Launch

```sh
cd native/gpui
./setup.sh                                   # Fetches Blood & native SDKs (SHA-256 verified), builds & bundles
./run.sh --offline --seed 1737324            # Run After the Vows offline
./run.sh --offline --seed 1737325            # Run The Glass Negative offline
./run.sh --offline --seed 1737326            # Run Dead Air offline
./run.sh --frame                             # Open the In the Frame inception invitation
./run.sh --agents codex                      # Live AI Architect & guests (codex | luna | terra | sonnet)
```

### Rebuilding Dependencies & App Bundle

```sh
cd native/gpui
./native.sh        # Rebuild Jolt, Detour, Effekseer, QuickJS-ng, and Blood static libs into .scratch/native
source ./env.sh    # Configure BLOOD, VOWS_NATIVE_LIBS, RUSTUP_HOME, CARGO_TARGET_DIR
./build.sh         # Produce ad-hoc signed "Borrowed Sleep.app" (verifies zero Swift/SceneKit linkage)
```

Launch the bundled app directly with the same CLI arguments:

```sh
"./Borrowed Sleep.app/Contents/MacOS/after-the-vows" --offline --seed 1737324
```

### Graphics Presets

Open **Graphics** (`G` or `F3`) in-game or pass `--quality performance|balanced|high|ultra` on the CLI:

| Preset | Scale | Notes |
| --- | --- | --- |
| **Performance** | 60% | Fastest frame times; lower reflection and shadow budgets |
| **Balanced** | 75% | Mid-range GPU balance |
| **High** *(default)* | 100% | Up to 3.2 MP native cap (~33 ms on M1 Pro, ~9.3 ms on M4 Max) |
| **Ultra** | 100% Retina | Up to 6.4 MP native cap, 1:1 floor/mirror reflections, 2× shadow atlas, 16-tap dual-radius GTAO, AgX + 35mm halation + guarded RCAS, 9-subframe bokeh prints (<16.7 ms on M4 Max) |

---

## Offline CLI Verification & Benchmarking

Run from `native/gpui/`:

```sh
# Full offline QA (Blood tests, Python bridge tests, scenery/layers/gpui tests, captures, smoke, bench)
./check.sh
./check.sh --headless

# Deterministic renders & videos
./run.sh --capture .scratch/proof
./run.sh --shot .scratch/detail.png --seed 1737324 \
  --rule "stage('dance')" --at 13.1 --from 0,1.63,2.58 --to 0,0.97,0 --size 1920x1200
./run.sh --sequence .scratch/dragon --seed 1737324 --at 1 \
  --from 4.7,2.6,7.3 --to 0,2.58,0 --edit "create('dragon',0,0)" --pan 8

# Gameplay rehearsal & offscreen benchmarks
./run.sh --offline --rehearse takes/descend.json --seed 1737325 --mastery 2 --at 0
./run.sh --bench --size 2263x1414 --quality high
./run.sh --bench --size 2263x1414 --quality ultra
./run.sh --bench-edits --seed 1737324 --size 2263x1414 --quality high
./run.sh --bench --take takes/descend.json --seed 1737325 --mastery 2 --size 2263x1414 --quality high

# Hidden GPUI presentation smoke checks (portable + native Metal surface)
source ./env.sh
cargo run --locked --features ui-checks -- --offline --seed 1737324 --smoke .scratch/smoke
cargo run --locked --features ui-checks -- --offline --seed 1737324 --smoke-native .scratch/smoke
```

---

## Credits & Third-Party Licenses

- **Skinned Characters & Animation**: See [native/wedding/anatomy/Wardrobe/CREDITS.md](native/wedding/anatomy/Wardrobe/CREDITS.md) and [AvatarStudio-THIRD_PARTY_NOTICES.md](native/wedding/anatomy/Wardrobe/AvatarStudio-THIRD_PARTY_NOTICES.md).
- **Surface Materials**: See [native/wedding/materials/maker-LICENSE.md](native/wedding/materials/maker-LICENSE.md) (Material Maker / Poly Haven assets).
- **Native Libraries**: Jolt Physics 5.7.0, Recast/Detour 1.6.0, Effekseer 1.80.8, QuickJS-ng 0.19.0, FastNoiseLite, Blood 0.0.25, GPUI 0.3.0, and wgpu 31.0.1. Bundled license notices are packaged automatically by `native/gpui/build.sh`.
