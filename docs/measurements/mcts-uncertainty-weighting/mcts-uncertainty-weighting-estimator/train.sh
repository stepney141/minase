#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd -- "$(git -C "$DIR" rev-parse --path-format=absolute --git-common-dir)/.." && pwd)"

COMMIT_BASE="${COMMIT_BASE:-2d59496e6975820a6cc0b29fa2a93838bda89c99}"
INIT_CKPT="${INIT_CKPT:-/mnt/synology_nas/minase/alphazero/experiments/rl2-c100-extra/run-3/train/checkpoint.pt}"
CYCLES_DIR="${CYCLES_DIR:-/mnt/synology_nas/minase/alphazero/runs/rl2/cycles}"
WORK="${WORK_DIR:-/tmp/mcts-uw-p1-work}"
OUT_DIR="${OUT_DIR:-$WORK/train-out}"

rm -rf "$WORK/repo" "$WORK/pylib"
mkdir -p "$WORK/repo" "$WORK/pylib/minase_mnsd_reader" "$OUT_DIR"

git -C "$ROOT" archive "$COMMIT_BASE" | tar -x -C "$WORK/repo"
patch -d "$WORK/repo" -p1 < "$DIR/trainer.patch"

cargo build \
  --manifest-path "$WORK/repo/tools/train/zero/mnsd_reader/Cargo.toml" \
  --target-dir "$WORK/mnsd-target" \
  --release \
  --offline
cp "$WORK/repo/tools/train/zero/mnsd_reader/python/minase_mnsd_reader/__init__.py" \
  "$WORK/pylib/minase_mnsd_reader/__init__.py"
cp "$WORK/mnsd-target/release/libminase_mnsd_reader.so" \
  "$WORK/pylib/minase_mnsd_reader/_native.so"

"$ROOT/tools/train/zero/.venv/bin/python" -c '
import json, sys
from pathlib import Path
cycles_dir = Path(sys.argv[1])
out_json = Path(sys.argv[2])
files = []
for c in range(79, 101):
    cdir = cycles_dir / f"cycle-{c:04d}" / "selfplay"
    files.extend(sorted(str(p) for p in cdir.glob("*.mnsd")))
if not files:
    raise SystemExit(f"no mnsd files found under {cycles_dir}")
out_json.write_text(json.dumps(files, indent=2) + "\n", encoding="utf-8")
' "$CYCLES_DIR" "$WORK/data-c79-100.json"

rm -rf "$OUT_DIR"
PYTHONPATH="$WORK/pylib:$WORK/repo/tools/train/zero" \
  "$ROOT/tools/train/zero/.venv/bin/python" -m minase_zero train-uncertainty \
  --init "$INIT_CKPT" \
  --data-list "$WORK/data-c79-100.json" \
  --samples 3870316 \
  --out-dir "$OUT_DIR" \
  --seed 2026122301 \
  --batch-size 256 \
  --micro-batch-size 256 \
  --lr 0.01 \
  --momentum 0.9 \
  --weight-decay 0.0001 \
  --clip-grad-norm 10.0 \
  --precision bf16 \
  --checkpoint-steps 500 \
  --device cuda \
  --replay-threads 8 \
  --trainer-commit "$COMMIT_BASE"
