set -euo pipefail
src=$(realpath "$1")
out=$(realpath "$2")
work=$PWD/data/worktrees/direct-screlu-search-coefficients
cat >"$out/Cargo.toml" <<EOF
[package]
name = "lead-checks"
version = "0.1.0"
edition = "2024"

[[bin]]
name = "checks"
path = "$src/checks.rs"

[dependencies]
minase-core = { path = "$work/crates/minase-core" }
serde_json = "=1.0.157"
[workspace]
EOF
cargo build --offline --release --jobs 1 --manifest-path "$out/Cargo.toml"
