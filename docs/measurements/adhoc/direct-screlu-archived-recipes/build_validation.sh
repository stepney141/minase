#!/usr/bin/bash
set -euo pipefail
d=$(realpath "$1")
repo=$PWD/data/worktrees/direct-screlu-search-coefficients
cp "$(dirname "$0")/validation.rs" "$d/validation.rs"
cat >"$d/Cargo.toml" <<EOF
[package]
name = "validation"
version = "0.1.0"
edition = "2024"

[[bin]]
name = "validation"
path = "validation.rs"

[dependencies]
minase-core = { path = "$repo/crates/minase-core" }
minase = { path = "$repo/crates/minase" }
minase-trainer = { path = "$repo/crates/minase-trainer" }
serde_json = "=1.0.140"
sha2 = "=0.10.9"

[workspace]
EOF
cp "$repo/Cargo.lock" "$d/Cargo.lock"
cargo build --release --offline --manifest-path "$d/Cargo.toml"
