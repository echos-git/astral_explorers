use std::{env, path::PathBuf, process::Command};

#[path = "build/parts.rs"]
mod parts;

fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=build/parts.rs");
    println!("cargo:rerun-if-changed=content/parts.toml");
    println!("cargo:rerun-if-env-changed=ASTRAL_KSP_PARTS");
    let local = env::var_os("ASTRAL_KSP_PARTS")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    parts::compile(
        "content/parts.toml",
        &out.join("parts.rs"),
        local.as_deref(),
    )
    .unwrap_or_else(|err| panic!("part catalogue: {err}"));

    if env::var_os("CARGO_FEATURE_DESKTOP").is_none()
        || env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos")
    {
        return;
    }
    for file in [
        "host.m",
        "audio.m",
        "shader_set.h",
        "bindings.h",
        "reload.h",
    ] {
        println!("cargo:rerun-if-changed=native/{file}");
    }
    for source in ["host", "audio"] {
        let obj = out.join(format!("{source}.o"));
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
            ])
            .arg(format!("native/{source}.m"))
            .arg("-o")
            .arg(&obj)
            .status()
            .expect("Apple clang required to build native host");
        assert!(ok.success(), "Native {source} did not compile");
        println!("cargo:rustc-link-arg={}", obj.display());
    }
    for name in [
        "AudioToolbox",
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
