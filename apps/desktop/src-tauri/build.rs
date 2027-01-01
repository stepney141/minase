use std::num::NonZeroU64;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct StandardNet {
    hf_repo: String,
    hf_revision: String,
    hf_path: String,
    filename: String,
    bytes: NonZeroU64,
    sha256: String,
}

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
    let metadata_path = "../../standard-net.json";
    println!("cargo:rerun-if-changed={metadata_path}");
    let metadata = std::fs::read_to_string(metadata_path).expect("read apps/standard-net.json");
    let net: StandardNet = serde_json::from_str(&metadata).expect("parse apps/standard-net.json");
    assert_eq!(
        net.hf_path.rsplit('/').next(),
        Some(net.filename.as_str()),
        "apps/standard-net.json: filename must match the last component of hf_path"
    );
    println!("cargo:rustc-env=MINASE_NET_FILENAME={}", net.filename);
    println!("cargo:rustc-env=MINASE_NET_HF_REPO={}", net.hf_repo);
    println!("cargo:rustc-env=MINASE_NET_HF_REVISION={}", net.hf_revision);
    println!("cargo:rustc-env=MINASE_NET_SIZE_BYTES={}", net.bytes);
    println!("cargo:rustc-env=MINASE_NET_SHA256={}", net.sha256);
    tauri_build::build();
}
