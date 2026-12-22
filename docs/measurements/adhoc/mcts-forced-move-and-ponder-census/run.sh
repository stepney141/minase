#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd -- "$DIR/../../../.." && pwd)"
source "$ROOT/tools/train/zero/env.sh"

WORK="${WORK_DIR:-/tmp/mcts-forced-move-and-ponder-census-work}"
RAW_JSON="$WORK/raw.json"

rm -rf "$WORK"
mkdir -p "$WORK/repo" "$WORK/tool" "$WORK/matches" "$WORK/trt-cache"

git -C "$ROOT" archive HEAD | tar -x -C "$WORK/repo"
patch -d "$WORK/repo" -p1 < "$DIR/probe.patch"
cp "$DIR/Cargo.toml" "$WORK/tool/"
if [[ -f "$DIR/Cargo.lock" ]]; then
  cp "$DIR/Cargo.lock" "$WORK/tool/Cargo.lock"
else
  cp "$ROOT/Cargo.lock" "$WORK/tool/Cargo.lock"
fi
cp -r "$DIR/src" "$WORK/tool/"

tar --zstd -xf "$ROOT/data/matches/alphazero-rl-2-c100-extra-r3-ab500.tar.zst" -C "$WORK/matches"

cargo build --manifest-path "$WORK/tool/Cargo.toml" --target-dir "$WORK/target" --release --offline
if [[ ! -f "$DIR/Cargo.lock" ]]; then
  cp "$WORK/tool/Cargo.lock" "$DIR/Cargo.lock"
fi

"$WORK/target/release/mcts-forced-move-and-ponder-census" \
  --repo-root "$ROOT" \
  --extracted-ab500 "$WORK/matches/alphazero-rl-2-c100-extra-r3-ab500" \
  --rl2-extra-net /mnt/synology_nas/minase/alphazero/experiments/rl2-c100-extra/run-3/train/model.onnx \
  --rl2-c100-selfplay /mnt/synology_nas/minase/alphazero/cycles-rl2-az/cycle-0100/selfplay \
  --lishogi-val-mnsd /mnt/synology_nas/minase/alphazero/validation/zero-validation-games.mnsd \
  --cache-root "$WORK/trt-cache" \
  --out "$RAW_JSON"
