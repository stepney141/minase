#!/usr/bin/bash
set -euo pipefail
dest=$(realpath "$1")
study=$(dirname "$(realpath "$0")")
source_rev=81298b71a78222f39edb043032d35940c461cee7
base=docs/measurements/adhoc
wins=$base/direct-screlu-short-wins
referee=$base/direct-screlu-opening-files/referee.rs
mobility=$base/direct-screlu-piece-mobility/replay.rs

# Read the referee and its rule implementation from the same committed tree.
mkdir "$dest/source"
git archive "$source_rev" Cargo.toml crates/minase-core "$referee" "$mobility" \
    "$wins/defend.rs" "$wins/tail.rs" "$wins/cutoff.patch" | tar -xf - -C "$dest/source"
cp "$study/replies.rs" "$study/Cargo.lock" "$dest/"
cp "$dest/source/$referee" "$dest/referee.rs"
cp "$dest/source/$mobility" "$dest/mobility.rs"
sed -n '/^fn survives(/,/^}/p' "$dest/source/$wins/defend.rs" > "$dest/survives.rs"
patch --batch --fuzz=0 -s -o "$dest/cutoff.rs" "$dest/source/$wins/tail.rs" < "$dest/source/$wins/cutoff.patch"
echo "c1b8e8cea09d64838988b4de5a625b9e98feffad4c9b5a13780f36e83b18db3c  $dest/cutoff.rs" | sha256sum --quiet -c

cat > "$dest/Cargo.toml" <<'EOF'
[package]
name = "replies"
version = "0.1.0"
edition = "2024"

[[bin]]
name = "replies"
path = "replies.rs"

[[bin]]
name = "referee"
path = "referee.rs"

[[bin]]
name = "cutoff"
path = "cutoff.rs"

[[bin]]
name = "mobility"
path = "mobility.rs"

[dependencies]
minase-core = { path = "source/crates/minase-core" }
serde_json = "=1.0.140"

[workspace]
exclude = ["source/crates/minase-core"]
EOF
cargo build --locked --release --manifest-path "$dest/Cargo.toml" -j 1
