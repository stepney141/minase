# まとめた候補のLTCの非劣性の段階ゲート

## 目的

[設計書](../../plans/archived/mcts-search-gpu-speedup.md)の選別を通った変更（葉の収集の段階のNNキャッシュ、探索側の符号化、推論と葉の収集の重ね合わせ）をまとめた候補を、着手前のmasterとLTCのペンタノミアルGSPRTの非劣性の検定（H0はelo=−10、H1はelo=0）で比べ、採否を判定する。

## コマンドライン

[STCの記録](mcts-search-gpu-speedup-bundle-stc.md)と同じ[run-gate.sh](mcts-search-gpu-speedup-bundle-stc/run-gate.sh)を、リポジトリの最上位で次のように実行した。
シードは、STCの基本シード20261129200000から337ペア以上離した未使用の値である。

```console
source tools/train/zero/env.sh
export XDG_CACHE_HOME=$HOME/.cache
W=data/worktrees/mcts-search-gpu-speedup
bash $W/docs/measurements/mcts-search-gpu-speedup/mcts-search-gpu-speedup-bundle-stc/run-gate.sh $W/target/release/minase \
  71b6db37ab743638674933e0e387adf1fe27a1c8 e55beea70b995e0e0ba2c113e691fdb011b7d94b \
  mcts-search-gpu-speedup-bundle-ltc 20261130000000 time=60000+200 16 gsprt --elo0 -10 --elo1 0
```

`run-gate.sh`が実行する`minase match run`は次のとおりである。

```console
minase match run --run-dir data/matches/mcts-search-gpu-speedup-bundle-ltc --seed 20261130000000 \
  --candidate commit:71b6db37ab743638674933e0e387adf1fe27a1c8 --baseline commit:e55beea70b995e0e0ba2c113e691fdb011b7d94b \
  --candidate-args "--search mcts" --baseline-args "--search mcts" \
  --candidate-option NnModel=<ネット> --candidate-option NnCpPerLogit=1072.6529541015625 --candidate-option NnBatchSize=16 \
  --baseline-option NnModel=<ネット> --baseline-option NnCpPerLogit=1072.6529541015625 --baseline-option NnBatchSize=16 \
  --rules JCSA --each time=60000+200 --concurrency 2 gsprt --elo0 -10 --elo1 0
```

## エンジン

STCと同じである。
候補はブランチ`mcts-search-gpu-speedup`のコミット71b6db37、基準は着手前のmasterのコミットe55beea7で、両側ともMCTS、推論はTensorRTのFP16、`NnBatchSize`は16である。
ネットは、1回目の強化学習のサイクル32を現行の形式へ書き換えた`data/nets/rl1-cycle-0032-u8f16.onnx`（SHA-256の先頭`1c3c0589`）で、両側に同じファイルを渡した。
規則はJCSA（`L0,P0,R1,E0`）、手数の上限は4,096手である。

## 環境

作業機（Intel Core Ultra 7 265KF、20コア20スレッド、GPUはNVIDIA GeForce RTX 3060 Ti 8 GB）で、2026年11月30日5時44分から17時25分に行った。
両エンジンの`Threads`は1、`USI_Hash`は既定の256 MB、同時対局数は2である。
同じ機械でlishogiのBot（CPUのαβ探索）が動いていた。

## 結果

175ペアで`decision: H1`となった。

| 項目 | 値 |
|---|---|
| 有効ペア | 175 |
| 破棄ペア | 0 |
| ペンタノミアル度数 | [16, 6, 83, 16, 54] |
| LLR | +2.971 |
| 判定 | `H1`（非劣性） |
| エンジンの異常、不正着手、拒否着手、時間切れ | 0件 |
| 経過時間 | 42,088秒 |

候補の得点率は62.3%（350局で218点）であり、ロジスティックのEloに換算すると約+87である。
この換算は記録者の概算であり、GSPRTの判定には使っていない。
350局の終局は、詰みが266局、王駒の捕獲が60局、反復が24局だった。
1局の手数の中央値は533.5手だった。
思考時間の最大は、候補が662.8ミリ秒、基準が664.3ミリ秒だった。

## 結論

まとめた候補はLTCの非劣性の検定で`H1`となり、エンジンの異常、時間切れ、および拒否着手が0件だったので採用する。
