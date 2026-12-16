set -euo pipefail
sha=6ba7768bb61be2efd4833bc8707cde1baa047abe
test "$(git rev-parse v3.5.0^{commit})" = "$sha"
git diff --quiet f4f03a344d6811dc07ab7960f8bb1f944767b31b "$sha" -- crates/minase-core crates/minase/src/{search/alphabeta,eval,search/params.rs,harness,bin/minase/match_runner}
mkdir "$d"/source
git archive "$sha" .cargo Cargo.toml Cargo.lock crates | tar -x -C "$d"/source
(cd "$d"/source && CARGO_BUILD_JOBS=1 taskset -c 19 nice -n 19 cargo build --locked --offline --release -p minase --bin minase)
sha256sum "$d"/source/target/release/minase
printf 'usi\nquit\n' | taskset -c 19 "$d"/source/target/release/minase --protocol usi |grep -Fx 'id name minase 3.5.0'
