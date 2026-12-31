use std::{
    env, fs,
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
        root.join("../.scratch").join(&exe),
        root.join("../scenery/.tools").join(&exe),
    ] {
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from(exe)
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
    let wedding_lib = out.join(static_lib_filename("wedding", is_msvc));
    let status = Command::new(&blood)
        .current_dir(root.join("../wedding/sim"))
        .args([
            "build",
            ".",
            "--release",
            "--emit",
            "staticlib",
            "--emit-header",
        ])
        .arg(out.join("wedding.h"))
        .arg("-o")
        .arg(&wedding_lib)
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
    println!("cargo:rustc-link-lib=static=wedding");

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
    realm.warnings(false).opt_level(2);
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
}
