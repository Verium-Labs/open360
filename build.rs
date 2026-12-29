fn main() {
    // Decode the small transparent webcam once at build time.
    println!("cargo:rerun-if-changed=assets/preview.png");
    let artwork = image::open("assets/preview.png")
        .expect("preview artwork")
        .into_rgba8();
    assert_eq!(artwork.dimensions(), (200, 130));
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
            println!("cargo:rerun-if-changed=Cargo.toml");
            let manifest: toml::Value = include_str!("Cargo.toml").parse().unwrap();
            let build = manifest["package"]["metadata"]["release"]["build"]
                .as_integer()
                .unwrap();
            println!("cargo:rustc-env=OPEN360_BUILD={build}");
            println!("cargo:rerun-if-changed=assets/windows/open360.rc");
            println!("cargo:rerun-if-changed=assets/Open360.ico");
            let version = std::env::var("CARGO_PKG_VERSION").unwrap();
            let numeric = version.replace("-alpha.", ".").replace('.', ",");
            let resource = std::fs::read_to_string("assets/windows/open360.rc")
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
