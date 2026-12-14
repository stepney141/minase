#!/usr/bin/bash
set -euo pipefail
src=$(dirname "$(realpath "$0")")
work=$PWD/data/worktrees/direct-screlu-evaluation
d=$(realpath "$1")
mkdir "$d"/{jcsa,cut}
cp "$src"/{tail,winners,defend}.rs "$d"/
cp "$src"/tail.rs "$d"/cut/
(cd "$d"/cut && git apply "$src"/cutoff.patch && mv tail.rs ../cutoff.rs)
for name in tail winners defend; do
    sed -e 's/Rules::LISHOGI/Rules::JCSA/g' \
        -e 's/"L1", "L2", "P0", "P3", "R1", "E1", "E3"/"L0", "P0", "R1", "E0"/' \
        "$src"/"$name.rs" >"$d"/"j$name.rs"
done
cat > "$d"/Cargo.toml <<EOF
[package]
name = "tail"
version = "0.1.0"
edition = "2024"
[dependencies]
minase-core = { path = "$work/crates/minase-core" }
serde_json = "=1.0.140"
[workspace]
EOF
for name in tail winners defend cutoff jtail jwinners jdefend; do
    printf '[[bin]]\nname = "%s"\npath = "%s.rs"\n' "$name" "$name" >>"$d"/Cargo.toml
done
CARGO_BUILD_JOBS=1 cargo build --offline --release --manifest-path "$d"/Cargo.toml
