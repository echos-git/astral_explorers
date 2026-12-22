use std::{env, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=native/host.m");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let obj = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("host.o");
    let ok = Command::new("clang")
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
