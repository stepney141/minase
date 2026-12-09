#!/usr/bin/env bash
# 3処理を外した教師の設計書の学習を、第3世代の記録を上書きしない専用の実行ディレクトリで、
# 連続生成スクリプト generation_chain.py の「学習機だけを借りる経路」で起動する。
#
# 使い方: train.sh <実行名> <生成の参照> <教師のディレクトリ> <生成ログのディレクトリ> <B> <学習のシード> \
#           <学習のスレッド数> <学習待ちの上限（時間）> <時間単価の上限> <CPUスレッド数の下限> [--offer <学習機の出品ID>]
#
# 実行ディレクトリは data/nnue-teacher-without-adjudication/train-<実行名> である。
# 初回の起動では、次の前提を置いてから連続生成スクリプトを起動する。
#   - gen-1/ と gen-2/ の generation.json を世代反復の実行ディレクトリから写す。
#     第2世代の記録が、本のヘッダの照合に使う第2世代のネットのSHA-256と、学習に渡すK_tを持つ。
#     gen-0/ は写さず、連続生成スクリプトが --commit と --gen0-network から作る。
#   - 教師のディレクトリの book-*.mnsd を gen-3/teacher/ へ、生成ログのディレクトリの book-*.log を
#     gen-3/logs/ へハードリンクで置く。連続生成スクリプトは生成ログの recorded_positions を読むので、
#     後処理した本には、数え直した記録局面数を書いた生成ログを添える。
#   - 判定のエンジンの実行ファイルを bin/minase へ写す。学習の後の bench に使う。
# 本のヘッダの生成コミットは、<生成の参照> が指すコミットと一致しなければならない。
# 候補の教師では refs/nnue-teacher-without-adjudication/generation、
# 第3世代の教師では refs/nnue-generation-iteration/iteration を指定する。
# 学習器は refs/nnue-decay-to-end/trainer が指す学習器のコミットであり、標準レシピv4の引数は第3世代と同じである。
# B は第3世代の付随ディレクトリの recipe_values.py を <生成ログのディレクトリ> に当てて求める。
# --offerを外して同じ引数で起動し直すと、借りた学習機での続きから再開する。
set -euo pipefail
if [[ $# -lt 10 ]]; then
  sed -n '5,6p' "$0" >&2
  exit 2
fi
name=$1
ref=$2
teacher=$3
logs=$4
interval=$5
train_seed=$6
threads=$7
wait_hours=$8
max_price=$9
min_cores=${10}
shift 10
R=/home/stepney141/board-games/minase
W=$R/data/worktrees/nnue-teacher-without-adjudication
I=$R/data/nnue-generation-iteration
D=$R/data/nnue-teacher-without-adjudication/train-$name
BOOKS=129
commit=$(git -C "$W" rev-parse --verify "$ref^{commit}")
trainer_ref=refs/nnue-decay-to-end/trainer
trainer_commit=$(git -C "$W" rev-parse --verify "$trainer_ref^{commit}")
judge=$(git -C "$W" rev-parse --verify "refs/nnue-teacher-without-adjudication/judge^{commit}")
judge_bin=$R/target/match-cache/$judge/minase
if [[ ! -e $D ]]; then
  count=$(find "$teacher" -maxdepth 1 -name 'book-*.mnsd' | wc -l)
  if [[ $count -ne $BOOKS ]]; then
    echo "教師のディレクトリの本が${BOOKS}本ではありません: $count" >&2
    exit 1
  fi
  if [[ ! -x $judge_bin ]]; then
    echo "判定のエンジンの実行ファイルがありません: $judge_bin" >&2
    exit 1
  fi
  mkdir -p "$D/gen-1" "$D/gen-2" "$D/gen-3/teacher" "$D/gen-3/logs" "$D/bin"
  cp "$I/gen-1/generation.json" "$D/gen-1/generation.json"
  cp "$I/gen-2/generation.json" "$D/gen-2/generation.json"
  ln "$teacher"/book-*.mnsd "$D/gen-3/teacher/"
  for book in "$teacher"/book-*.mnsd; do
    ln "$logs/$(basename "$book" .mnsd).log" "$D/gen-3/logs/"
  done
  cp "$judge_bin" "$D/bin/minase"
fi
exec systemd-run --user --unit="nnue-teacher-without-adjudication-train-$name" --collect -p Nice=19 \
  --setenv=PATH="$PATH" -p WorkingDirectory="$W" \
  -p StandardOutput=append:"$D.log" -p StandardError=append:"$D.log" \
  python3 scripts/vast/nnue/generation_chain.py run --run-dir "$D" --repo "$W" \
  --gen0-network /mnt/synology_nas/minase/nnue/nets/b2a0a450106bb3311f8ffe94f3bee17501347dabe93ecbc499827c66e07f0445.bin \
  --network-store /mnt/synology_nas/minase/nnue/nets \
  --minase-bin "$D/bin/minase" --trainer-bin "$R/data/nnue-decay-to-end/minase-trainer-afdc36fb" \
  --ref "$ref" --commit "$commit" \
  --trainer-ref "$trainer_ref" --trainer-commit "$trainer_commit" \
  --first-generation 3 --last-generation 3 --books-per-generation "$BOOKS" \
  --games 7500 --nodes 20000 --random-moves 0 --max-ply 4000 --hash-mb 16 --chunk-games 250 \
  --seed-base 9000000000 --seed-generation-step 100000000 --seed-book-step 100000 \
  --structure layerstack --replay-buffer-generations 1 --calibration-books 4 --lambda 1.0 \
  --batch 16384 --batches-per-superbatch "$interval" --superbatches 8 \
  --lr-schedule cosine:8:0.027 --validation-superbatches 1 \
  --train-seed "$train_seed" --device cuda --train-threads "$threads" --train-place generator \
  --removal-sample 10000 --removal-seed 1 --bench-depth 5 \
  --image rust:1.98.0-bookworm --disk 60 --max-price "$max_price" --min-cpu-cores "$min_cores" --cpu-pattern . \
  --min-duration-days 1 --min-reliability 0.97 --min-inet-up 100 --min-disk 60 \
  --book-minutes 30 --deadline-margin 1.3 --training-wait-hours "$wait_hours" --idle-limit-hours 0.5 \
  --poll-seconds 60 --book-stall-minutes 120 --ssh-failure-minutes 15 "$@"
