# AGENTS.md — Borrowed Sleep Engineering Guide

This document is the source of truth for contributors and AI agents working on **Borrowed Sleep** (`afterimage-dream`).

---

## 1. Repository Architecture

The codebase is a **pure native Rust + GPUI + `wgpu` + Blood + C/C++ FFI** game. All legacy Swift, SceneKit, and web prototypes have been removed; `build.sh` explicitly asserts via `otool -L` that the shipping binary has zero `libswift` or `SceneKit` dependencies.

| Path | Role |
| --- | --- |
| `native/gpui/` | Main executable crate (`after-the-vows`). Owns the GPUI host/HUD (`src/host*`, `src/hud*`, `src/present.rs`), `wgpu`/WGSL renderer (`src/render/`), procedural/PCM `cpal` audio (`src/audio*`, `audio/`), simulation loop (`src/game.rs`, `src/journey.rs`, `src/memory.rs`), QuickJS sandbox (`src/realm.c`, `src/native.rs`), LLM bridge client (`src/bridge.rs`), and CLI proof/bench harness (`src/proof/`). |
| `native/scenery/` | Library crate (`dream_scenery`). Procedural 3D meshes, materials (`material.wgsl`, `fire.wgsl`, `vista.wgsl`), custom LLM `Design` compiler (`src/design/`, `src/craft.js`), wall cutout booleans (`src/cutout.rs`), outdoor vistas (`src/vista/`), and Blood recipes (`recipes/`). |
| `native/layers/` | Library crate (`dream_layers`). Three-layer inception state machine (`in_frame.json`, `rules/*.blood`, `src/`). |
| `native/wedding/` | Shared simulation data & C/C++ bridges compiled/bundled by `native/gpui`:<br>• `sim/{package,main}.blood` — core reception Blood package<br>• `missions.json`, `situations.json`, `rounds.json`, `world.js` — compiled via `include_str!` into `native/gpui`<br>• `JoltBridge.{cpp,h}`, `FXBridge.{cpp,h}`, `Wind.c`, `vendor/FastNoiseLite.h` — compiled directly by `native/gpui/build.rs`<br>• `NavBridge.{cpp,h}` — compiled into `libNavigation.a` by `native/gpui/native.sh`<br>• `anatomy/Wardrobe/` & `materials/` — runtime character meshes/textures located by `Resources::locate()` (`native/gpui/src/data.rs`) and packaged by `native/gpui/build.sh` |
| `native/bridge.py` | Sandboxed Python 3 stdio bridge spawning local Codex / Claude Code sessions. Located at runtime by `Resources::locate()`, bundled by `native/gpui/build.sh`, and unit-tested by `native/test_bridge.py`. |

---

## 2. Build & Worktree Setup

### Standard Machine Setup

From `native/gpui/`:

```sh
./setup.sh        # Installs pinned Rust toolchain + Blood 0.0.25 if missing, runs ./native.sh and ./build.sh
```

### Fast Worktree Setup (Reusing Prebuilt Native Cache)

When working in an isolated git worktree on a machine that already has `.scratch/native`, `.scratch/rustup`, and Blood built in the main checkout, symlink the read-only caches instead of rebuilding Jolt/Detour/Effekseer/QuickJS from scratch:

```sh
MAIN_REPO=/path/to/afterimage-dream   # e.g. /Users/<user>/general/games/afterimage-dream
mkdir -p native/gpui/.scratch
ln -sfn "$MAIN_REPO/native/gpui/.scratch/native" native/gpui/.scratch/native
ln -sfn "$MAIN_REPO/native/gpui/.scratch/rustup" native/gpui/.scratch/rustup
cd native/gpui
export BLOOD="$MAIN_REPO/native/.scratch/blood"
source ./env.sh
```

What `source ./env.sh` configures:
- `CARGO_TARGET_DIR="$PWD/target"` (isolates Cargo build output per checkout/worktree)
- `RUSTUP_HOME="$PWD/.scratch/rustup"` (uses pinned toolchain from `rust-toolchain.toml` if present)
- `BLOOD` (via `blood.sh`: `BLOOD` env var → `../.scratch/blood` → `../scenery/.tools/blood` → `PATH`)
- `VOWS_NATIVE_LIBS` (prefers `.scratch/native`, falls back to `../.scratch`)

**When to re-run `./native.sh`:**
- Only when changing `native/wedding/NavBridge.{cpp,h}` or upgrading pinned native archive versions (Jolt, Recast/Detour, Effekseer, QuickJS-ng).
- Changes to `native/wedding/sim/*.blood`, `native/scenery/recipes/*.blood`, `native/layers/rules/*.blood`, `JoltBridge.{cpp,h}`, `FXBridge.{cpp,h}`, `Wind.c`, and `src/realm.c` are rebuilt automatically by Cargo's `build.rs`.

---

## 3. Verification Gates

Run all verification commands from `native/gpui/` after `source ./env.sh`.

### Required Checks Before Committing

```sh
# 1. Lint both feature configurations with warnings denied
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --features ui-checks --all-targets -- -D warnings

# 2. Full release unit & integration test suite
cargo test --release --locked --bins -- --test-threads=8

# 3. Supporting crate, Blood, and Python bridge tests (when touching those areas or doing repo-wide changes)
for pkg in ../layers/rules ../scenery/recipes ../wedding/sim; do
  (cd "$pkg" && "$BLOOD" test)
done
(cd .. && python3 -m unittest -q test_bridge)
cargo test --manifest-path ../layers/Cargo.toml --locked --lib --tests
cargo test --manifest-path ../scenery/Cargo.toml --locked --lib --tests
```

### UI Smoke Checks & Shipping Bundle

```sh
# Hidden GPUI presentation tests (portable image path + native Metal surface)
cargo run --locked --features ui-checks -- --offline --seed 1737324 --smoke .scratch/smoke
cargo run --locked --features ui-checks -- --offline --seed 1737324 --smoke-native .scratch/smoke

# Full end-to-end offline QA (runs Blood, Python, Rust, captures, smoke, and bench)
./check.sh              # or ./check.sh --headless on displayless hosts

# Shipping macOS bundle (ad-hoc signed, verifies Info.plist and zero Swift/SceneKit linkage)
./build.sh
```

> **Note:** Do not run builds and performance/timing tests concurrently — heavy CPU compilation can trip QuickJS's 20 ms CPU / 100 ms wall interrupt budget during parallel test runs.

---

## 4. `rustfmt --edition 2024` Caveat

**NEVER run `rustfmt --edition 2024 src/main.rs` or crate-wide `cargo fmt`!**

Passing `src/main.rs` to `rustfmt` causes it to walk every `mod` declaration and recursively reformat dozens of untouched submodules, creating massive merge conflicts and noisy diffs.

Always format **only** the specific leaf `.rs` files you edited:

```sh
rustfmt --edition 2024 src/path/to/edited_file.rs
```

(If you edit a module root file such as `src/main.rs` or `src/render/mod.rs`, pass `--unstable-features --skip-children` or verify with `git diff --stat` immediately after formatting that zero untouched files changed.)

---

## 5. Rendering & Simulation Philosophy

### Procedural-First, Backend-Agnostic GPU Core

- **Procedural first:** Geometry (`dream_scenery`), surface detail, lighting, flames, precipitation, ripples, and atmospheric optics are synthesized procedurally in Rust, Blood, and WGSL rather than relying on heavy external scene dumps.
- **Portable `wgpu`/WGSL core tuned for Apple Silicon Metal:** Keep game state strictly decoupled from graphics APIs. All rendering lives in `wgpu` + WGSL (`native/gpui/src/render/`, `native/scenery/src/*.wgsl`), engineered for Apple Silicon TBDR efficiency:
  - Dedicated depth-only Z-prepass (`targets: &[]`) and split additive FX passes (`stage_fx`, `floor_fx`) to avoid TBDR tiled vertex-buffer overflow.
  - Contact-hardening mipmapped floor reflections (`reflection[0]` mip chain) and low-res pre-blurred bloom (`1/4` + `1/16` res).
  - BC7/BC5 compressed textures when `TEXTURE_COMPRESSION_BC` is supported (with uncompressed fallbacks) and 16-bit triangle indices for meshes ≤ 65,536 vertices.
  - 4-slot LRU dream-layer caches so warm dream descents and wakes avoid rebuilding suspended parent rooms.

### Performance Targets

| Target Hardware | Preset | Resolution | Frame Budget |
| --- | --- | --- | --- |
| **Apple M4 Max** (Metal) | **Ultra** | `2263×1414` – `3024×1964` Retina | **< 16.7 ms** (60+ fps) |
| **Apple M1 Pro** (Metal) | **High** | `2263×1414` | **~33 ms** (30 fps) |

Always validate rendering changes with paired A/B `--bench` runs on identical seeds and resolutions (`--seed 1737324 --size 2263x1414 --quality high|ultra`) plus visual capture comparisons (`--capture`, `--shot`). See `native/gpui/perf-handoff.md` for measurement methodology and baselines.

### Strict Runtime Boundary

- **Simulation owns truth:** Blood (`wedding/sim`, `layers/rules`, `scenery/recipes`) and Rust (`game.rs`, `interaction.rs`, `navigation.rs`) own collision, pathfinding, schedules, suspicion, and win/loss conditions.
- **Bounded QuickJS sandbox (`src/realm.c`):** Every Architect edit runs in a fresh QuickJS runtime with strict memory (12 MiB), stack (192 KiB), CPU (20 ms), wall-clock (100 ms), geometry, and prop count caps — no filesystem or network bindings.
- **Role-isolated AI sessions (`native/bridge.py`, `src/persona.rs`):** Guests receive only mundane in-world perceptions and validated action tools; they never see developer prompts, raw scene diffs, or other sessions' histories.

---

## 6. Data & Mission Invariants

`native/wedding/missions.json`, `native/wedding/situations.json`, `native/wedding/rounds.json`, and `native/layers/in_frame.json` are compiled directly into the binaries and checked by `LazyLock` assertions in `native/gpui/src/data.rs` and the test suite:

1. **No early `{who}` leaks on surface clues or witnesses:**
   - Public/unbreached surface clues (`clues` outside sealed/breach-gated spaces) and `witness` briefs must **not** directly reveal `{who}` — players must use dream powers (breaching sealed walls/strongboxes, diving into guest dreams and cracking 3D Subconscious Safes, witnessing scheduled opportunities, or earning a private confidence).
   - `alignmentClue` must point to a key in `clues` whose text **never** contains `{who}` (hard-asserted in `MISSIONS`).
2. **8-host `memories` coverage:**
   - Whenever `memories` is present on a mission, it must define entries for all 8 named hosts in `NAMES` (`Mira`, `Julian`, `Ada`, `Nico`, `Tess`, `Leon`, `Inez`, `Omar`), each providing `first` (pair), `second` (partial hint), and `third` (direct `{who}` reveal) strings.
3. **Private confidence contract:**
   - `confidence.role` must match a valid entry in `JOBS`.
   - `confidence.line` **must** contain `{who}`.
   - `confidence.topics` and `confidence.request` must be non-empty.
4. **Schedule & opportunity validity:**
   - Every `program` cue location and every `opportunity.place` / `opportunity.from` must exist in `PLACES`.
   - `opportunity.during` must reference an event present in the mission's `program` with `event.seconds > opportunity.after`.

---

## 7. Privacy, Quota & Workspace Hygiene

- **Never commit or inspect private play logs:** Runtime recordings live outside the repo in `~/Library/Application Support/After the Vows GPUI/` (or `VOWS_RUNS`). They contain player transcripts, in-world prints, and spoilers — never copy them into the repository or commit them.
- **Keep scratch outputs and builds untracked:** Place temporary renders, benchmarks, and captures inside `.scratch/` (ignored by `.gitignore`). Clean up large debug artifacts in `target/` before finishing worktree tasks.
- **Never commit secrets:** Do not commit `.env*`, API keys, tokens, or personal credentials.
- **Do not spend live model quota unprompted:** Keep all automated checks `--offline`. Never run ignored `bridge::live` tests, `architect_probe`, or `--agent-check` unless explicitly requested by the user.
