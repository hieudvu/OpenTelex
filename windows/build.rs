// Puts the icon and version (OpenTelex.rc) into OpenTelex.exe.
// The version is OPENTELEX_VERSION when set (build.ps1 -Version, from the release tag),
// else the one in Cargo.toml.
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=OpenTelex.rc");
    println!("cargo:rerun-if-changed=OpenTelex.ico");
    println!("cargo:rerun-if-env-changed=OPENTELEX_VERSION");
    if std::env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let version = std::env::var("OPENTELEX_VERSION")
        .unwrap_or_else(|_| std::env::var("CARGO_PKG_VERSION").unwrap());
    // "3.0.1-beta.2" is 3,0,1,0: Windows wants four numbers
    let mut numbers: Vec<u16> = version
        .split(['-', '+'])
        .next()
        .unwrap()
        .split('.')
        .map(|part| part.parse().unwrap_or(0))
        .collect();
    numbers.resize(4, 0);
    let numbers = numbers.iter().map(u16::to_string).collect::<Vec<_>>().join(",");

    let root = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let icon = Path::new(&root).join("OpenTelex.ico").display().to_string().replace('\\', "/");
    let script = std::fs::read_to_string(Path::new(&root).join("OpenTelex.rc"))
        .unwrap()
        .replace("@ICON@", &icon)
        .replace("@NUMBERS@", &numbers)
        .replace("@VERSION@", &version);
    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("OpenTelex.rc");
    std::fs::write(&out, script).unwrap();
    embed_resource::compile(&out, embed_resource::NONE).manifest_optional().unwrap();
}
