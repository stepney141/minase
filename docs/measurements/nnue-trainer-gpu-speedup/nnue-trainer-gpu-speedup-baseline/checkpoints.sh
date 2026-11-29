#!/usr/bin/env bash
set -euo pipefail
BIN=/home/stepney141/board-games/minase/data/worktrees/nnue-trainer-gpu-speedup-base/target/release/minase-trainer
T=/home/stepney141/board-games/minase/data/nnue-generation-iteration/gen-1/teacher
DATA=$(for i in $(seq 0 42); do printf '%s/book-%d.mnsd ' "$T" "$i"; done)
common="--rules lishogi --teacher-cp-per-logit 733.1159421542734 --lambda 1.0 --batch 16384 --validation-superbatches 1 --seed 1 --device cuda --threads 16"
$BIN nnue train simple --data $DATA $common --batches-per-superbatch 100 --superbatches 1 --lr-schedule cosine:231:0.027 --output-dir simple-early > simple-early.log 2>&1
$BIN nnue train simple --data $DATA $common --batches-per-superbatch 2890 --superbatches 2 --lr-schedule cosine:8:0.027 --output-dir simple-epoch1 > simple-epoch1.log 2>&1
