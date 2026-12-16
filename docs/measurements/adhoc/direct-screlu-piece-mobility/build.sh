#!/usr/bin/bash
set -euo pipefail
d=$(realpath "$1")
work=$PWD/data/worktrees/direct-screlu-search-coefficients
src=$work/docs/measurements/adhoc/direct-screlu-piece-mobility
cp "$src/replay.rs" "$d/replay.rs"
cp "$src/trace.rs" "$d/trace.rs"
cat >"$d/Cargo.toml" <<EOF
[package]
name = "mobility"
version = "0.1.0"
edition = "2024"

[[bin]]
name = "mobility"
path = "replay.rs"

[[bin]]
name = "trace"
path = "trace.rs"

[dependencies]
minase-core = { path = "$work/crates/minase-core" }
serde_json = "=1.0.157"
[workspace]
EOF
cargo build --offline --release --manifest-path "$d/Cargo.toml"
