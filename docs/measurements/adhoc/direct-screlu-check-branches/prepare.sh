#!/usr/bin/bash
set -euo pipefail
src=$(dirname "$(realpath "$0")")
work=$PWD/data/worktrees/direct-screlu-search-coefficients
d=$(realpath "$1")
git -C "$work" diff --quiet 92755751 -- crates Cargo.toml Cargo.lock
cp "$src/strategy.rs" "$src/hash.rs" "$d/"
cat >"$d/Cargo.toml" <<EOF
[package]
name = "strategy"
version = "0.1.0"
edition = "2024"
[[bin]]
name = "strategy"
path = "strategy.rs"
[[bin]]
name = "hash"
path = "hash.rs"
[dependencies]
minase = { path = "$work/crates/minase", default-features = false }
minase-core = { path = "$work/crates/minase-core" }
serde_json = "=1.0.140"
[workspace]
EOF
CARGO_BUILD_JOBS=1 cargo build --release --offline --manifest-path "$d/Cargo.toml"
