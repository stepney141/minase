# まとめた候補のSTCの非劣性の段階ゲート

## 目的

[設計書](../../plans/archived/mcts-search-gpu-speedup.md)の選別を通った変更（葉の収集の段階のNNキャッシュ、探索側の符号化、推論と葉の収集の重ね合わせ）をまとめた候補を、着手前のmasterとSTCのペンタノミアルGSPRTの非劣性の検定（H0はelo=−10、H1はelo=0）で比べ、LTCへ進めるかを判定する。

## コマンドライン

本記録と同名のディレクトリにある[run-gate.sh](mcts-search-gpu-speedup-bundle-stc/run-gate.sh)を、リポジトリの最上位で次のように実行した。

```console
source tools/train/zero/env.sh
export XDG_CACHE_HOME=$HOME/.cache
W=data/worktrees/mcts-search-gpu-speedup
bash $W/docs/measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-bundle-stc/run-gate.sh $W/target/release/minase \
  71b6db37ab743638674933e0e387adf1fe27a1c8 e55beea70b995e0e0ba2c113e691fdb011b7d94b \
  mcts-search-gpu-speedup-bundle-stc 20261129200000 time=10000+100 16 gsprt --elo0 -10 --elo1 0 --max-pairs 3000
```

`run-gate.sh`が実行する`minase match run`は次のとおりである。

```console
minase match run --run-dir data/matches/mcts-search-gpu-speedup-bundle-stc --seed 20261129200000 \
  --candidate commit:71b6db37ab743638674933e0e387adf1fe27a1c8 --baseline commit:e55beea70b995e0e0ba2c113e691fdb011b7d94b \
  --candidate-args "--search mcts" --baseline-args "--search mcts" \
  --candidate-option NnModel=<ネット> --candidate-option NnCpPerLogit=1072.6529541015625 --candidate-option NnBatchSize=16 \
  --baseline-option NnModel=<ネット> --baseline-option NnCpPerLogit=1072.6529541015625 --baseline-option NnBatchSize=16 \
  --rules JCSA --each time=10000+100 --concurrency 2 gsprt --elo0 -10 --elo1 0 --max-pairs 3000
```

## エンジン

候補はブランチ`mcts-search-gpu-speedup`のコミット71b6db37、基準は着手前のmasterのコミットe55beea7である。
両側ともMCTS（`--search mcts`）で、推論はTensorRTのFP16、`NnBatchSize`は16である。
ネットは、1回目の強化学習のサイクル32（`nets/cycle-0032.onnx`）を[convert_legacy_net.py](mcts-search-gpu-speedup-bundle-stc/convert_legacy_net.py)で現行の形式へ書き換えた`data/nets/rl1-cycle-0032-u8f16.onnx`（SHA-256の先頭`1c3c0589`）で、両側に同じファイルを渡した。
対局条件を選んだ経緯は[スモークテストの記録](mcts-search-gpu-speedup-bundle-smoke.md)にある。
規則はJCSA（`L0,P0,R1,E0`）、手数の上限は4,096手である。
ハーネスはworktreeでビルドしたブランチの`minase`である。

## 環境

作業機（Intel Core Ultra 7 265KF、20コア20スレッド、GPUはNVIDIA GeForce RTX 3060 Ti 8 GB）で、2026年11月29日20時46分から11月30日5時44分に行った。
両エンジンの`Threads`は1、`USI_Hash`は既定の256 MB、同時対局数は2である。
同じ機械でlishogiのBot（CPUのαβ探索）が動いていた。

## 結果

337ペアで`decision: H1`となった。

| 項目 | 値 |
|---|---|
| 有効ペア | 335 |
| 破棄ペア | 2（4,096手の打ち切り） |
| ペンタノミアル度数 | [37, 46, 132, 49, 71] |
| LLR | +2.961 |
| 判定 | `H1`（非劣性） |
| エンジンの異常、不正着手、拒否着手、時間切れ | 0件 |
| 経過時間 | 32,274秒 |

有効ペアの候補の得点率は55.3%（670局で370.5点）であり、ロジスティックのEloに換算すると約+37である。
この換算は記録者の概算であり、GSPRTの判定には使っていない。
破棄を含む676局の終局は、詰みが465局、反復が115局、王駒の捕獲が94局、手数の上限が2局だった。
1局の手数の中央値は613手だった。
思考時間の最大は、候補が189.5ミリ秒、基準が199.7ミリ秒だった。

この測定の前に、同じ候補と条件で標準の仮説（H0はelo=0、H1はelo=10）のSTCを始めたが、利用者の決定（明確な棋力の低下がなければ採用する）で非劣性の検定に改めるため、97ペア（ペンタノミアル度数[14, 13, 42, 13, 15]、LLR −0.031、`pending`）で止めた。実行ディレクトリは`data/matches/mcts-search-gpu-speedup-bundle-stc-h1-10`にあり、判定には使わない。
さらにその前に、コミット3dd18cceの候補で始めたSTCを、最初のバッチの時間の修正のために3ペアで止めた（`data/matches/mcts-search-gpu-speedup-bundle-stc-aborted`）。

## 結論

まとめた候補はSTCの非劣性の検定で`H1`となったので、同じ仮説でLTCへ進める。
