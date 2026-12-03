#!/usr/bin/env bash
# 記録する局面の間引きの設計書のフェーズ4として、作業機にそろえた候補の教師から、
# 学習機で標準レシピv4の候補のネットを学ぶ連続生成スクリプトを起動する。
# 使い方: train-candidate.sh <本数j+1> <B> <学習機の時間単価の上限> <CPUスレッド数の下限> [--offer <学習機の出品ID>]
# 世代反復の第3世代の付随ディレクトリの train-generation.sh を、本書の引数に合わせて写したものである。
# 実行ディレクトリは data/sparse-teacher-recording/chain であり、候補の教師と生成ログを
# gen-1/teacher/ と gen-1/logs/ へハードリンクで置き、世代反復の calibration.json を置いてから起動する。
# 教師のヘッダの照合には生成用のコミットを、学習機での学習器のビルドには学習器のコミットを使う。
# --offerを外して同じ引数で起動し直すと、借りた学習機での続きから再開する。
set -euo pipefail
books=$1
interval=$2
max_price=$3
min_cores=$4
shift 4
R=/home/stepney141/board-games/minase
D=$R/data/sparse-teacher-recording/chain
W=$R/data/worktrees/sparse-teacher-recording
G=$R/data/worktrees/sparse-teacher-recording-generation
generation_ref=refs/sparse-teacher-recording/generation
trainer_ref=refs/nnue-decay-to-end/trainer
commit=$(git -C "$W" rev-parse --verify "$generation_ref^{commit}")
trainer_commit=$(git -C "$W" rev-parse --verify "$trainer_ref^{commit}")
exec systemd-run --user --unit=sparse-teacher-recording-train --collect -p Nice=19 \
  --setenv=PATH="$PATH" -p WorkingDirectory="$W" \
  -p StandardOutput=append:"$D/train.log" -p StandardError=append:"$D/train.log" \
  python3 scripts/vast/nnue/generation_chain.py run --run-dir "$D" --repo "$W" \
  --gen0-network /mnt/synology_nas/minase/nnue/nets/736227caec4d391a73595b47be877dccb06a570baae18e0ca0030b2c0dba0129.bin \
  --network-store /mnt/synology_nas/minase/nnue/nets \
  --minase-bin "$G/target/release/minase" --trainer-bin "$R/data/nnue-decay-to-end/minase-trainer-afdc36fb" \
  --ref "$generation_ref" --commit "$commit" \
  --trainer-ref "$trainer_ref" --trainer-commit "$trainer_commit" \
  --first-generation 1 --last-generation 1 --books-per-generation "$books" \
  --games 7500 --nodes 20000 --random-moves 0 --max-ply 4000 --hash-mb 16 --chunk-games 250 \
  --record-one-in 4 --cheap-nodes 4000 \
  --seed-base 12000000000 --seed-generation-step 100000000 --seed-book-step 100000 \
  --structure layerstack --replay-buffer-generations 1 --calibration-books 4 --lambda 1.0 \
  --batch 16384 --batches-per-superbatch "$interval" --superbatches 8 \
  --lr-schedule cosine:8:0.027 --validation-superbatches 1 \
  --train-seed 1 --device cuda --train-threads 16 --train-place generator \
  --removal-sample 10000 --removal-seed 1 --bench-depth 5 \
  --image rust:1.98.0-bookworm --disk 80 --max-price "$max_price" --min-cpu-cores "$min_cores" --cpu-pattern . \
  --min-duration-days 1 --min-reliability 0.97 --min-inet-up 100 --min-disk 80 \
  --book-minutes 30 --deadline-margin 1.3 --training-wait-hours 8 --idle-limit-hours 0.5 \
  --poll-seconds 60 --book-stall-minutes 120 --ssh-failure-minutes 15 "$@"
