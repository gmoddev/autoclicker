#![allow(non_snake_case)]
fn main() {
    use std::{env, fs, path::PathBuf, process::Command};
    let Root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let Out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let Rc = Out.join("PulseClick.rc");
    let Res = Out.join("PulseClick.res");
    fs::write(
        &Rc,
        format!(
            "1 ICON \"{}\"\n",
            Root.join("resources/PulseClick.ico")
                .display()
                .to_string()
                .replace('\\', "/")
        ),
    )
    .unwrap();
    let Sdk = PathBuf::from(
        env::var_os("ProgramFiles(x86)").unwrap_or_else(|| "C:/Program Files (x86)".into()),
    )
    .join("Windows Kits/10/bin");
    let mut Candidates = fs::read_dir(Sdk)
        .into_iter()
        .flatten()
        .flatten()
        .map(|E| E.path().join("x64/rc.exe"))
        .filter(|P| P.exists())
        .collect::<Vec<_>>();
    Candidates.sort();
    let Compiler = Candidates.pop().unwrap_or_else(|| PathBuf::from("rc.exe"));
    let Status = Command::new(Compiler)
        .arg("/nologo")
        .arg("/fo")
        .arg(&Res)
        .arg(&Rc)
        .status()
        .expect("Windows SDK resource compiler");
    assert!(Status.success(), "Icon resource compilation failed");
    println!("cargo:rerun-if-changed=resources/PulseClick.ico");
    println!("cargo:rustc-link-arg={}", Res.display());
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
