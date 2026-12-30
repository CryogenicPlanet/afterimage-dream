use std::{env, path::PathBuf, process::Command};
fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let blood = env::var_os("BLOOD").map(PathBuf::from).unwrap_or_else(|| {
        let local = root.join("../.scratch/blood");
        if local.is_file() {
            local
        } else {
            "blood".into()
        }
    });
    for f in ["rules/package.blood", "rules/main.blood"] {
        println!("cargo:rerun-if-changed={f}");
    }
    println!("cargo:rerun-if-env-changed=BLOOD");
    let status = Command::new(blood)
        .current_dir(root.join("rules"))
        .args([
            "build",
            ".",
            "--emit",
            "staticlib",
            "--release",
            "--rt-prefix",
            "exposure_rt",
            "--emit-header",
        ])
        .arg(out.join("rules.h"))
        .arg("-o")
        .arg(out.join("libexposure.a"))
        .status()
        .expect("Set BLOOD to the absolute path to blood 0.0.25 or install it on PATH");
    assert!(status.success(), "Blood did not build the exposure rules");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=exposure");
}
