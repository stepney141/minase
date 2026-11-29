#!/usr/bin/env bash
# 教師1本、一時ファイルの経路、16スレッドで、変更前と変更後の学習のanonの最大を測る。
set -euo pipefail
ROOT=/home/stepney141/board-games/minase
B=$ROOT/data/nnue-trainer-gpu-speedup/bin
T=$ROOT/data/nnue-generation-iteration/gen-1/teacher
for s in layerstack simple; do for tag in base new; do
  bin=$B/minase-trainer-767e729f; [ $tag = new ] && bin=$B/minase-trainer-9b1bc83a
  out=$PWD/$s-$tag; rm -rf $out; mkdir -p $out/scratch
  echo "== $s $tag"
  $ROOT/data/nnue-trainer-gpu-speedup/speed/peak.sh nnue-mem-$s-$tag $bin nnue train $s --data $T/book-0.mnsd --rules lishogi \
    --teacher-cp-per-logit 733.1159421542734 --lambda 1.0 --batch 16384 --validation-superbatches 1 --seed 1 --device cuda \
    --threads 16 --batches-per-superbatch 100 --superbatches 1 --lr-schedule cosine:1:0.027 \
    --buckets 2 --bucket-positions 1300000 --scratch-dir $out/scratch --output-dir $out/train
  jq -r .status $out/train/summary.json
done; done
