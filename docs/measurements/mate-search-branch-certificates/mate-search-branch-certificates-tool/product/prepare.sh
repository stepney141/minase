#!/usr/bin/env bash
# Before building the tool, run from its minase worktree root:
# bash docs/measurements/mate-search-branch-certificates/mate-search-branch-certificates-tool/product/prepare.sh \
#   "$PWD" d84f0d7f5c0c25879e7d0ff572b9ef20f06fb852 \
#   "$PWD/data/mate-search-branch-certificates/product/measure"
# From DEST, build the engine and measurement executables:
# compute taskset -c 8-11,14-19 cargo build --release --locked -p minase \
#   --bin minase --bin mate-bounded-query --bin mate-root-tighten --bin mate-upper-certificate
set -euo pipefail

if [[ $# -ne 3 ]]; then
    printf 'Usage: %s REPO COMMIT DEST\n' "$0" >&2
    exit 2
fi

repo=$1
commit=$(git -C "$repo" rev-parse --verify --end-of-options "$2^{commit}")
dest=$3
patch_file=$(dirname -- "${BASH_SOURCE[0]}")/measurement.patch

mkdir -- "$dest"
git -C "$repo" archive --format=tar "$commit" | tar -xf - -C "$dest"
patch --batch --forward --fuzz=0 --no-backup-if-mismatch --directory="$dest" -p1 < "$patch_file"
