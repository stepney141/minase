fn main() {
    let manifest = "../../../crates/minase/Cargo.toml";
    println!("cargo:rerun-if-changed={manifest}");
    let contents = std::fs::read_to_string(manifest).expect("read minase Cargo.toml");
    let version = contents
        .lines()
        .map(str::trim)
        .skip_while(|line| *line != "[package]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .find_map(|line| {
            let (key, value) = line.split_once('=')?;
            (key.trim() == "version").then_some(value.trim())
        })
        .and_then(|value| value.strip_prefix('"')?.strip_suffix('"'))
        .filter(|value| !value.is_empty())
        .expect("minase package version");
    println!("cargo:rustc-env=MINASE_ENGINE_VERSION={version}");
    tauri_build::build();
}
