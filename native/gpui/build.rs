use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-env-changed=VOWS_NATIVE_LIBS");
    let dir = env::var_os("VOWS_NATIVE_LIBS")
        .map(PathBuf::from)
        .unwrap_or_else(|| "../.scratch".into());
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    // A cached native build can outlive changes to the simulation. Use the
    // current story for both the ABI header and the code we actually link.
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let blood = env::var_os("BLOOD").map(PathBuf::from).unwrap_or_else(|| {
        let local = root.join("../.scratch/blood");
        if local.is_file() {
            local
        } else {
            "blood".into()
        }
    });
    println!("cargo:rerun-if-env-changed=BLOOD");
    for file in ["package.blood", "main.blood"] {
        println!("cargo:rerun-if-changed=../wedding/sim/{file}");
    }
    let status = Command::new(blood)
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
        .arg(out.join("libwedding.a"))
        .status()
        .expect("Set BLOOD to the absolute path to Blood 0.0.25 or install it on PATH");
    assert!(
        status.success(),
        "Blood could not build the hotel simulation"
    );
    println!("cargo:rustc-link-lib=static=wedding");
    let fx = dir.join("effekseer");
    let burst = fx.join("Burst.efkefc");
    println!("cargo:rerun-if-changed={}", burst.display());
    fs::copy(burst, out.join("Burst.efkefc")).expect("Missing Effekseer graph. Run ./native.sh");
    println!("cargo:rerun-if-changed=../wedding/FXBridge.cpp");
    println!("cargo:rerun-if-changed=../wedding/FXBridge.h");
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .define("NDEBUG", None)
        .include(fx.join("EffekseerForCpp1.80.8/src/Effekseer"))
        .file("../wedding/FXBridge.cpp")
        .warnings(false)
        .opt_level(2)
        .compile("VowsFX");
    // Keep the small ABI wrapper in lockstep with Rust, even when a
    // previously built Jolt distribution is reused between checkouts.
    for ext in ["cpp", "h"] {
        println!("cargo:rerun-if-changed=../wedding/JoltBridge.{ext}");
    }
    let mut physics = cc::Build::new();
    if std::env::var_os("CARGO_CFG_UNIX").is_some() {
        physics.flag_if_supported("-pthread");
    }
    if std::env::var("CARGO_CFG_TARGET_VENDOR").as_deref() == Ok("apple") {
        physics.flag_if_supported("-faligned-allocation");
    }
    physics
        .cpp(true)
        .std("c++17")
        .define("NDEBUG", None)
        .define("JPH_OBJECT_LAYER_BITS", Some("16"))
        .define("JPH_OBJECT_STREAM", None)
        .define("JPH_USE_CPU_COMPUTE", None)
        .flag_if_supported("-fno-rtti")
        .flag_if_supported("-fno-exceptions")
        .include(dir.join("jolt/JoltPhysics-5.7.0"))
        .file("../wedding/JoltBridge.cpp")
        .warnings(false)
        .opt_level(2)
        .compile("VowsPhysics");
    for (source, name) in [
        ("jolt/libVowsJolt.a", "VowsJolt"),
        ("nav/libNavigation.a", "Navigation"),
        ("effekseer/build/src/Effekseer/libEffekseer.a", "Effekseer"),
    ] {
        let from = dir.join(source);
        println!("cargo:rerun-if-changed={}", from.display());
        fs::copy(&from, out.join(format!("lib{name}.a"))).unwrap_or_else(|e| {
            panic!(
                "{}: {e}. See README.md for native dependencies.",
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
    cc::Build::new()
        .warnings(false)
        .flag_if_supported("-fwrapv")
        .opt_level(2)
        .include(&out)
        .include(qjs)
        .file(js)
        .file("src/realm.c")
        .file("../wedding/Wind.c")
        .compile("realm");
    println!(
        "cargo:rustc-link-lib={}",
        if env::var("CARGO_CFG_TARGET_VENDOR").as_deref() == Ok("apple") {
            "c++"
        } else {
            "stdc++"
        }
    );
}
