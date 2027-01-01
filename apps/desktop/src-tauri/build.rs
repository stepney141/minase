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
    println!(
        "cargo:rustc-env=MINASE_NET_FILENAME=minase-nnue-direct_a_128-lishogi-20261215-546d2085.nnue"
    );
    println!("cargo:rustc-env=MINASE_NET_HF_REPO=stepney141/minase-nets");
    println!("cargo:rustc-env=MINASE_NET_HF_REVISION=c26d6297bfec48871bbba835caf912d7fa35216d");
    println!(
        "cargo:rustc-env=MINASE_NET_SHA256=546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7"
    );
    tauri_build::build();
}
