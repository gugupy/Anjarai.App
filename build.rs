//! Embeds `assets/macos/Info.plist` in the macOS binary, so an unbundled run
//! (`cargo run`) shows "Anjarai" in the menu bar instead of the executable name.
//! A `.app` built with `cargo bundle` gets its own Info.plist as usual.

fn main() {
    println!("cargo:rerun-if-changed=assets/macos/Info.plist");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        let plist =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/macos/Info.plist");
        println!(
            "cargo:rustc-link-arg-bins=-Wl,-sectcreate,__TEXT,__info_plist,{}",
            plist.display()
        );
    }
}
