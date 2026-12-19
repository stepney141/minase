#!/usr/bin/bash
set -euo pipefail
candidate=e057548780ba86738fd1c25bcd67ab24b49b7430
baseline=f4f03a344d6811dc07ab7960f8bb1f944767b31b
f=crates/minase/src/search/mod.rs
for side in candidate baseline; do
  path=$PWD/data/worktrees/direct-screlu-corrected-vs-v340-threads12-$side
  test ! -e "$path"
  git worktree add --detach "$path" "${!side}"
  (
    cd "$path"
    test "$(git rev-parse HEAD)" = "${!side}"
    test -z "$(git status --porcelain)"
    sed -i '/^pub const DEFAULT_THREADS: /s/NonZeroUsize::new(1)/NonZeroUsize::new(12)/' "$f"
    test "$(git diff --numstat)" = "$(printf '1\t1\t%s' "$f")"
    git show "HEAD:$f" | sed '/^pub const DEFAULT_THREADS: /s/NonZeroUsize::new(1)/NonZeroUsize::new(12)/' |cmp - "$f"
    git diff --check
    CARGO_BUILD_JOBS=3 taskset -c 8-13 cargo build --locked --offline --release -p minase --bin minase
    sha256sum target/release/minase
    printf 'usi\nquit\n' | target/release/minase --protocol usi |grep '^option name Threads type spin default 12 '
  )
done
