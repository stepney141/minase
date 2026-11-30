# まとめた候補のスモークテストと段階ゲートの対局条件

## 目的

[設計書](../../plans/archived/mcts-search-gpu-speedup.md)の段階ゲートの前に、選別を通った変更をまとめた候補を着手前のmasterと少数の対局で戦わせ、時間切れとエンジンの異常がないこと（設計書の検証の3）と、STCとLTCのGSPRTが判定できる程度に勝敗がつく対局条件を確かめる。

## コマンドライン

測定日は2026年11月29日である。
対局は本記録と同じ設計書のディレクトリの[run-gate.sh](mcts-search-gpu-speedup-bundle-stc/run-gate.sh)（最終版）とその途中の版で、`minase match run`を同時対局数2、`elo --pairs <ペア数>`で起動した。
条件ごとの実行ディレクトリ（`data/matches/`の下）、ネット、規則、思考制限、および`NnBatchSize`は結果の表にある。
最終版の`run-gate.sh`が実行するコマンドは次のとおりである（`<名前>`と`<シード>`は表の行ごとに異なる）。

```console
minase match run --run-dir data/matches/<名前> --seed <シード> \
  --candidate commit:3dd18cceab717eafacd7e01edd4760280bd4cb83 --baseline commit:e55beea70b995e0e0ba2c113e691fdb011b7d94b \
  --candidate-args "--search mcts" --baseline-args "--search mcts" \
  --candidate-option NnModel=<ネット> --candidate-option NnCpPerLogit=1072.6529541015625 --candidate-option NnBatchSize=<NnBatchSize> \
  --baseline-option NnModel=<ネット> --baseline-option NnCpPerLogit=1072.6529541015625 --baseline-option NnBatchSize=<NnBatchSize> \
  --rules JCSA --each <思考制限> --concurrency 2 elo --pairs <ペア数>
```

## エンジン

基準は着手前のmasterのコミットe55beea7である。
候補は、ブランチ`mcts-search-gpu-speedup`のコミット440ff7c0（NNキャッシュ、探索側の符号化、推論と収集の重ね合わせ）、その時間切れを直したコミット3dd18cce、および根がNNキャッシュに当たった探索の最初のバッチを残り時間で抑えるようにした最終の候補のコミット71b6db37である。
ハーネスはworktreeでビルドしたブランチの`minase`である。

ネットは次の3つを試した。

- 2回目の強化学習のサイクル100（`nets/cycles-rl2-az/cycle-0100.onnx`）
- 2回目の強化学習のサイクル32（`nets/cycles-rl2-az/cycle-0032.onnx`）
- 1回目の強化学習のサイクル32（`nets/cycle-0032.onnx`、SHA-256の先頭`a386eed8`）を、[convert_legacy_net.py](mcts-search-gpu-speedup-bundle-stc/convert_legacy_net.py)で現行の形式に書き換えたもの（`data/nets/rl1-cycle-0032-u8f16.onnx`、SHA-256の先頭`1c3c0589`）。1回目のネットは入力と方策がfloat32の旧形式で、現行の推論器が読めない。スクリプトは、グラフの先頭にuint8からfloat32への変換を、方策の後ろに現行の形式のラベルの抜き出しとFP16への変換を足し、重みは変えない。乱数の入力8局面で元のネットと比べると、価値の差は0、ラベルの方策のlogitの差は最大0.0154（FP16の丸めの範囲）だった。

## 環境

作業機（Intel Core Ultra 7 265KF、20コア20スレッド、GPUはNVIDIA GeForce RTX 3060 Ti 8 GB）で、14時53分から18時21分に行った。
同じ機械でlishogiのBot（CPUのαβ探索）が動いていた。
両エンジンの`Threads`は1、`USI_Hash`は既定の256 MB、同時対局数は2である。

## 結果

| 実行ディレクトリ | 候補 | ネット | 規則 | 思考制限 | `NnBatchSize` | ペア | 終局 | 時間切れ |
|---|---|---|---|---|---:|---:|---|---|
| `mcts-search-gpu-speedup-bundle-smoke-stc` | 440ff7c0 | RL2のサイクル100 | JCSA | 10000+100 | 256 | 4 | 8局すべて反復の引き分け（38〜110手） | 0 |
| `mcts-search-gpu-speedup-bundle-smoke-stc-lishogi` | 440ff7c0 | RL2のサイクル100 | lishogi | 10000+100 | 256 | 4 | 8局すべて反復の引き分け（26〜206手） | 0 |
| `mcts-search-gpu-speedup-bundle-smoke-stc-contempt` | 440ff7c0 | RL2のサイクル100 | lishogi（両者に`DrawValueBlack`と`DrawValueWhite`を−200） | 10000+100 | 256 | 4 | 8局すべて反復の引き分け（18〜682手） | 0 |
| `mcts-search-gpu-speedup-bundle-smoke-stc-r2` | 440ff7c0 | RL2のサイクル100 | `L1,L2,P0,P3,R2,E1,E3` | 10000+100 | 256 | 4 | 勝ち5局、4096手の打ち切り3局（3ペアを破棄） | 0 |
| `mcts-search-gpu-speedup-bundle-smoke-c32-stc` | 440ff7c0 | RL2のサイクル32 | JCSA | 10000+100 | 256 | 3 | 6局すべて反復の引き分け | 0 |
| `mcts-search-gpu-speedup-bundle-smoke-byoyomi` | 440ff7c0 | RL1のサイクル32 | JCSA | 秒読み300 | 256 | 3 | 勝ち1局、引き分け2局、打ち切り1局、時間切れ2局 | 候補2（311ミリ秒、334ミリ秒） |
| `mcts-search-gpu-speedup-bundle-smoke-suddendeath` | 440ff7c0 | RL1のサイクル32 | JCSA | 10000+0 | 256 | 3 | 6局すべて反復の引き分け | 0 |
| `mcts-search-gpu-speedup-bundle-smoke-byoyomi2` | 3dd18cce | RL1のサイクル32 | JCSA | 秒読み300 | 256 | 4 | 勝ち1局、引き分け5局、時間切れ2局 | 基準2（306ミリ秒、327ミリ秒） |
| `mcts-search-gpu-speedup-bundle-smoke-stc2` | 3dd18cce | RL1のサイクル32 | JCSA | 10000+100 | 256 | 3 | 6局すべて反復の引き分け | 0 |
| `mcts-search-gpu-speedup-bundle-smoke-stc-b16` | 3dd18cce | RL1のサイクル32 | JCSA | 10000+100 | 16 | 4 | 勝ち7局（510〜2,295手）、引き分け1局 | 0 |
| `mcts-search-gpu-speedup-bundle-smoke-byoyomi3` | 71b6db37 | RL1のサイクル32 | JCSA | 秒読み300 | 256 | 3 | 勝ち3局、引き分け3局 | 0 |
| `mcts-search-gpu-speedup-bundle-smoke-suddendeath2` | 71b6db37 | RL1のサイクル32 | JCSA | 10000+0 | 256 | 3 | 6局すべて反復の引き分け | 0 |
| `mcts-search-gpu-speedup-bundle-smoke-stc-b16-2` | 71b6db37 | RL1のサイクル32 | JCSA | 10000+100 | 16 | 3 | 勝ち5局、引き分け1局 | 0 |

どの実行も、エンジンの異常、不正着手、および拒否着手は0件だった。
秒読み300ミリ秒ではsoftとhardがともに270ミリ秒になる。
候補440ff7c0の時間切れは、推論中のバッチがある間の次のバッチの収集に時刻の判定がなく、softを過ぎても収集を続けたためだった（[教訓](../../lessons/time-check-collection-during-pipelined-inference.md)）。
コミット3dd18cceでその収集をsoftで打ち切るようにした後、秒読み300ミリ秒の8局で候補の思考時間の最大は287ミリ秒で、時間切れはなかった。
同じ実行で基準が2局を時間切れで落としており、2局を同時に指す負荷の下では、着手前のmasterも秒読み300ミリ秒の余裕30ミリ秒を超えることがある。
その後、レビューで、根がNNキャッシュに当たると最初のバッチの幅が残り時間で抑えられない経路が見つかり、直前の探索の1葉あたりの時間を持ち越すように直した（コミット71b6db37）。
最終の候補71b6db37の思考時間の最大は、秒読み300ミリ秒で285.7ミリ秒（基準284.3ミリ秒）、加算なしの10秒で98.5ミリ秒（基準92.6ミリ秒）、STCで179.9ミリ秒（基準180.5ミリ秒）だった。
候補3dd18cceで始めた段階ゲートのSTCは、この修正のために3ペアで止め、実行ディレクトリを`mcts-search-gpu-speedup-bundle-stc-aborted`へ移した。止めた時点の判定は`pending`（LLR −0.083）であり、この3ペアは判定に使わない。

## 結論

最終の候補71b6db37は、STC、秒読み300ミリ秒、および加算のない10秒の対局で時間切れ、エンジンの異常、不正着手、および拒否着手が0件だった。
2回目の強化学習のネットどうしと、既定の`NnBatchSize` 256では、STCの対局がほとんど反復の引き分けに終わって判定できないので、段階ゲートは、利用者の決定（1回目の強化学習のサイクル32と規則JCSA）に従って書き換えたサイクル32のネットを使い、過去のMCTSどうしの測定と同じ`NnBatchSize` 16で行う。
