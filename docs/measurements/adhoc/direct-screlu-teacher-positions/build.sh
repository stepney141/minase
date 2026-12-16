#!/usr/bin/bash
set -euo pipefail
src=$(dirname "$(realpath "$0")")
d=$(realpath "$1")
work=$PWD/data/worktrees/direct-screlu-search-coefficients
mkdir "$d/engine"
git -C "$work" archive 294463f2aa1894e11cb0164ab77e6d7d7b637234 Cargo.toml Cargo.lock crates | tar -xC "$d/engine"

# Check each immutable model once and share the trainer's per-position calculation.
cd "$d"
dir=engine/crates/minase-trainer/src/nnue/layerstack
cat >>"$dir/mod.rs" <<'EOF'
/// Evaluate one immutable, fully checked set of parameters on successive positions.
pub fn predictor(weights: &Parameters) -> Result<impl Fn(&Features) -> f64 + '_> {
    weights.validate()?;
    Ok(move |features: &Features| reference::forward_validated(weights, features).output)
}
EOF
cp engine/crates/minase/src/eval/handcrafted.rs .
cp "$src/observations.rs" .
cp engine/Cargo.lock .
cat >Cargo.toml <<'EOF'
[package]
name = "observations"
version = "0.1.0"
edition = "2024"

[[bin]]
name = "observations"
path = "observations.rs"

[dependencies]
minase-core = { path = "engine/crates/minase-core" }
minase = { path = "engine/crates/minase" }
minase-trainer = { path = "engine/crates/minase-trainer" }
serde_json = "=1.0.140"
sha2 = "=0.10.9"

[workspace]
exclude = ["engine"]
EOF
cargo build --offline --release