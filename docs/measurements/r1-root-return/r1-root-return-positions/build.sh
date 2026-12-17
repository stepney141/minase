#!/usr/bin/bash
set -euo pipefail
work=$(realpath "$1")
dest=$(realpath "$2")
src=$(dirname "$(realpath "$0")")
cd "$dest"
cp "$src/occurrences.rs" .
cp "$work/docs/measurements/adhoc/direct-screlu-opening-files/referee.rs" .
cat >Cargo.toml <<EOF
[package]
name = "r1-check"
version = "0.1.0"
edition = "2024"

[[bin]]
name = "occurrences"
path = "occurrences.rs"

[[bin]]
name = "referee"
path = "referee.rs"

[dependencies]
minase-core = { path = "$work/crates/minase-core" }
serde_json = "=1.0.140"

[workspace]
EOF
cargo build --offline --release -j1
