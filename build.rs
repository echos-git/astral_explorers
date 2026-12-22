use std::{env, path::PathBuf, process::Command};

#[path = "build/parts.rs"]
mod parts;

fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=build/parts.rs");
    println!("cargo:rerun-if-changed=content/parts.toml");
    parts::compile("content/parts.toml", &out.join("parts.rs"))
        .unwrap_or_else(|err| panic!("content/parts.toml: {err}"));

    if env::var_os("CARGO_FEATURE_DESKTOP").is_none()
        || env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos")
    {
        return;
    }
    for file in ["host.m", "shader_set.h", "bindings.h", "reload.h"] {
        println!("cargo:rerun-if-changed=native/{file}");
    }
    let obj = out.join("host.o");
    let mut clang = Command::new("clang");
    if env::var_os("CARGO_FEATURE_DEV_SHADERS").is_some()
        && env::var("PROFILE").as_deref() == Ok("debug")
    {
        clang.arg("-DASTRAL_EXPLORERS_DEV_SHADERS");
    }
    let ok = clang
        .args([
            "-O3",
            "-fobjc-arc",
            "-fmodules-cache-path=target/module-cache",
            "-fblocks",
            "-c",
            "native/host.m",
            "-o",
        ])
        .arg(&obj)
        .status()
        .expect("Apple clang required to build Metal host");
    assert!(ok.success(), "Native Metal host did not compile");
    println!("cargo:rustc-link-arg={}", obj.display());
    for name in [
        "Cocoa",
        "QuartzCore",
        "Metal",
        "MetalKit",
        "CoreText",
        "CoreGraphics",
        "ImageIO",
        "Foundation",
    ] {
        println!("cargo:rustc-link-lib=framework={name}");
    }
    println!("cargo:rustc-link-lib=objc");
}
