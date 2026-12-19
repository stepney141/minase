#!/usr/bin/bash
set -euo pipefail
d=$(realpath "$1")
work=$PWD/data/worktrees/direct-screlu-search-coefficients
cp "$(dirname "$0")/values.rs" "$d/values.rs"
cat >"$d/Cargo.toml" <<EOF
[package]
name = "values"
edition = "2024"
version = "0.1.0"

[[bin]]
name = "values"
path = "values.rs"

[dependencies]
minase-core = { path = "$work/crates/minase-core" }
minase = { path = "$work/crates/minase" }
minase-trainer = { path = "$work/crates/minase-trainer" }
serde_json = "=1.0.157"

[workspace]
EOF
cp "$work/Cargo.lock" "$d/Cargo.lock"
cargo build --offline --release --manifest-path "$d/Cargo.toml"
