#!/usr/bin/env bash
# フェーズ2の一致の確認。変更前（BASE）と変更後（NEW）で同じ引数の学習を走らせ、compare.pyで比べる。
#   run.sh <NEWのバイナリ> <出力ディレクトリ>
set -euo pipefail
ROOT=/home/stepney141/board-games/minase
BASE=$ROOT/data/nnue-trainer-gpu-speedup/bin/minase-trainer-767e729f
NEW=$1 OUT=$2
CMP="python3 $ROOT/data/nnue-trainer-gpu-speedup/compare.py"
T=$ROOT/data/nnue-generation-iteration/gen-1/teacher
SCR=$OUT/scratch; mkdir -p "$SCR"
common="--data $T/book-0.mnsd --rules lishogi --teacher-cp-per-logit 733.1159421542734 --lambda 1.0 --batch 16384 --validation-superbatches 1 --seed 1 --device cuda"
spill="--buckets 2 --bucket-positions 1300000 --scratch-dir $SCR"
train() { # bin structure name threads B sb lr extra...
  local bin=$1 s=$2 name=$3 t=$4 b=$5 sb=$6 lr=$7; shift 7
  $bin nnue train $s $common --threads $t --batches-per-superbatch $b --superbatches $sb --lr-schedule $lr "$@" --output-dir $OUT/$name > $OUT/$name.log 2>&1
}
status=0
check() { $CMP "$OUT/$1" "$OUT/$2" || status=1; }
for s in layerstack simple; do
  train $BASE $s $s-base-mem 16 50 4 cosine:4:0.027
  train $NEW  $s $s-new-mem-t16 16 50 4 cosine:4:0.027
  train $NEW  $s $s-new-mem-t3 3 50 4 cosine:4:0.027
  check $s-base-mem $s-new-mem-t16; check $s-base-mem $s-new-mem-t3
  train $BASE $s $s-base-spill 16 50 4 cosine:4:0.027 $spill
  train $NEW  $s $s-new-spill 16 50 4 cosine:4:0.027 $spill
  check $s-base-spill $s-new-spill
  # 再開：2 superbatchで止め、4まで続ける。
  train $NEW $s $s-new-mem-resume 16 50 2 cosine:4:0.027
  train $NEW $s $s-new-mem-resume 16 50 4 cosine:4:0.027 --resume $OUT/$s-new-mem-resume
  check $s-base-mem $s-new-mem-resume
  train $NEW $s $s-new-spill-resume 16 50 2 cosine:4:0.027 $spill
  train $NEW $s $s-new-spill-resume 16 50 4 cosine:4:0.027 $spill --resume $OUT/$s-new-spill-resume
  check $s-base-spill $s-new-spill-resume
done
# 区間の更新回数がWより少ない場合（10 < 16）。
train $BASE layerstack ls-base-b10 16 10 14 cosine:14:0.027
train $NEW layerstack ls-new-b10 16 10 14 cosine:14:0.027
check ls-base-b10 ls-new-b10
train $BASE layerstack ls-base-spill-b10 16 10 14 cosine:14:0.027 $spill
train $NEW layerstack ls-new-spill-b10 16 10 14 cosine:14:0.027 $spill
check ls-base-spill-b10 ls-new-spill-b10
echo "overall status $status"
exit $status
