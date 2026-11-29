#!/usr/bin/env bash
# フェーズ5の作業機の測定。全変更を入れた版（NEW）と変更前（BASE）を、Botを止めて比べる。
#   measure-final.sh <出力ディレクトリ>
set -uo pipefail
ROOT=/home/stepney141/board-games/minase
OUT=$1; mkdir -p "$OUT"
B=$ROOT/data/nnue-trainer-gpu-speedup/bin
BASE=$B/minase-trainer-767e729f P1=$B/minase-trainer-70908127 NEW=$B/minase-trainer-940e97e5
CK=$ROOT/data/nnue-trainer-gpu-speedup/checkpoints
T=$ROOT/data/nnue-generation-iteration/gen-1/teacher
ALL=$(for i in $(seq 0 42); do printf '%s/book-%d.mnsd ' "$T" "$i"; done)
FOUR="$T/book-0.mnsd $T/book-1.mnsd $T/book-2.mnsd $T/book-3.mnsd"
KT=733.1159421542734
BOT=minase-lishogi-bot-bot-1
if pgrep -af '[m]inase (match run|spsa)|[c]argo (build|test|clippy)|[r]ustc |[m]inase-trainer nnue'; then echo 'other load running; aborting' >&2; exit 1; fi
while pgrep -f '^/opt/minase/minase --protocol usi' >/dev/null; do sleep 30; done
docker stop "$BOT" >/dev/null; echo "bot stopped at $(date -Is)"
body() {
  set -e
  common="--data $ALL --rules lishogi --teacher-cp-per-logit $KT --lambda 1.0 --batch 16384 --superbatches 1 --batches-per-superbatch 2000 --lr-schedule cosine:1:0.027 --validation-superbatches 1 --seed 1 --device cuda"
  tr() { local bin=$1 tag=$2 s=$3 t=$4 r=$5
    $bin nnue train $s $common --threads $t --output-dir $OUT/train-$s-$tag-t$t-r$r > $OUT/train-$s-$tag-t$t-r$r.log 2>&1; }
  for t in 16 8 4; do
    tr $BASE base layerstack $t 1; tr $NEW new layerstack $t 1
    tr $NEW new layerstack $t 2; tr $BASE base layerstack $t 2
  done
  tr $BASE base simple 16 1; tr $NEW new simple 16 1
  bs() { local bin=$1 tag=$2 c=$3 r=$4
    $bin nnue bench-step simple --batch 16384 --steps 20 --seed 1 --teacher-cp-per-logit $KT --lambda 1.0 --threads 16 --profile --checkpoint $CK/simple-$c/latest.npz --data $FOUR > $OUT/bench-simple-$c-$tag-r$r.json; }
  for r in 1 2 3; do for c in early epoch1; do
    if [ $((r % 2)) = 1 ]; then bs $P1 base $c $r; bs $NEW new $c $r; else bs $NEW new $c $r; bs $P1 base $c $r; fi
  done; done
  for t in 4 8 16; do for tag in base new; do
    bin=$BASE; [ $tag = new ] && bin=$NEW
    $bin nnue bench-step layerstack --batch 16384 --steps 50 --seed 1 --teacher-cp-per-logit $KT --lambda 1.0 --threads $t --profile --data $FOUR > $OUT/bench-layerstack-$tag-t$t.json
  done; done
}
status=0
(body) || status=$?
docker start "$BOT" >/dev/null
echo "bot started at $(date -Is); finished with status $status"
exit "$status"
