fn main() {
    // Match the controller's previous thumbnail exactly, without decoding
    // a 2048x768 PNG or allocating resize scratch space on every launch.
    println!("cargo:rerun-if-changed=assets/preview.png");
    let artwork = image::open("assets/preview.png")
        .expect("preview artwork")
        .thumbnail(1024, 384)
        .into_rgba8();
    assert_eq!(artwork.dimensions(), (1024, 384));
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(out.join("preview.rgba"), artwork.as_raw()).expect("write preview artwork");

    println!("cargo:rustc-check-cfg=cfg(updater)");
    println!("cargo:rerun-if-env-changed=OPEN360_SDK");
    if let Ok(sdk) = std::env::var("OPEN360_SDK") {
        println!("cargo:rustc-cfg=updater");
        if std::env::var("CARGO_CFG_TARGET_OS").unwrap() == "macos" {
            println!("cargo:rustc-link-search=framework={sdk}");
            println!("cargo:rustc-link-lib=framework=Sparkle");
            println!("cargo:rustc-link-arg=-Wl,-rpath,@executable_path/../Frameworks");
        } else {
            println!("cargo:rustc-link-search=native={sdk}/x64/Release");
            println!("cargo:rustc-link-lib=dylib=WinSparkle");
        }
    }
    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => {}
        Ok("windows") => {
            println!("cargo:rerun-if-changed=packaging/open360.rc");
            println!("cargo:rerun-if-changed=assets/Open360.ico");
            let version = std::env::var("CARGO_PKG_VERSION").unwrap();
            let numeric = version.replace("-alpha.", ".").replace('.', ",");
            let resource = std::fs::read_to_string("packaging/open360.rc")
                .unwrap()
                .replace("@NUMERIC@", &numeric)
                .replace("@VERSION@", &version);
            let rc = out.join("open360.rc");
            std::fs::write(&rc, resource).unwrap();
            embed_resource::compile(rc, embed_resource::NONE)
                .manifest_required()
                .expect("Windows application icon");
        }
        _ => panic!("Open360 Link supports macOS and Windows"),
    }
}
