use std::{
    env,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn static_lib_filename(name: &str, is_msvc: bool) -> String {
    if is_msvc {
        format!("{name}.lib")
    } else {
        format!("lib{name}.a")
    }
}

fn find_blood(root: &Path) -> PathBuf {
    if let Some(blood) = env::var_os("BLOOD").filter(|v| !v.is_empty()) {
        return PathBuf::from(blood);
    }
    let exe = format!("blood{}", env::consts::EXE_SUFFIX);
    for candidate in [
        root.join("../.scratch/blood-0.0.25-windows-x86_64/bin")
            .join(&exe),
        root.join("../.scratch/blood/bin").join(&exe),
        root.join("../.scratch/bin").join(&exe),
        root.join("../.scratch").join(&exe),
        root.join("../scenery/.tools/bin").join(&exe),
        root.join("../scenery/.tools").join(&exe),
    ] {
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from(exe)
}

/// Copy a Windows `.dll` built in `OUT_DIR` beside Cargo's target binaries
/// (`target/<profile>/` and `target/<profile>/deps/`) so `cargo run` and
/// `cargo test` can load it at runtime without modifying `PATH`.
fn stage_windows_dll(out: &Path, dll_path: &Path, file_name: &str) {
    let Some(profile_dir) = out
        .ancestors()
        .find(|p| p.file_name() == Some(OsStr::new("build")))
        .and_then(Path::parent)
    else {
        return;
    };
    let deps_dir = profile_dir.join("deps");
    if deps_dir.is_dir() {
        let _ = fs::copy(dll_path, deps_dir.join(file_name));
    }
    if profile_dir.is_dir() {
        let _ = fs::copy(dll_path, profile_dir.join(file_name));
    }
}

fn find_static_lib(dir: &Path, subdir: &str, name: &str, is_msvc: bool) -> PathBuf {
    let filename = static_lib_filename(name, is_msvc);
    let primary = dir.join(subdir).join(&filename);
    if !is_msvc || primary.is_file() {
        return primary;
    }
    // Multi-config CMake generators on Windows (Visual Studio / MSBuild) place
    // Release archives in a `Release/` subdirectory unless overridden.
    let release = dir.join(subdir).join("Release").join(&filename);
    if release.is_file() {
        return release;
    }
    primary
}

fn main() {
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_vendor = env::var("CARGO_CFG_TARGET_VENDOR").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let is_apple = target_vendor == "apple";
    let is_msvc = target_env == "msvc";
    let is_unix = env::var_os("CARGO_CFG_UNIX").is_some();

    println!("cargo:rerun-if-env-changed=VOWS_NATIVE_LIBS");
    let dir = env::var_os("VOWS_NATIVE_LIBS")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| "../.scratch".into());
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    // A cached native build can outlive changes to the simulation. Use the
    // current story for both the ABI header and the code we actually link.
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let blood = find_blood(&root);
    println!("cargo:rerun-if-env-changed=BLOOD");
    for file in ["package.blood", "main.blood"] {
        println!("cargo:rerun-if-changed=../wedding/sim/{file}");
    }
    let is_windows = target_os == "windows";
    let (emit_kind, wedding_out) = if is_windows {
        ("cdylib", out.join("wedding.dll"))
    } else {
        (
            "staticlib",
            out.join(static_lib_filename("wedding", is_msvc)),
        )
    };
    let mut blood_cmd = Command::new(&blood);
    blood_cmd.current_dir(root.join("../wedding/sim")).args([
        "build",
        ".",
        "--release",
        "--emit",
        emit_kind,
    ]);
    let status = blood_cmd
        .arg("--emit-header")
        .arg(out.join("wedding.h"))
        .arg("-o")
        .arg(&wedding_out)
        .status()
        .unwrap_or_else(|e| {
            panic!(
                "Failed to launch Blood ({}): {e}. Set BLOOD to the absolute path to Blood 0.0.25 or install it on PATH",
                blood.display()
            )
        });
    assert!(
        status.success(),
        "Blood could not build the hotel simulation"
    );
    if is_windows {
        // Blood 0.0.25 on Windows emits a cdylib (`wedding.dll`) plus its
        // MSVC import library (`wedding.lib`).
        println!("cargo:rustc-link-lib=dylib=wedding");
        stage_windows_dll(&out, &wedding_out, "wedding.dll");
    } else {
        println!("cargo:rustc-link-lib=static=wedding");
    }

    let fx = dir.join("effekseer");
    let burst = fx.join("Burst.efkefc");
    println!("cargo:rerun-if-changed={}", burst.display());
    fs::copy(&burst, out.join("Burst.efkefc")).unwrap_or_else(|e| {
        panic!(
            "Missing Effekseer graph ({}): {e}. Run ./native.sh (Unix) or .\\native.ps1 (Windows)",
            burst.display()
        )
    });
    println!("cargo:rerun-if-changed=../wedding/FXBridge.cpp");
    println!("cargo:rerun-if-changed=../wedding/FXBridge.h");
    let mut fx_build = cc::Build::new();
    fx_build
        .cpp(true)
        .std("c++17")
        .define("NDEBUG", None)
        .include(fx.join("EffekseerForCpp1.80.8/src/Effekseer"))
        .file("../wedding/FXBridge.cpp")
        .warnings(false)
        .opt_level(2);
    if is_msvc {
        fx_build
            .define("_CRT_SECURE_NO_WARNINGS", None)
            .flag_if_supported("/Zc:__cplusplus");
    }
    fx_build.compile("VowsFX");

    // Keep the small ABI wrapper in lockstep with Rust, even when a
    // previously built Jolt distribution is reused between checkouts.
    for ext in ["cpp", "h"] {
        println!("cargo:rerun-if-changed=../wedding/JoltBridge.{ext}");
    }
    let mut physics = cc::Build::new();
    if is_unix {
        physics.flag_if_supported("-pthread");
    }
    if is_apple {
        physics.flag_if_supported("-faligned-allocation");
    }
    physics
        .cpp(true)
        .std("c++17")
        .define("NDEBUG", None)
        .define("JPH_OBJECT_LAYER_BITS", Some("16"))
        .define("JPH_OBJECT_STREAM", None)
        .define("JPH_USE_CPU_COMPUTE", None);
    if is_msvc {
        physics
            .define("_CRT_SECURE_NO_WARNINGS", None)
            .flag_if_supported("/Zc:__cplusplus")
            .flag_if_supported("/GR-");
    } else {
        physics
            .flag_if_supported("-fno-rtti")
            .flag_if_supported("-fno-exceptions");
    }
    physics
        .include(dir.join("jolt/JoltPhysics-5.7.0"))
        .file("../wedding/JoltBridge.cpp")
        .warnings(false)
        .opt_level(2)
        .compile("VowsPhysics");

    for (subdir, name) in [
        ("jolt", "VowsJolt"),
        ("nav", "Navigation"),
        ("effekseer/build/src/Effekseer", "Effekseer"),
    ] {
        let from = find_static_lib(&dir, subdir, name, is_msvc);
        let dest = out.join(static_lib_filename(name, is_msvc));
        println!("cargo:rerun-if-changed={}", from.display());
        fs::copy(&from, &dest).unwrap_or_else(|e| {
            panic!(
                "{}: {e}. Run ./native.sh (Unix) or .\\native.ps1 (Windows); see docs/PORTABILITY.md.",
                from.display()
            )
        });
        println!("cargo:rustc-link-lib=static={name}");
    }
    println!("cargo:rustc-link-search=native={}", out.display());

    let qjs = dir.join("qjs");
    let js = qjs.join("quickjs-amalgam.c");
    println!("cargo:rerun-if-changed={}", js.display());
    println!("cargo:rerun-if-changed={}", qjs.join("quickjs.h").display());
    println!("cargo:rerun-if-changed=src/realm.c");
    println!("cargo:rerun-if-changed=../wedding/Wind.c");
    println!("cargo:rerun-if-changed=../wedding/vendor/FastNoiseLite.h");
    let mut realm = cc::Build::new();
    realm.define("NDEBUG", None).warnings(false).opt_level(2);
    if is_msvc {
        realm
            .define("_CRT_SECURE_NO_WARNINGS", None)
            .flag_if_supported("/std:c11")
            .flag_if_supported("/experimental:c11atomics");
    } else {
        realm.flag_if_supported("-fwrapv");
        if target_os == "linux" {
            // Expose POSIX clock_gettime / CLOCK_THREAD_CPUTIME_ID on glibc.
            realm.define("_GNU_SOURCE", None);
        }
    }
    realm
        .include(&out)
        .include(qjs)
        .file(js)
        .file("src/realm.c")
        .file("../wedding/Wind.c")
        .compile("realm");

    // Link the platform C++ standard library for prebuilt static archives
    // (VowsJolt, Navigation, Effekseer). MSVC links its CRT implicitly via /MD.
    if is_apple {
        println!("cargo:rustc-link-lib=c++");
    } else if !is_msvc {
        println!("cargo:rustc-link-lib=stdc++");
    }

    // Match macOS/Linux 8 MiB main-thread stack on Windows MSVC (default is 1 MiB).
    if is_msvc {
        println!("cargo:rustc-link-arg=/STACK:8388608");
    }

    if target_os == "windows" {
        compile_windows_resources(&root, &out, is_msvc);
    }
}

enum RcKind {
    MsvcRc,
    LlvmRc,
    Windres,
}

fn find_on_path(candidates: &[&str]) -> Option<PathBuf> {
    let paths = env::var_os("PATH")?;
    for dir in env::split_paths(&paths) {
        for name in candidates {
            let full = dir.join(name);
            if full.is_file() {
                return Some(full);
            }
        }
    }
    None
}

fn find_windows_kit_rc() -> Option<PathBuf> {
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        Ok("x86") => "x86",
        _ => "x64",
    };
    let mut roots = Vec::new();
    if let Some(sdk) = env::var_os("WindowsSdkDir").filter(|v| !v.is_empty()) {
        roots.push(PathBuf::from(sdk).join("bin"));
    }
    for var in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(pf) = env::var_os(var).filter(|v| !v.is_empty()) {
            roots.push(PathBuf::from(pf).join("Windows Kits/10/bin"));
        }
    }
    for bin_root in roots {
        let Ok(entries) = fs::read_dir(&bin_root) else {
            continue;
        };
        let mut versions: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        versions.sort();
        for ver in versions.into_iter().rev() {
            let rc = ver.join(arch).join("rc.exe");
            if rc.is_file() {
                return Some(rc);
            }
        }
    }
    None
}

fn find_resource_compiler(is_msvc: bool) -> Option<(RcKind, PathBuf)> {
    if is_msvc {
        if let Some(rc) = find_on_path(&["rc.exe", "rc"]) {
            return Some((RcKind::MsvcRc, rc));
        }
        if let Some(rc) = find_windows_kit_rc() {
            return Some((RcKind::MsvcRc, rc));
        }
        if let Some(rc) = find_on_path(&["llvm-rc.exe", "llvm-rc"]) {
            return Some((RcKind::LlvmRc, rc));
        }
        if let Some(rc) = find_on_path(&["windres.exe", "windres"]) {
            return Some((RcKind::Windres, rc));
        }
    } else {
        if let Some(rc) = find_on_path(&["windres.exe", "x86_64-w64-mingw32-windres", "windres"]) {
            return Some((RcKind::Windres, rc));
        }
        if let Some(rc) = find_on_path(&["llvm-rc.exe", "llvm-rc"]) {
            return Some((RcKind::LlvmRc, rc));
        }
        if let Some(rc) = find_on_path(&["rc.exe", "rc"]) {
            return Some((RcKind::MsvcRc, rc));
        }
    }
    None
}

fn compile_windows_resources(root: &Path, out: &Path, is_msvc: bool) {
    let ui_dir = root.join("ui");
    for file in ["app.rc", "moongate.ico", "BorrowedSleep.manifest"] {
        println!("cargo:rerun-if-changed=ui/{file}");
    }
    let Some((kind, compiler)) = find_resource_compiler(is_msvc) else {
        println!(
            "cargo:warning=No Windows resource compiler (rc.exe, llvm-rc, or windres) found; building without embedded icon/manifest"
        );
        return;
    };
    let output = match (&kind, is_msvc) {
        (RcKind::Windres, false) => out.join("app.o"),
        _ => out.join("app.res"),
    };
    let mut cmd = Command::new(&compiler);
    cmd.current_dir(&ui_dir);
    match kind {
        RcKind::MsvcRc => {
            cmd.arg("/nologo").arg("/fo").arg(&output).arg("app.rc");
        }
        RcKind::LlvmRc => {
            cmd.arg("/fo").arg(&output).arg("app.rc");
        }
        RcKind::Windres => {
            cmd.args([
                "-O",
                if is_msvc { "res" } else { "coff" },
                "-i",
                "app.rc",
                "-o",
            ])
            .arg(&output);
        }
    }
    let status = match cmd.status() {
        Ok(status) => status,
        Err(e) => {
            println!(
                "cargo:warning=Failed to invoke Windows resource compiler ({}): {e}; continuing without embedded icon/manifest",
                compiler.display()
            );
            return;
        }
    };
    assert!(
        status.success(),
        "Windows resource compiler ({}) failed compiling ui/app.rc",
        compiler.display()
    );
    println!(
        "cargo:rustc-link-arg-bin=after-the-vows={}",
        output.display()
    );
}
