# chustockfish-v030-equal-time

## 目的

minase v3.2.0と、外部の中将棋エンジンChuStockfish v0.3.0を、同じ持ち時間（60秒、1手ごとに1秒加算）で100ペア（200局）対局させ、どちらが強いかを確かめる。
1ペアは、同じ開始局面から先後を入れ替えて指す2局である。
ChuStockfishは、jh85氏が公開している、αβ探索とNNUE（ニューラルネットによる評価関数）で指す中将棋エンジンであり、v0.3.0は2026年12月8日に公開された。
採否の測定ではなく、このエンジンとの最初の対局である。

## コマンドライン

対局ハーネスは、master `64670baa`の作業ツリーにあったバイナリ（v3.2.0、SHA-256 `a89e202d66329c65656093d6f46e85bedf326aa8deff91664ed28960a745967a`）から起動した。

```console
target/release/minase match run \
  --run-dir data/matches/chustockfish-v030-equal-time --seed 2026121001 \
  --candidate commit:0a45cadc7b82d733400e6a656753440018515bac \
  --candidate-option EvalFile=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin \
  --baseline "../chustockfish/chustockfish" \
  --baseline-option EvalFile=../chustockfish/models/chustockfish-v3-w1024.nnue \
  --baseline-option Hash=256 --baseline-option RootGuardNodes=2000 \
  --candidate-hash 256 --each time=60000+1000 --rules lishogi \
  --concurrency 16 --max-ply 4096 --response-timeout 120 elo --pairs 100
```

全勝の標本ではペア得点の分散が0になり、`minase match report`は`pair score variance is zero`のエラーで終了するので、標準出力の最終サマリと`pairs/`の保存記録を記録の値とする。

## エンジン

候補はminase v3.2.0のコミット`0a45cadc7b82d733400e6a656753440018515bac`（バイナリのSHA-256 `a1e6cb372f27f3e1e1ba544edfdfd64e74b235fc2a7e373874d7ece73c464806`）であり、`Threads`は1である。
ネットは[HaChuとの比較](hachu-v320-benchmark.md)と同じもので、`network_sha256`は`415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9`である。

基準は[ChuStockfish](https://github.com/jh85/chustockfish)のコミット`54a7d3a7a9a12355c7f48520e19bbe25648cc420`（2026年12月8日、v0.3.0）である。
`../chustockfish`へ複製し、g++ 16.2.1で`make chustockfish`（`-O3 -march=native`）を実行してビルドした（バイナリのSHA-256 `9d1119a53b63d7f5e2f84401fabbf2c390a73a38c228f7339938b4974b351ec5`）。
ネットはv0.3.0のリリースが配布する`chustockfish-v3-w1024.nnue`（210,639,804バイト、SHA-256 `f7c9fed340c178e811b5d2dace58dd7df7a6f960cf70606b744f28b8a5863bfa`）である。
ChuStockfishはネットのチェックサムを報告しないので、基準の`network_sha256`は`null`である。
オプションは、置換表の`Hash`を256 MBにし、作者の対局用スクリプト`tools/play_server.sh`の既定値に合わせて`RootGuardNodes`を2000にした。
`Threads`（既定1）、`QDepth`（既定6）、`Advance`（既定2）、および`PVS`（既定`true`）は既定値のままである。
ChuStockfishのREADMEは評価関数の推論にAVX-512 VNNIを使うと述べるが、測定機のCPUはAVX-512を持たないので、この経路はコンパイルされていない。

規則セットは、審判層とminase側の双方に`lishogi`（`L1,L2,P0,P3,R1,E1,E3`）を与えた。各コードの内容は[chu-shogi.md](../../rules/chu-shogi.md)の第10章にある。
ChuStockfishの`position`はLishogiの規則に固定されており、切り替えられない。
ChuStockfishは未知のオプション名を無視するので、ハーネスが送る`RuleSet`と`ResignValue`は効かない。

接続の前に、ソースコードの確認と事前の対局で通信の互換を確かめた。
升名、指し手、およびSFEN（局面の文字列表記）の文法は、ChuStockfishの`src/usi.cpp`と`src/sfen.cpp`を読み、minaseの表記（[USIの独自拡張](../../guides/usi-extensions.md)）と同じであることを確かめた。
続けて、ネットなしの1手0.1秒の2ペアと、本測定と同じネットとオプションでの持ち時間10秒＋0.1秒の4ペア（シード7）を対局させた。
どちらも異常は0件で、ペンタノミアル度数は[0, 0, 0, 0, 2]と[0, 0, 0, 0, 4]だった。
ChuStockfishは、自分の規則で不合法と判定した着手を含む`position`を受けると、次の`go`に`bestmove resign`を返す。
そのため、審判層とChuStockfishの規則が食い違った対局は、ChuStockfishの投了として記録され、通常の負けと区別できなくなる。
本測定の200局に、投了で終わった対局はなかった。

## 環境

CPUはIntel Core Ultra 7 265KF（物理20コア、論理20コア、実メモリ33,218,797,568バイト）、OSはLinuxである。
候補と基準の`Threads`は1、候補の`USI_Hash`と基準の`Hash`は256 MBである。
同時対局数は明示の16、手数上限は4,096手、応答タイムアウトは120秒である。
思考制限は両者とも持ち時間60秒、1手ごとに1秒加算である。
開始局面は、ハーネスがペアごとに初期局面からランダムな着手を8〜12手進めて作る。
2026年12月10日2時26分から3時42分に実施した。
開始の前に進行中の測定がないことを`pgrep`で確かめた。
同じ機械では開発用GUIのコンテナとブラウザなどが動いており、開始の約5分前の1分間の負荷平均は約9だった。

## 結果

| 量 | 値 |
|---|---:|
| 有効ペア | 100（破棄0） |
| ペンタノミアル度数 | [0, 0, 0, 0, 100] |
| 勝敗（minaseから見て） | 200勝0敗0分 |
| Elo | 全勝のため点推定は無限大 |
| エンジン異常 | 不正着手0、クラッシュ0、応答タイムアウト0、時間切れ0、拒否着手0 |
| 経過時間 | 4,591.8秒（`summary.json`の累計は4,591.6秒） |

200局の終局理由は、王駒の捕獲が183局、反復の裁定が15局、裸玉の裁定が2局である。

反復の15局は、規則R1がChuStockfishの負けと裁定した対局である。
R1は、同一局面の4回目の出現で、それまで攻撃的着手だけを続けた側を負けとする。
ChuStockfishは探索の中で反復を評価値0（引き分け）として扱い、付属の対局スクリプト`tools/match.py`も4回の反復を引き分けに数える。
15局のうち14局で、minaseは最後の手の評価値に、反復による勝ちを表す29,742を出した。
ChuStockfishは反復に入ると評価値0を出すことがあるので、各局でChuStockfishが最後に出した0以外の評価値を見ると、14局で−300以下（最小は−7,358）、残る1局で−155だった。
したがって、この15局はminaseがR1の裁定を読んで選んだ勝ちであり、ChuStockfishの数え方では引き分けになる。
15局を引き分けに数え直すと、minaseの185勝0敗15分である。

対局の後に、200局の全着手（開始局面を作る手を含む）を、ChuStockfishに付属する審判用の`chustockfish-gen`で再生した。
`chustockfish-gen`が拒否した着手はなく、対局の途中で終局と判定した局面もなかった。
王駒の捕獲と裸玉で終わった185局は、最終局面の判定（`royalslost`と`bareking`）が審判層の裁定と勝者まで一致した。
反復の15局は、`chustockfish-gen`が反復を判定しないので、最終局面を続行中と判定した。

1局の手数（開始局面を作る8〜12手を含む）は中央値270.5手、最小151手、最大576手である。
1手の思考時間の中央値は、minaseが0.87秒、ChuStockfishが1.11秒であり、残り時間の最小値はminaseが2.03秒、ChuStockfishが0.99秒である。
探索が完了した深さの中央値は、minaseが21、ChuStockfishが8である。
ChuStockfishは`info`の行を探索の最後に1回だけ出し、停止理由と経過時間を出さないので、記録にこの2項目はない。
1局のCPU時間の中央値は、minaseが141.6秒、ChuStockfishが176.9秒である。
最大常駐メモリの200局を通じた最大値は、minaseが485 MiB、ChuStockfishが525 MiBである。

## 結論

持ち時間60秒＋1秒の対等な条件で、minase v3.2.0はChuStockfish v0.3.0に200戦全勝し、異常は0件だった。
このうち15勝は、ChuStockfishが引き分けと読む反復を規則R1が負けと裁定したものであり、王駒の捕獲と裸玉による勝ちは185局である。
全勝で差の大きさは測れていないので、差を数値で得るには、[HaChuとの比較](hachu-v320-benchmark.md)と同じくminaseの持ち時間を減らした測定が要る。
