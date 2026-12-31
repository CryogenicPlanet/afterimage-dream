# Cross-Platform Portability Guide — Borrowed Sleep (`afterimage-dream`)

Borrowed Sleep is a pure native **Rust + GPUI + `wgpu` + Blood + C/C++ FFI** game with zero Swift, SceneKit, or Python runtime dependencies.

This document describes the cross-platform architecture, build prerequisites, and current platform status across **macOS (Apple Silicon Metal 4)**, **Linux (Vulkan / X11 / Wayland)**, and **Windows (`x86_64-pc-windows-msvc`, DirectX 12 / Vulkan)**.

---

## 1. Platform Support Matrix

| Platform | GPU Backend (`wgpu 31`) | Windowing / Presentation (`gpui 0.3`) | Audio (`cpal 0.18`) | Native Libs Builder | Current Status |
| --- | --- | --- | --- | --- | --- |
| **macOS arm64** | Metal 4 (primary) | Native `NSView`/`CALayer` zero-copy surface (`--portable` fallback available) | CoreAudio | `./native.sh` | **Tier 1 (Shipping)** |
| **Linux x86_64 / aarch64** | Vulkan (primary), OpenGL ES (fallback) | X11 & Wayland via `gpui_platform` + portable `RenderImage` readback | ALSA / PipeWire-ALSA | `./native.sh` | **Tier 1.5 (Verified on Linux x86_64 NVIDIA Vulkan; 1,249/1,249 release tests pass)** |
| **Windows x86_64 (MSVC)** | DirectX 12 (primary), Vulkan (via `WGPU_BACKEND=vulkan`) | Win32 via `gpui_platform` + portable `RenderImage` readback + Win32 relative mouse capture + PerMonitorV2 High-DPI manifest | WASAPI | `.\native.ps1` / `.\setup.ps1` | **Tier 2 (Full Win32 app pipeline, Job Object cleanup, packaging & CI ready; requires Blood 0.0.25)** |

---

## 2. Cross-Platform Architecture

### 2.1 Windowing & Presentation (`native/gpui/src/present.rs`)

- **macOS (`#[cfg(target_os = "macos")]`):**
  - Embeds a dedicated `NSView` behind the GPUI HUD via `gpui::NativeView` and creates a `wgpu::Surface` using `raw-window-handle` (`AppKitWindowHandle`), eliminating GPU→CPU frame readback.
  - Mouse look uses `CoreGraphics` (`CGAssociateMouseAndMouseCursorPosition`) plus live `NSEvent` `deltaX`/`deltaY` filtering (ignoring replayed synthetic drags).
  - All `objc2`, `AppKit`, `CoreGraphics`, `NativeView`, and `SurfaceFrame` code is strictly isolated behind `#[cfg(target_os = "macos")]`.
- **Windows (`#[cfg(target_os = "windows")]`):**
  - Compiles with zero `objc2`/`AppKit` dependencies and presents via portable `wgpu` readback into `gpui::RenderImage` (`WGPU_BACKEND` defaults to DirectX 12 and supports `vulkan`).
  - `Pointer` uses a zero-dependency Win32 `user32.dll` relative capture loop (`GetForegroundWindow`, `GetClientRect`, `ClientToScreen`, `ClipCursor`, `ShowCursor`, `GetCursorPos`, `SetCursorPos`): engaging capture hides the cursor (tracking the exact `ShowCursor` decrement count so visibility never leaks), clips the cursor to the active client rectangle, warps to center, and reads displacement from center + re-warps for unbounded 360° first-person look. Focus loss (Alt-Tab / UAC), `release()`, and `Drop` always call `ClipCursor(NULL)` and restore cursor visibility.
- **Linux (`#[cfg(not(any(target_os = "macos", target_os = "windows")))]`):**
  - Compiles with zero `objc2`/`AppKit` dependencies and zero dead-code warnings.
  - Presents via the portable `wgpu` offscreen render target + BGRA readback into `gpui::RenderImage` (`img(data)`).
  - `Display::new` initializes `wgpu::Instance` with `wgpu::InstanceDescriptor::new_without_display_handle_from_env()`, so `WGPU_BACKEND` (`vulkan`, `dx12`, `gl`, `metal`), `WGPU_POWER_PREF`, and `WGPU_VALIDATION` work out of the box.
  - `Pointer` falls back to window-space pointer deltas after skipping the initial capture sample (preventing camera jumps on click).

### 2.2 GPU Core (`wgpu 31.0.1` + WGSL)

- All shaders are portable WGSL (`native/gpui/src/render/*.wgsl`, `native/scenery/src/*.wgsl`).
- Optional GPU features are queried against the active adapter rather than hardcoded:
  - `TEXTURE_COMPRESSION_BC` (BC7/BC5 textures with automatic uncompressed RGBA fallback on adapters without BC support).
  - `RG11B10UFLOAT_RENDERABLE` (HDR render target optimization when supported).
  - `TIMESTAMP_QUERY` (enabled only when `VOWS_GPU_PROFILE=1` and supported by the adapter).
- Render resolution caps in `src/graphics.rs` automatically balance bandwidth between native zero-copy surfaces (3.2 MP High / 6.4 MP Ultra) and portable readback presentation (1.3 MP High / 2.4 MP Ultra).
- Swapchain presentation uses `PresentMode::AutoVsync` when a native surface is active.

### 2.3 Audio (`cpal 0.18.2`)

- Uses `cpal::default_host().default_output_device()` with pure Rust procedural DSP and embedded 24 kHz PCM assets:
  - **macOS:** CoreAudio
  - **Linux:** ALSA (or PipeWire via `pipewire-alsa` / `libasound2`)
  - **Windows:** WASAPI
- Optional custom kick/chanson tracks can always be pointed to via `VOWS_KICK_TRACK=/path/to/track.wav` on every platform.

### 2.4 Native C/C++/Blood Simulation ABI (`native/gpui/build.rs`)

Borrowed Sleep links five pinned native components compiled purely for CPU execution (no GPU API coupling inside C++):

| Component | Version | Role | Build Output (Unix / MSVC) |
| --- | --- | --- | --- |
| **Blood** | `0.0.25` | Reception, layer-exposure, and scenery recipe rules | `libwedding.a` / `wedding.dll` + `wedding.lib` (`--emit cdylib` on Windows, + `exposure`, `scenery_recipe`) |
| **JoltPhysics** | `5.7.0` | CPU rigid-body & character physics (`JPH_USE_CPU_COMPUTE`, Metal/VK/DX12 disabled) | `libVowsJolt.a` / `VowsJolt.lib` |
| **Recast/Detour** | `1.6.0` | Navmesh pathfinding (`NavBridge.cpp`) | `libNavigation.a` / `Navigation.lib` |
| **Effekseer** | `1.80.8` | CPU particle graph (`Burst.efkefc`, Metal/GL/VK/DX disabled) | `libEffekseer.a` / `Effekseer.lib` |
| **QuickJS-ng** | `0.19.0` | Bounded Architect JS sandbox (`12 MiB` heap, `192 KiB` stack, `20 ms` CPU / `100 ms` wall on macOS; `60 ms` CPU / `200 ms` wall on non-Apple hosts) | Compiled into `realm` via `cc` |

`native/gpui/build.rs`, `native/layers/build.rs`, and `native/scenery/build.rs` handle toolchain differences cleanly:

- **macOS (Apple Clang):** `-pthread`, `-faligned-allocation`, `-fno-rtti`, `-fno-exceptions`, `-fwrapv`, links `c++`.
- **Linux (GCC / Clang):** `-pthread`, `-fno-rtti`, `-fno-exceptions`, `-fwrapv`, `-D_GNU_SOURCE` (exposing `clock_gettime` / `CLOCK_THREAD_CPUTIME_ID` on glibc), links `stdc++`.
- **Windows (MSVC):** `/Zc:__cplusplus`, `/GR-`, `/D_CRT_SECURE_NO_WARNINGS`, `/std:c11 /experimental:c11atomics` (for QuickJS `<stdatomic.h>`), `/STACK:8388608` (8 MiB main-thread stack matching macOS/Linux), resolves `*.lib` (including multi-config `Release/*.lib`), links MSVC `/MD` CRT implicitly (never `stdc++`), compiles Blood packages with `--emit cdylib --rt-prefix ...` (`wedding.dll` + `wedding.lib` import library, staged beside binaries), builds Jolt with baseline SSE2 (`-DUSE_AVX2=OFF -DUSE_AVX=OFF -DUSE_SSE4_2=OFF -DUSE_SSE4_1=OFF -DUSE_LZCNT=OFF -DUSE_TZCNT=OFF -DUSE_F16C=OFF -DUSE_FMADD=OFF`) to match `JoltBridge.cpp`, and uses `QueryPerformanceCounter`/`GetThreadTimes` in `src/realm.c` for QuickJS wall/CPU budgets.
- **Windows (GNU / MinGW):** `lib*.a`, `-fwrapv`, links `stdc++`.

### 2.5 Pure Native Rust LLM Provider Bridge (`native/gpui/src/bridge/`)

- Zero Python runtime: spawns `codex app-server` or `claude -p` directly from Rust.
- Self-invokes `<current_exe> --mcp-bridge <role> <addr> [ability]` over local loopback TCP (`127.0.0.1`), which works identically on macOS, Linux, and Windows.
- On Unix (`#[cfg(unix)]`), isolates child processes with `setsid()` and terminates the process group via `kill(-pid, SIGTERM)` on drop.
- On Windows (`#[cfg(target_os = "windows")]`), resolves `codex`/`claude` across `search_path` for `.exe`, `.cmd`, and `.bat` wrappers (so npm-installed `codex.cmd`/`claude.cmd` launch cleanly), spawns provider CLI subprocesses with `CREATE_NO_WINDOW` (`0x0800_0000`) so they never flash console windows over the game, and attaches each spawned child to a Win32 Job Object (`CreateJobObjectW` + `SetInformationJobObject` with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` + `AssignProcessToJobObject`) owned by `Guard` so dropping a session atomically terminates the entire `codex`/`claude` + `--mcp-bridge` process tree with zero orphans.

### 2.6 Bundled Resources & User Data Locations

`Resources::locate()` (`native/gpui/src/data.rs`) resolves `Wardrobe/` and `materials/` from `$DREAM_RESOURCES`, then `<exe_dir>/../Resources` (matching both `Borrowed Sleep.app/Contents/MacOS/after-the-vows` and Linux/Windows `dist/bin/after-the-vows`), then the source checkout (`native/wedding/`).

| Data | Override Env Var | macOS Default | Linux Default | Windows Default |
| --- | --- | --- | --- | --- |
| **Preferences & Mastery** | `VOWS_PREFS` | `~/Library/Application Support/After the Vows GPUI/Preferences.json` | `$XDG_CONFIG_HOME/after-the-vows/preferences.json` (or `~/.config/...`) | `%APPDATA%\After the Vows\preferences.json` |
| **Run Replays** | `VOWS_RUNS` | `~/Library/Application Support/After the Vows GPUI/Runs` | `$XDG_STATE_HOME/after-the-vows/runs` (or `~/.local/state/...`) | `%LOCALAPPDATA%\After the Vows GPUI\Runs` |
| **Custom Kick Track** | `VOWS_KICK_TRACK` | `~/Library/Application Support/After the Vows GPUI/music/kick.{wav,pcm}` | `$XDG_DATA_HOME/After the Vows/music/kick.{wav,pcm}` | `%LOCALAPPDATA%\After the Vows GPUI\music\kick.{wav,pcm}` |

---

## 3. Building on macOS (Apple Silicon)

```sh
cd native/gpui
./setup.sh      # Installs pinned Rust 1.101.0 + Blood 0.0.25, runs ./native.sh and ./build.sh
./check.sh      # Full offline QA (Blood, Rust, captures, GPUI smoke + native smoke, bench)
```

`./build.sh` produces an ad-hoc signed `Borrowed Sleep.app` bundle, validates `Info.plist` via `plutil -lint`, and asserts via `otool -L` that zero `libswift` or `SceneKit` frameworks are linked.

---

## 4. Building on Linux (x86_64 / aarch64)

### 4.1 System Prerequisites

**Ubuntu 24.04 / Debian:**
```sh
sudo apt-get update && sudo apt-get install -y \
  build-essential clang lld cmake ninja-build pkg-config curl tar unzip \
  libasound2-dev libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev \
  libvulkan-dev libwayland-dev libfontconfig1-dev libfreetype6-dev
```

**Fedora:**
```sh
sudo dnf install -y \
  gcc-c++ clang lld cmake ninja-build pkgconf-pkg-config curl tar unzip \
  alsa-lib-devel libxkbcommon-devel libxkbcommon-x11-devel libxcb-devel \
  vulkan-loader-devel wayland-devel fontconfig-devel freetype-devel
```

**Arch Linux / Omarchy:**
```sh
sudo pacman -S --needed \
  base-devel clang lld cmake ninja pkgconf curl tar unzip \
  alsa-lib libxkbcommon libxkbcommon-x11 libxcb \
  vulkan-icd-loader wayland fontconfig freetype2
```

> **Blood native backend:** Blood 0.0.25 requires **Clang 16+** and **`lld`** on Linux (or set `BLOOD_CC=/path/to/clang`).
>
> **GPU drivers:** Ensure a working Vulkan ICD is installed (`vulkaninfo --summary` — e.g., `mesa-vulkan-drivers` for AMD/Intel or proprietary NVIDIA Vulkan driver). On headless CI machines without a GPU, Mesa `lavapipe` (`mesa-vulkan-drivers`) can be used for software Vulkan rendering.

### 4.2 Rust & Blood 0.0.25

1. Install `rustup` and the pinned toolchain from `native/gpui/rust-toolchain.toml` (`1.101.0` with `clippy` and `rustfmt`).
2. `native/scenery/get-blood.sh` and `native/gpui/setup.sh` automatically download and SHA-256 verify the official **Blood 0.0.25** release for `Linux x86_64`, `Linux aarch64`, and `Darwin arm64`. You can also point to a custom install via `export BLOOD=/absolute/path/to/blood`.

### 4.3 Build, Verify, and Package

```sh
cd native/gpui
./native.sh     # Verifies SHA-256 via sha256sum, builds Jolt/Detour/Effekseer/QuickJS with Ninja or Unix Makefiles
source ./env.sh

# Lint & tests
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --features ui-checks --all-targets -- -D warnings
cargo test --release --locked --bins -- --test-threads=8

# Package dist/bin/after-the-vows + dist/Resources/ and run ldd sanity check
./build.sh
```

### 4.4 Running on Linux

```sh
./dist/bin/after-the-vows --offline

# Optional backend overrides:
WGPU_BACKEND=vulkan ./dist/bin/after-the-vows --offline
WGPU_BACKEND=gl ./dist/bin/after-the-vows --offline

# Headless verification (CI / displayless hosts):
./check.sh --headless
# Or run GPUI smoke tests under a virtual X11 framebuffer:
xvfb-run -a cargo run --locked --features ui-checks -- --offline --seed 1737324 --smoke .scratch/smoke
```

---

## 5. Building on Windows (`x86_64-pc-windows-msvc`)

### 5.1 Prerequisites

1. **Visual Studio 2022 Build Tools** (or Visual Studio 2022) with the **Desktop development with C++** workload (MSVC v143 toolset, Windows 10/11 SDK, C11 atomics support).
2. **LLVM 16+ (`clang.exe` and `lld-link.exe`)** on `PATH` (or default `C:\Program Files\LLVM\bin`, auto-detected by `setup.ps1`/`env.ps1`/`native.ps1`) — required by Blood 0.0.25 on Windows (`winget install LLVM.LLVM`).
3. **CMake >= 3.22** (and optionally **Ninja** for faster builds inside an *x64 Native Tools Command Prompt*).
4. **Rust `1.101.0`** (`x86_64-pc-windows-msvc` target, installed via `rustup`).
5. **Blood 0.0.25 (`blood-0.0.25-windows-x86_64.zip`)**: automatically downloaded and SHA-256 verified by `.\setup.ps1` into `native\.scratch\blood-0.0.25-windows-x86_64\` (preserving the required `bin\blood.exe` + `share\blood\std-store\` sibling layout), or supply an existing installation via `-Blood` / `$env:BLOOD`.

### 5.2 Quickstart (`setup.ps1`, `build.ps1`, `run.ps1`)

Open PowerShell in `native\gpui`:

```powershell
# One-shot bootstrap: verifies Rust/CMake/MSVC/LLVM, downloads & verifies Blood 0.0.25 if missing,
# builds native ABI (Jolt baseline SSE2 + Blood cdylib), and packages dist-win64\Borrowed Sleep\
.\setup.ps1

# Or pass an existing blood.exe and also create a distributable Borrowed-Sleep-win64.zip archive:
.\setup.ps1 -Blood C:\path\to\bin\blood.exe -Zip
```

For day-to-day development and verification:

```powershell
# 1. Configure CARGO_TARGET_DIR, BLOOD, and VOWS_NATIVE_LIBS (and validate static .lib outputs):
. .\env.ps1

# 2. Lint & test:
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --features ui-checks --all-targets -- -D warnings
cargo test --release --locked --bins -- --test-threads=8

# 3. Run directly through Cargo or from the packaged bundle:
.\run.ps1 --offline
.\run.ps1 -Bundled --offline

# 4. Re-stage the self-contained Windows bundle (optional -Zip):
.\build.ps1 -Zip
```

### 5.3 Windows Application Resources, High-DPI & Packaging

- **Embedded Win32 Resources (`native/gpui/build.rs` + `ui/app.rc`):**
  - On Windows targets, `build.rs` automatically locates `rc.exe` (via `PATH` or `Windows Kits\10\bin`), `llvm-rc`, or `windres` and links `OUT_DIR\app.res` into `after-the-vows.exe` (falling back softly with a `cargo:warning` if no resource compiler is present).
  - Embeds the multi-resolution (`16, 32, 48, 64, 128, 256` px RGBA PNG) `ui/moongate.ico`, `VS_VERSION_INFO` (`Borrowed Sleep`, `0.1.0.0`), and `ui/BorrowedSleep.manifest` (declaring `PerMonitorV2` High-DPI awareness, Windows 10/11 compatibility, UTF-8 `activeCodePage`, `longPathAware`, and `asInvoker` execution level).
- **Console Subsystem vs. GUI Launch:**
  - `after-the-vows.exe` keeps the standard console subsystem so CLI tools (`--offline`, `--shot`, `--capture`, `--bench`, `--smoke`, `--mcp-bridge`) print stdout/stderr cleanly in PowerShell/CI. For zero-console GUI launches, double-click `Borrowed Sleep.lnk` or `Borrowed Sleep.bat` in the staged bundle (or optionally add `#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]` in a dedicated non-CLI release build).
- **Packaged Layout (`dist-win64\Borrowed Sleep\`):**
  - `bin\after-the-vows.exe` (resolves `..\Resources` automatically via `Resources::locate()`, linked with `/STACK:8388608`)
  - `bin\wedding.dll`, `bin\exposure.dll`, `bin\scenery_recipe.dll` (Blood 0.0.25 `--emit cdylib` runtime DLLs staged alongside the executable)
  - `Resources\Wardrobe\`, `Resources\materials\`, `Resources\FastNoiseLite.h`, `Resources\moongate.ico`, and all third-party `*-LICENSE.txt` / `QuickJS-Notices.txt` notices
  - Top-level `Borrowed Sleep.bat` and `Borrowed Sleep.lnk` (Explorer shortcut with `moongate.ico`)

When launching on Windows, `wgpu` defaults to DirectX 12 and can be switched to Vulkan via:

```powershell
$env:WGPU_BACKEND = "vulkan"
.\run.ps1 -Bundled --offline
```

---

## 6. Remaining Platform Gaps (Read-Only Source Audit)

An audit of the full `native/` workspace identified the following concrete, self-contained items outside `present.rs` / `build.rs` / build scripts that remain for full Tier-1 Linux & Windows parity:

1. **~~Windows QuickJS wall/CPU clock (`native/gpui/src/realm.c`)~~ — Resolved:**
   - Implemented `#ifdef _WIN32` monotonic wall clock (`QueryPerformanceCounter` / `QueryPerformanceFrequency`) and per-thread CPU clock (`GetThreadTimes`) while keeping POSIX `CLOCK_MONOTONIC` / `CLOCK_THREAD_CPUTIME_ID` identical on macOS and Linux.
2. **~~Windows staticlib suffix & `blood.exe` lookup in supporting crates (`native/layers/build.rs`, `native/scenery/build.rs`)~~ — Resolved:**
   - Both scripts now match `native/gpui/build.rs`: `BLOOD` env override, `env::consts::EXE_SUFFIX` (`blood.exe` on Windows), and `CARGO_CFG_TARGET_ENV == "msvc"` → `exposure.lib` / `scenery_recipe.lib` (vs `lib*.a` on Unix/GNU).
3. **Blood 0.0.25 auto-downloader (`native/scenery/get-blood.sh`):**
   - Automatically fetches and SHA-256 verifies official Blood 0.0.25 tarballs for `Darwin arm64`, `Linux x86_64`, and `Linux aarch64` (Windows is handled by `.\setup.ps1`).
4. **Native zero-copy surface on Linux/Windows & relative pointer lock on Linux (`native/gpui/src/present.rs`):**
   - **Windows relative pointer lock — Resolved:** Win32 `ClipCursor` + `ShowCursor` (refcount-safe) + center-warp `GetCursorPos`/`SetCursorPos` provides unbounded 360° first-person mouselook with automatic cleanup on focus loss, `release()`, and `Drop`.
   - Linux and Windows currently use the portable `RenderImage` readback path (working and reliable, but incurs a GPU→CPU copy per frame and caps render budgets to 1.3 MP / 2.4 MP); Linux still uses window-bounded mouse deltas.
   - Future enhancement: Wayland (`zwp_pointer_constraints_v1` / `zwp_relative_pointer_v1`) and X11 (`XFixes` / `XInput2`) relative pointer lock, plus native surface embedding once `gpui::NativeView` supports non-macOS platforms.
5. **~~Windows default user data paths, provider `PATH` & Job Object process-tree cleanup (`native/gpui/src/journal.rs`, `native/gpui/src/audio/custom.rs`, `native/gpui/src/bridge/backend.rs`, `native/gpui/src/bridge/transport.rs`)~~ — Resolved:**
   - `src/graphics.rs` resolves `%APPDATA%\After the Vows\preferences.json` on Windows.
   - `src/journal.rs` (`runs_dir()`) resolves `%LOCALAPPDATA%\After the Vows GPUI\Runs` on Windows (with `APPDATA`/`USERPROFILE` fallback and `VOWS_RUNS` override), `$XDG_STATE_HOME/after-the-vows/runs` on Linux, and `~/Library/Application Support/After the Vows GPUI/Runs` on macOS.
   - `src/audio/custom.rs` (`default_music_dir()`) resolves `%LOCALAPPDATA%\After the Vows GPUI\music` on Windows (with `VOWS_KICK_TRACK` override), `$XDG_DATA_HOME/After the Vows/music` on Linux, and `~/Library/Application Support/After the Vows GPUI/music` on macOS.
   - `src/bridge/backend.rs` (`search_path()`) resolves `USERPROFILE` (`.local\bin`, `.cargo\bin`, etc.), `%APPDATA%\npm`, and `%LOCALAPPDATA%\Programs` on Windows, and omits `/opt/homebrew/bin` on Linux.
   - `src/bridge/transport.rs` spawns provider subprocesses with `CREATE_NO_WINDOW` (`0x0800_0000`) and binds them to a `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` Win32 Job Object so `Guard::drop` terminates the entire `codex`/`claude` + `--mcp-bridge` process tree atomically.
6. **Windows default serif font (`native/gpui/src/hud.rs`, line 34):**
   - Non-macOS targets request `"DejaVu Serif"`, which is standard on Linux but not preinstalled on Windows (adding a `#[cfg(target_os = "windows")] const SERIF: &str = "Georgia";` avoids fallback metric differences).
7. **Headless GPUI smoke test flag on Linux (`native/gpui/src/host.rs`, line 858):**
   - `WindowingRequest::Headless` for `--smoke` is currently gated to `#[cfg(target_os = "macos")]`. On Linux CI, use `./check.sh --headless` or run `--smoke` under `xvfb-run -a`.
