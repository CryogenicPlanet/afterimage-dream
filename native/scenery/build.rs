use std::{
    env,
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
        root.join(".tools").join(&exe),
    ] {
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from(exe)
}

fn main() {
    let is_msvc = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let blood = find_blood(&root);
    for f in ["recipes/package.blood", "recipes/main.blood"] {
        println!("cargo:rerun-if-changed={f}");
    }
    println!("cargo:rerun-if-env-changed=BLOOD");
    let scenery_lib = out.join(static_lib_filename("scenery_recipe", is_msvc));
    let status = Command::new(&blood)
        .current_dir(root.join("recipes"))
        .args([
            "build",
            ".",
            "--emit",
            "staticlib",
            "--release",
            "--rt-prefix",
            "scenery_rt",
            "--emit-header",
        ])
        .arg(out.join("recipes.h"))
        .arg("-o")
        .arg(&scenery_lib)
        .status()
        .unwrap_or_else(|e| {
            panic!(
                "Failed to launch Blood ({}): {e}. Set BLOOD to the absolute path to blood 0.0.25 or install it on PATH",
                blood.display()
            )
        });
    assert!(status.success(), "Blood did not build the scenery recipes");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=scenery_recipe");
}
