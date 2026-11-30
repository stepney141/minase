#!/usr/bin/env bash
# 借りた機械で、変更前（767e729f）と変更後（940e97e5）のminase-trainerをビルドし、LayerStackの学習の速さを測る。
# /workspace/job に src.bundle と teacher/book-*.mnsd を置いてから実行する。終わると終了状態を書いた done を作る。
set -uo pipefail
J=/workspace/job
cd "$J"
exec > "$J/remote.log" 2>&1
main() {
set -e
date -Is
apt-get update -qq && apt-get install -y -qq rsync
nproc; nvidia-smi --query-gpu=name,driver_version,memory.total --format=csv; lscpu | grep 'Model name'; free -g
python3 - <<'PY'
import hashlib, shutil, urllib.request, zipfile, pathlib
url = ('https://files.pythonhosted.org/packages/c3/68/483a78f5e8f31b08fb1bb671559968c0ca3a065ac7acabfc7cee55214fd6/'
       'nvidia_cuda_nvrtc-13.0.88-py3-none-manylinux2010_x86_64.manylinux_2_12_x86_64.whl')
d = pathlib.Path('/workspace/job/nvrtc'); d.mkdir(exist_ok=True)
w = d / 'nvrtc.whl'
with urllib.request.urlopen(url, timeout=120) as r, w.open('wb') as s:
    shutil.copyfileobj(r, s)
assert hashlib.sha256(w.read_bytes()).hexdigest() == 'ad9b6d2ead2435f11cbb6868809d2adeeee302e9bb94bcf0539c7a40d80e8575'
zipfile.ZipFile(w).extractall(d)
(d / 'nvidia/cu13/lib/libnvrtc.so').symlink_to('libnvrtc.so.13')
PY
export LD_LIBRARY_PATH=$J/nvrtc/nvidia/cu13/lib
git clone -q src.bundle repo
for c in 767e729f 940e97e5; do
  git -C repo worktree add -q --detach "$J/src-$c" "$c"
  (cd "$J/src-$c" && cargo build --release --locked -p minase-trainer)
  cp "$J/src-$c/target/release/minase-trainer" "$J/minase-trainer-$c"
done
BASE=$J/minase-trainer-767e729f NEW=$J/minase-trainer-940e97e5
ALL=$(for i in $(seq 0 42); do printf '%s/teacher/book-%d.mnsd ' "$J" "$i"; done)
FOUR="$J/teacher/book-0.mnsd $J/teacher/book-1.mnsd $J/teacher/book-2.mnsd $J/teacher/book-3.mnsd"
KT=733.1159421542734
OUT=$J/out; mkdir -p "$OUT"
MAX=$(( $(nproc) - 2 ))
for t in 8 16 $MAX; do for tag in base new; do
  bin=$BASE; [ $tag = new ] && bin=$NEW
  $bin nnue bench-step layerstack --batch 16384 --steps 50 --seed 1 --teacher-cp-per-logit $KT --lambda 1.0 --threads $t --profile --data $FOUR > $OUT/bench-layerstack-$tag-t$t.json
done; done
common="--data $ALL --rules lishogi --teacher-cp-per-logit $KT --lambda 1.0 --batch 16384 --superbatches 1 --batches-per-superbatch 2000 --lr-schedule cosine:1:0.027 --validation-superbatches 1 --seed 1 --device cuda"
tr() { local bin=$1 tag=$2 t=$3 r=$4
  $bin nnue train layerstack $common --threads $t --output-dir $OUT/train-layerstack-$tag-t$t-r$r > $OUT/train-layerstack-$tag-t$t-r$r.log 2>&1; }
for t in 16 $MAX 8; do
  tr $BASE base $t 1; tr $NEW new $t 1
  tr $NEW new $t 2; tr $BASE base $t 2
done
rm -rf $OUT/*/latest.npz $OUT/*/best.npz
date -Is
}
status=0
(main) || status=$?
echo "$status" > "$J/done"
