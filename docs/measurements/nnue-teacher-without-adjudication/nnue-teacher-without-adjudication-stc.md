# nnue-teacher-without-adjudication-stc

## 目的

[3処理を外した教師の設計書](../../plans/archived/nnue-teacher-without-adjudication.md)のフェーズ5の強さの比較として、3処理（王手の局面の除外、開始局面の選別、および評価値による打ち切り）を外した教師から学んだ候補のネットと、対照のネット（世代反復の第3世代のネット）を、段階ゲートのSTC（短時間の逐次検定）で比べ、候補のネットをLTCへ進めるかを判定する。

## コマンドライン

手元の計算機ryzen0に、本書のブランチ（コミット`bcba1016b89f3337047ca63a767c79448b80111c`）と判定のエンジンの参照をgit bundleで送ってビルドした対局ハーネスで、次のコマンドを実行した。

```console
target/release/minase match run --run-dir data/matches/nnue-teacher-without-adjudication-stc --seed 20261205000000 \
  --candidate commit:cd3e2b5c1b55cf34db33cb52ff025d1e3f86afe6 --baseline commit:cd3e2b5c1b55cf34db33cb52ff025d1e3f86afe6 \
  --candidate-option EvalFile=/var/tmp/minase-ntwa-net/cd3cf702f6831e7262c753b7615b99e1bf265300dfce11edd1366a4757ed4e94.bin \
  --baseline-option EvalFile=/var/tmp/minase-ntwa-net/cbbccf6f5ee7097fd890086d2cf4bca72ed969da28353cb0c4a2f4d781acc244.bin \
  --rules lishogi --each time=10000+100 --concurrency 30 gsprt --max-pairs 3000
```

対局ハーネスの版は3.2.0で、実行ファイルのSHA-256は`56a1ed7998d6c4c54aa33484330757f25e755a50b98c2a34550ed5b221f5cc72`である。
検定はペンタノミアルGSPRTで、H0＝0 Elo、H1＝10 Elo、α＝β＝0.05である（[測定の手引き](../../guides/sprt.md)）。
終わった後に、実行ディレクトリと標準出力のログを作業機の`data/matches/`へ写した。

## エンジン

候補と基準の両方に、判定のエンジン（コミット`cd3e2b5c1b55cf34db33cb52ff025d1e3f86afe6`、参照`refs/nnue-teacher-without-adjudication/judge`）を使い、ネットだけを`EvalFile`で替えた。
対局ハーネスがこのコミットからビルドした実行ファイルのSHA-256は`fc66ac6e198c14806e3c971b800fec42d18c4f233dd6ceb9fd1c2db4fd341fa6`である。
`manifest.json`の`network_sha256`は、候補が`cd3cf702f6831e7262c753b7615b99e1bf265300dfce11edd1366a4757ed4e94`（[候補のネットの学習の記録](nnue-teacher-without-adjudication-candidate-training.md)）、基準が`cbbccf6f5ee7097fd890086d2cf4bca72ed969da28353cb0c4a2f4d781acc244`（第3世代のネット）である。
規則セットは`lishogi`（規則コード`L1,L2,P0,P3,R1,E1,E3`）である。

## 環境

ryzen0はAMD Ryzen Threadripper 2990WX（物理32コア、論理64スレッド、メモリ125 GiB）である。
対局ハーネスの`invocations.json`は物理コア数を8と記録しているが、`lscpu`では1ソケット32コアである。
両側とも探索のワーカー数は1、`USI_Hash`は256 MBであり、同時対局数は30である。
時間制御は持ち時間10秒、1手ごとの加算0.1秒（`time=10000+100`）である。
測定は2026年12月5日に行い、その間ryzen0ではほかの重い処理を動かしていない。

## 結果

443ペアで判定が出た。
ペンタノミアル度数（候補から見たペアの得点が0、0.5、1、1.5、2点だったペアの数）は[82, 43, 221, 46, 51]、LLRは−2.950、判定は`H0`である。
破棄ペアは0件である。
不正着手、クラッシュ、応答タイムアウト、時間切れ（`time_forfeits`）、および拒否着手は、いずれも0件である。
累計実行時間は1,669秒である。
判定の時点で走っていた8ペアも保存されたが、統計には入っていない。

ペアの得点の平均は0.467であり、Eloに換算すると約−23になる。
この換算は、判定の根拠ではない参考値である。

## 結論

候補のネットはSTCで`H0`となり、設計書の規則により、強いとは判定せず、LTCへ進めない。
