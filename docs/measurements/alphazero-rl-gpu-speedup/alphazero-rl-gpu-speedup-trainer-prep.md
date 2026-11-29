# 学習器の入力の組み立てを除いた場合の学習時間の短縮の上限

## 目的

[自己対局と学習器のGPU実行の高速化の設計書](../../plans/archived/alphazero-rl-gpu-speedup.md)のフェーズ1として、3回目の強化学習と同じ条件で、入力の組み立て（盤から159枚の入力の面を作り、方策の教師などとともにGPUへ置く処理）を除くと学習がどれだけ短くなるかの上限を測り、フェーズ4で前処理を改めるかを決める。

## コマンドライン

測定日は2026年11月28日である。
[変更前の実行器の測定](alphazero-rl-gpu-speedup-before.md)と同じ機械を借りている間に、実行器がサイクル106を終えた後で、起動スクリプトが借りた機械で次を実行した。

```console
cd /workspace/az && source /workspace/src/tools/train/zero/env.sh && \
  export XDG_CACHE_HOME=/workspace/cache PYTHONPATH=/workspace/src/tools/train/zero && \
  uv run --frozen --project /workspace/src/tools/train/zero torchrun --standalone --nproc-per-node 4 \
  /workspace/src/docs/measurements/alphazero-rl-gpu-speedup/alphazero-rl-gpu-speedup-trainer-prep/trainer_prep_probe.py \
  --init gpu-speedup-before/cycle-0106/train/checkpoint.pt \
  --selfplay-dirs <サイクル67〜106の生成の出力の40個のディレクトリ> --replay-buffer-games 40000 \
  --updates 200 --warmup 10 --rounds 3 --replay-threads 30 --seed 1 \
  --out gpu-speedup-before/trainer-prep-probe-63021436/result.json
```

[trainer_prep_probe.py](alphazero-rl-gpu-speedup-trainer-prep/trainer_prep_probe.py)は、学習器と同じ分散データ並列（DDP）、コンパイル、bf16、ネステロフのモーメンタムつき確率的勾配降下法、および勾配のクリップを使い、全体のバッチ256、ミクロバッチ64で連続200回の更新を行う。
この200回の更新を、通常の学習と、入力を前もって組み立ててGPUに置いた学習とで、交互に3回ずつ回す。
前もって組み立てるのは、学習器が順伝播の前に作る入力の面、疎な方策の教師、対局の結果、および根の価値である。
各回の前に重みと最適化器の状態を初期の値へ戻し、4つのプロセスで経過時間を測り、最も長かったプロセスの時間を使う。
本測定の前に、両方の方式でそれぞれ10回の更新を回してコンパイルを済ませた。
引数で渡したサイクル67〜106のうち、直近からさかのぼって4万局以内に収まるサイクル86〜106（392ファイル、39,042局）がリプレイバッファとなり、これはサイクル106の学習のリプレイバッファと同じである。この中から200回の更新に使う51,200局面を抽出した。
出力は[result.json](alphazero-rl-gpu-speedup-trainer-prep/result.json)に置いた。

## エンジン

学習器はコミット`b09d3694`である。ネットには、系列`gpu-speedup-before`でサイクル106の学習を終えた20ブロック256チャネルのものを使った。

## 環境

[変更前の実行器の測定](alphazero-rl-gpu-speedup-before.md)と同じvast.aiのインスタンス63021436（RTX 4090を4枚、使えるCPUは122個）で、ほかの処理を止めて実行した。

## 結果

| 回 | 通常の学習（秒） | 入力を前もってGPUに置いた学習（秒） |
|---:|---:|---:|
| 1 | 10.308 | 9.494 |
| 2 | 10.083 | 9.676 |
| 3 | 10.188 | 9.668 |
| 中央値 | 10.188 | 9.668 |

各回の200回の更新の損失の和は、2つの方式の計6回すべてで、方策、価値、および結果の価値のいずれもビット単位で一致し、同じ更新を計算していることを確かめた。
組み立てを除いた場合の短縮の上限は（10.188−9.668）÷10.188＝5.10%だった。
3回の測定の最大と最小の差は、通常の学習で0.225秒（2.2%）、入力を前もってGPUに置いた学習で0.182秒だった。

## 結論

組み立てを除いた場合の短縮の上限は通常の学習の時間の5.10%で、設計書の閾値の5%をわずかに超えたので、フェーズ4で設計書にある2つの前処理の方式を試作して測る。
試作で得られる短縮はこの上限を超えないので、閾値の5%を超える余地は小さい。
この見通しを利用者に示したうえで、利用者は2026年11月28日に、計画どおり2つの方式を試作して測ると決めた。
