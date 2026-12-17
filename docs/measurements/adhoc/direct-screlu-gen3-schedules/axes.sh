#!/usr/bin/bash
set -euo pipefail
d=$(realpath "$1")
work=$PWD/data/worktrees/direct-screlu-search-coefficients
mkdir "$d"
cp "$(dirname "$0")/axes.rs" "$d/axes.rs"
cat >"$d/Cargo.toml" <<EOF
[package]
name = "axes"
edition = "2024"
version = "0.1.0"

[[bin]]
name = "axes"
path = "axes.rs"

[dependencies]
minase-core = { path = "$work/crates/minase-core" }
minase = { path = "$work/crates/minase" }
minase-trainer = { path = "$work/crates/minase-trainer" }

[workspace]
EOF
cp "$work/Cargo.lock" "$d/Cargo.lock"
cargo build --offline --release --manifest-path "$d/Cargo.toml"
