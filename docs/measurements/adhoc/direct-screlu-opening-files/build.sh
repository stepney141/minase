#!/usr/bin/bash
set -euo pipefail
d=$(realpath "$1")
work=$PWD/data/worktrees/direct-screlu-search-coefficients
src=$work/docs/measurements/adhoc/direct-screlu-opening-files
cp "$src/referee.rs" "$d/referee.rs"
cat >"$d/Cargo.toml" <<EOF
[package]
name = "referee"
version = "0.1.0"
edition = "2024"

[[bin]]
name = "referee"
path = "referee.rs"

[dependencies]
minase-core = { path = "$work/crates/minase-core" }
serde_json = "=1.0.157"
[workspace]
EOF
cargo build --offline --release --manifest-path "$d/Cargo.toml"
