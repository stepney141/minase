set -euo pipefail
src=$(realpath "$1")
work=$(realpath "$2")
repo=$work/selection
git archive c077d5545f526b19c611c4626fbc436fb09f3dde crates Cargo.toml Cargo.lock | (
    mkdir "$repo"
    tar -xC "$repo"
)
cd "$repo"
driver=crates/minase-trainer/src/nnue/fit_linear/mod.rs
sed -i '/^\/\/\/ 基点と自己対局を検査し/,$d' "$driver"
! grep -q 'pub fn run' "$driver"
cat "$src/export.rs" >>"$driver"
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_OPT_LEVEL=2
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
cargo build --offline --locked --release -p minase-trainer --jobs 1