#!/usr/bin/env bash
# 順序を保つ変種の一致の確認。変種（CAND）の学習を、フェーズ3の確認で変更前の版が出した結果と比べる。
#   equal.sh <CANDのバイナリ> <layerstack|simple> <出力ディレクトリ>
set -euo pipefail
ROOT=/home/stepney141/board-games/minase
CAND=$1 S=$2 OUT=$3; mkdir -p "$OUT"
CMP="python3 $ROOT/data/nnue-trainer-gpu-speedup/compare.py"
REF=$ROOT/data/nnue-trainer-gpu-speedup/phase2-equal/out
T=$ROOT/data/nnue-generation-iteration/gen-1/teacher
common="--data $T/book-0.mnsd --rules lishogi --teacher-cp-per-logit 733.1159421542734 --lambda 1.0 --batch 16384 --validation-superbatches 1 --seed 1 --device cuda --threads 16 --batches-per-superbatch 50 --lr-schedule cosine:4:0.027"
status=0
$CAND nnue train $S $common --superbatches 4 --output-dir $OUT/mem > $OUT/mem.log 2>&1
$CMP $REF/$S-base-mem $OUT/mem || status=1
$CAND nnue train $S $common --superbatches 2 --output-dir $OUT/resume > $OUT/resume.log 2>&1
$CAND nnue train $S $common --superbatches 4 --resume $OUT/resume --output-dir $OUT/resume >> $OUT/resume.log 2>&1
$CMP $REF/$S-base-mem $OUT/resume || status=1
echo "overall status $status"; exit $status
