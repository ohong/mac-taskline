use std::{env, process::Command};
fn main() {
    let arch = if env::var("CARGO_CFG_TARGET_ARCH").unwrap() == "aarch64" {
        "arm64"
    } else {
        "x86_64"
    };
    let out = env::var("OUT_DIR").unwrap();
    println!("cargo:rerun-if-changed=native/mac.m");
    assert!(
        Command::new("xcrun")
            .args([
                "clang",
                "-arch",
                arch,
                "-mmacosx-version-min=13.0",
                "-fobjc-arc",
                "-O2",
                "-c",
                "native/mac.m",
                "-o",
                &format!("{out}/mac.o")
            ])
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-arg={out}/mac.o");
    for lib in ["AppKit", "IOKit", "Carbon", "Metal", "CoreServices"] {
        println!("cargo:rustc-link-lib=framework={lib}");
    }
}
