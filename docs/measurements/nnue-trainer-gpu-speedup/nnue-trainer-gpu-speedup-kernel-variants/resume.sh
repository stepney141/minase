#!/usr/bin/env bash
# 同じ版の中で、止めて再開した学習が止めずに通した学習と一致するかを確かめる。
#   resume.sh <バイナリ> <layerstack|simple> <出力ディレクトリ>
set -euo pipefail
ROOT=/home/stepney141/board-games/minase
BIN=$1 S=$2 OUT=$3; mkdir -p "$OUT"
T=$ROOT/data/nnue-generation-iteration/gen-1/teacher
common="--data $T/book-0.mnsd --rules lishogi --teacher-cp-per-logit 733.1159421542734 --lambda 1.0 --batch 16384 --validation-superbatches 1 --seed 1 --device cuda --threads 16 --batches-per-superbatch 50 --lr-schedule cosine:4:0.027"
$BIN nnue train $S $common --superbatches 4 --output-dir $OUT/straight > $OUT/straight.log 2>&1
$BIN nnue train $S $common --superbatches 2 --output-dir $OUT/resume > $OUT/resume.log 2>&1
$BIN nnue train $S $common --superbatches 4 --resume $OUT/resume --output-dir $OUT/resume >> $OUT/resume.log 2>&1
python3 $ROOT/data/nnue-trainer-gpu-speedup/compare.py $OUT/straight $OUT/resume
