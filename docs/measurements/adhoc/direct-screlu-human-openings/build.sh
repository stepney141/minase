set -euo pipefail
source_dir=$(realpath "$1")
probe=$(realpath "$2")
out=$(realpath "$3")
work=$PWD/data/worktrees/direct-screlu-search-coefficients
common=$work/docs/measurements/adhoc/direct-screlu-short-wins/tail.rs
{
    sed -n -e '/^use minase_core/p' -e '/^use serde_json/p' -e '/^fn won(/,/^\/\/ An alternative/{ /^\/\//!p; }' "$common"
    sed -n '/^fn forced(/,/^}$/p' "$probe/probe-body.rs"
    cat "$source_dir/start.rs"
} >"$out/main.rs"
cat >"$out/Cargo.toml" <<EOF
[package]
name = "human-openings"
version = "0.1.0"
edition = "2024"

[[bin]]
name = "start"
path = "main.rs"

[dependencies]
minase-core = { path = "$work/crates/minase-core" }
serde_json = "=1.0.157"
[workspace]
EOF
cargo build --offline --release --jobs 1 --manifest-path "$out/Cargo.toml"