#!/usr/bin/bash
set -euo pipefail
out=$(realpath "$1")
repo=$PWD/data/worktrees/direct-screlu-search-coefficients
cp "$(dirname "$0")/snapshot.rs" "$out/snapshot.rs"
cat >"$out/Cargo.toml" <<EOF
[package]
name = "snapshot"
version = "0.1.0"
edition = "2024"

[[bin]]
name = "snapshot"
path = "snapshot.rs"

[dependencies]
minase-trainer = { path = "$repo/crates/minase-trainer" }

[workspace]
EOF
cp "$repo/Cargo.lock" "$out/Cargo.lock"
cargo build --offline --manifest-path "$out/Cargo.toml"
