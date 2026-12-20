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

    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => {}
        Ok("windows") => {
            println!("cargo:rerun-if-changed=packaging/open360.rc");
            println!("cargo:rerun-if-changed=assets/Open360.ico");
            embed_resource::compile("packaging/open360.rc", embed_resource::NONE)
                .manifest_required()
                .expect("Windows application icon");
        }
        _ => panic!("Open360 Link supports macOS and Windows"),
    }
}
