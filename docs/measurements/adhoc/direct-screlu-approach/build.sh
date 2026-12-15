#!/usr/bin/bash
set -euo pipefail
d=$(realpath "$1")
work=$PWD/data/worktrees/direct-screlu-search-coefficients
cp "$(dirname "$0")/leads.rs" "$d/leads.rs"
cp "$work/crates/minase/src/eval/handcrafted.rs" "$d/handcrafted.rs"
cat >"$d/Cargo.toml" <<EOF
[package]
name = "leads"
version = "0.1.0"
edition = "2024"

[[bin]]
name = "leads"
path = "leads.rs"

[dependencies]
minase-core = { path = "$work/crates/minase-core" }
serde_json = "=1.0.157"
[workspace]
EOF
cargo build --offline --release --manifest-path "$d/Cargo.toml"
