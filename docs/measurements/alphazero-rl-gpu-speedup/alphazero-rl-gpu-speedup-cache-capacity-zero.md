# キャッシュを付けない推論器の出力が変更前と一致することの確認

## 目的

[自己対局と学習器のGPU実行の高速化の設計書](../../plans/archived/alphazero-rl-gpu-speedup.md)の「検証」節の項目2のうち、キャッシュを付けない推論器（対局用PV-MCTSと、学習したネットの出力の照合で使う推論器）が、同じバッチの中に同じ入力を含む場合も、変更前の推論器と同じ出力を返すことを確かめる。

## コマンドライン

測定日は2026年11月28日である。
変更前の推論器はコミット`767e729f`（`master`）から、変更後の推論器はキャッシュを足したコミット`b122421b`と`crates/`の内容が同一である作業ツリーからビルドした。
どちらの作業ツリーにも、固定局面集の288局面をそれぞれ2回ずつ続けて並べ、576局面を評価させる[測定用の改変](alphazero-rl-gpu-speedup-cache-capacity-zero/nn_eval_duplicates.patch)を当てた。
この改変により、大きさ`NnBatchSize`のバッチの中に、同じ入力の依頼が隣り合って入る。
`<ネット>`には、2回目の強化学習のサイクル100で得た`cycles-rl2-az/cycle-0100/train/model.onnx`を指定した。
変更前（`old`）と変更後（`new`）の2つのバイナリと、バッチの大きさ`<B>`の2通り（7と256）の計4通りの組合せで、次の入力を`minase --protocol usi --search mcts`へ与えた。

```console
usi
setoption name RuleSet value lishogi
setoption name NnModel value <ネット>
setoption name NnCpPerLogit value 1072.6529541015625
setoption name NnBackend value cpu
setoption name NnBatchSize value <B>
isready
nn-eval out /tmp/verify/<old|new>-b<B>.json
quit
```

## エンジン

変更前は`767e729f`、変更後は`b122421b`の`crates/`である。`--search mcts`で起動したときの推論器（対局用PV-MCTSと`nn-eval`が使うもの）は`OnnxEvaluator::new`で作られ、キャッシュを持たない。

## 環境

作業機（Intel Core Ultra 7 265KF、20コア）において、ONNX RuntimeのCPUの実行プロバイダを使い、`taskset -c 0-7`で使うコアを0〜7番に制限した。

## 結果

4つの出力のSHA-256は次のとおりで、同じバッチの大きさどうしでバイト単位で一致した。

| バッチの大きさ | 変更前 | 変更後 |
|---:|---|---|
| 7 | `3e7625c8…` | `3e7625c8…` |
| 256 | `3a820abf…` | `3a820abf…` |

## 結論

キャッシュを付けない推論器は、同じバッチの中に同じ入力を含む場合も、変更前と同じ出力を返した。
