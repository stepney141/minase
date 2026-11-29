#!/usr/bin/env bash
# フェーズ3の一致の確認。変更前（BASE）と変更後（NEW）のSimpleの学習を比べ、
# 印を持たない変更前のチェックポイントと、印を持つ変更後のチェックポイントからの再開も比べる。
#   run.sh <NEWのバイナリ> <出力ディレクトリ>
set -euo pipefail
ROOT=/home/stepney141/board-games/minase
BASE=$ROOT/data/nnue-trainer-gpu-speedup/bin/minase-trainer-767e729f
NEW=$1 OUT=$2
CMP="python3 $ROOT/data/nnue-trainer-gpu-speedup/compare.py"
T=$ROOT/data/nnue-generation-iteration/gen-1/teacher
SCR=$OUT/scratch; mkdir -p "$SCR"
common="--data $T/book-0.mnsd --rules lishogi --teacher-cp-per-logit 733.1159421542734 --lambda 1.0 --batch 16384 --validation-superbatches 1 --seed 1 --device cuda --threads 16 --batches-per-superbatch 50 --lr-schedule cosine:4:0.027"
spill="--buckets 2 --bucket-positions 1300000 --scratch-dir $SCR"
train() { local bin=$1 name=$2 sb=$3; shift 3
  $bin nnue train simple $common --superbatches $sb "$@" --output-dir $OUT/$name > $OUT/$name.log 2>&1; }
status=0
check() { $CMP "$OUT/$1" "$OUT/$2" || status=1; }
train $BASE base 4; train $NEW new 4; check base new
# 印を持たない変更前のチェックポイントから、変更後の版で再開する。
train $BASE old-resume 2; train $NEW old-resume 4 --resume $OUT/old-resume; check base old-resume
# 印を持つチェックポイントから再開する。
train $NEW new-resume 2; train $NEW new-resume 4 --resume $OUT/new-resume; check base new-resume; check new new-resume
# 重み減衰が0より大きい設定では省略しない。
train $BASE base-wd 4 --weight-decay-ft 0.01; train $NEW new-wd 4 --weight-decay-ft 0.01; check base-wd new-wd
# 一時ファイルの経路。
train $BASE base-spill 4 $spill; train $NEW new-spill 4 $spill; check base-spill new-spill
echo "overall status $status"
exit $status
