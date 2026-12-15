#!/usr/bin/bash
set -euo pipefail
d=$(realpath "$1")
work=$PWD/data/worktrees/direct-screlu-search-coefficients
cp "$(dirname "$0")/escape.rs" "$d/escape.rs"
cp "$work/crates/minase/src/eval/handcrafted.rs" "$d/handcrafted.rs"
cat >"$d/Cargo.toml" <<EOF
[package]
name = "escape"
version = "0.1.0"
edition = "2024"

[[bin]]
name = "escape"
path = "escape.rs"

[dependencies]
minase-core = { path = "$work/crates/minase-core" }
serde_json = "=1.0.157"
[workspace]
EOF
cargo build --offline --release --manifest-path "$d/Cargo.toml"
