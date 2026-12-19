#!/usr/bin/env bash
set -euo pipefail

if [[ $# != 1 ]]; then
    echo 'Usage: MINASE_SRC=/path/to/minase bash build.sh OUTPUT_BINARY' >&2
    exit 2
fi

source_dir=$(realpath -e -- "${MINASE_SRC:?Set MINASE_SRC to the minase source checkout}")
project_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
output=$(realpath -m -- "$1")
build_dir=$(mktemp -d -- "$(dirname -- "$output")/.phase4-cooks.XXXXXX")
trap 'rm -rf -- "$build_dir"' EXIT

manifest=$(<"$project_dir/Cargo.toml")
path=${source_dir//\\/\\\\}
path=${path//\"/\\\"}
printf '%s\n' "${manifest//"../../../../crates/"/"$path/crates/"}" > "$build_dir/Cargo.toml"
ln -s -- "$project_dir/src" "$build_dir/src"
cp -- "$source_dir/Cargo.lock" "$build_dir/"
cd -- "$source_dir"
cargo build --release -j 3 --manifest-path "$build_dir/Cargo.toml" --target-dir "$build_dir/target"
cp -- "$build_dir/target/release/mate-cook-turns-bench" "$output"
