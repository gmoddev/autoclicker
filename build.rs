#![allow(non_snake_case)]
fn main() {
    let Manifest = std::path::PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("Cargo project directory"),
    )
    .join("app.manifest");
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rustc-link-arg-bin=PulseClick=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-bin=PulseClick=/MANIFESTINPUT:{}",
        Manifest.display()
    );
}
