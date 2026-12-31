use std::{
    env,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn copy_dll_to_target(dll: &Path, out: &Path) {
    let Some(file_name) = dll.file_name() else {
        return;
    };
    let Some(profile_dir) = out
        .ancestors()
        .find(|p| p.file_name() == Some(OsStr::new("build")))
        .and_then(Path::parent)
    else {
        return;
    };
    for dir in [profile_dir.to_path_buf(), profile_dir.join("deps")] {
        if dir.is_dir() {
            let dest = dir.join(file_name);
            let _ = fs::copy(dll, &dest);
        }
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

fn main() {
    let is_windows = env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let blood = find_blood(&root);
    for f in ["rules/package.blood", "rules/main.blood"] {
        println!("cargo:rerun-if-changed={f}");
    }
    println!("cargo:rerun-if-env-changed=BLOOD");
    // Blood 0.0.25 supports --emit cdylib (not staticlib) on Windows MSVC,
    // emitting exposure.dll + exposure.lib + rules.h with --rt-prefix support.
    let (emit, exposure_out, link_kind) = if is_windows {
        ("cdylib", out.join("exposure.dll"), "dylib")
    } else {
        ("staticlib", out.join("libexposure.a"), "static")
    };
    let status = Command::new(&blood)
        .current_dir(root.join("rules"))
        .args([
            "build",
            ".",
            "--emit",
            emit,
            "--release",
            "--rt-prefix",
            "exposure_rt",
            "--emit-header",
        ])
        .arg(out.join("rules.h"))
        .arg("-o")
        .arg(&exposure_out)
        .status()
        .unwrap_or_else(|e| {
            panic!(
                "Failed to launch Blood ({}): {e}. Set BLOOD to the absolute path to blood 0.0.25 or install it on PATH",
                blood.display()
            )
        });
    assert!(status.success(), "Blood did not build the exposure rules");
    if is_windows {
        copy_dll_to_target(&exposure_out, &out);
    }
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib={link_kind}=exposure");
}
