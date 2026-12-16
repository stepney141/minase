#!/usr/bin/bash
set -euo pipefail
src=$(dirname "$(realpath "$0")")
work=$(realpath "$1")
dest=$(realpath "$2")
test ! -e "$dest/Cargo.toml"
cat >"$dest/Cargo.toml" <<EOF
[package]
name = "choices"
version = "0.1.0"
edition = "2024"
[[bin]]
name = "choices"
path = "$src/choices.rs"
[dependencies]
minase = { path = "$work/crates/minase", default-features = false }
minase-core = { path = "$work/crates/minase-core" }
serde_json = "=1.0.140"
[workspace]
EOF
CARGO_BUILD_JOBS=1 cargo build --offline --release --manifest-path "$dest/Cargo.toml"
