#!/usr/bin/env bash
set -euo pipefail

root=$(git rev-parse --show-toplevel)
handoff=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
archive=$(mktemp -d "$handoff/.witness-XXXXXX")
trap 'rm -rf -- "$archive"' EXIT

git -C "$root" archive HEAD | tar -xf - -C "$archive"
target=crates/minase-core/tests
mkdir -p "$archive/$target/phase0" "$handoff/logs"
cp -- "$handoff/scratch/phase0_witnesses.rs" "$archive/$target/"
cp -- "$handoff/scratch/"{positions.tsv,expectations.tsv,promotion.rs,sample_count.rs} "$archive/$target/phase0/"
(
    cd -- "$archive"
    CARGO_BUILD_JOBS=2 CARGO_TARGET_DIR="$handoff/.witness-target" CARGO_TERM_COLOR=never \
        nice -n 10 cargo test -p minase-core --features test-util --test phase0_witnesses \
        phase0_ -- --nocapture --test-threads=2
) 2>&1 | tee "$handoff/logs/witnesses.log"
if [[ ${1:-} == --qa ]]; then
    (
        cd -- "$archive"
        export CARGO_BUILD_JOBS=2 CARGO_TARGET_DIR="$handoff/.witness-target" CARGO_TERM_COLOR=never
        nice -n 10 cargo fmt --all --check
        nice -n 10 cargo clippy -p minase-core --features test-util --all-targets -- -D warnings
    ) 2>&1 | tee "$handoff/logs/witnesses-qa.log"
fi
