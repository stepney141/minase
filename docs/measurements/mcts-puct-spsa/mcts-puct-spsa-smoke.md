# 対局用探索の係数を調整する道具のスモークテスト

## 目的

[対局用探索の係数を調整する設計書](../../plans/mcts-puct-spsa.md)のフェーズ2の最後の確認として、探索の変更と係数表を入れたコミットを対象に、1反復あたり8ペアの対局を3反復行う小規模な調整のセッションを走らせる。
1ペアは、同じ開始局面で先後を入れ替えた2局である。
このセッションで、エンジンへの起動引数の受け渡し、ニューラルネットワーク（以下ネット）のSHA-256の記録、途中で止めた後の再開、および結果を係数表へ反映する処理が動くことを確かめる。
この測定は道具の動作だけを確かめるものであり、得られた係数の値は採否にも本番の調整にも使わない。

## コマンドライン

調整には、全係数を正負に同時に揺らした2つの設定を対局させて勝敗から係数を更新する同時摂動確率近似（以下SPSA）の道具`minase spsa`を使った。
2026年12月26日に、リポジトリの最上位ディレクトリで推論用の環境変数を読み込んでから、次のコマンドを順に実行した。
係数の照会と対局を行うコマンドには、メモリ上限を課すラッパー`compute`を付けた。
`<runner>`は、ブランチ`mcts-puct-spsa`の作業用ディレクトリでリリースビルドした`data/worktrees/mcts-puct-spsa/target/release/minase`である。

```console
source tools/train/zero/env.sh
export XDG_CACHE_HOME=/home/stepney141/.cache
compute <runner> spsa params \
  --engine commit:7bc84bd7155b6d422c935b3f4e0467c7295cc4d3 --engine-args "--search mcts" \
  > /tmp/mcts-puct-spsa-smoke/smoke.params
compute <runner> spsa \
  --run-dir data/spsa/mcts-puct-spsa-smoke --seed 20261226000000 \
  --engine commit:7bc84bd7155b6d422c935b3f4e0467c7295cc4d3 --engine-args "--search mcts" \
  --params /tmp/mcts-puct-spsa-smoke/smoke.params \
  --option NnModel=/home/stepney141/board-games/minase/data/nets/rl1-cycle-0032-u8f16.onnx \
  --option NnCpPerLogit=1072.6529541015625 \
  --option NnBatchSize=16 \
  --rules lishogi --each nodes=800 --concurrency 2 \
  --iterations 3 --pairs-per-iteration 8
compute <runner> spsa --resume data/spsa/mcts-puct-spsa-smoke
compute <runner> spsa --resume data/spsa/mcts-puct-spsa-smoke
<runner> spsa apply --run-dir data/spsa/mcts-puct-spsa-smoke \
  --source /tmp/mcts-puct-spsa-smoke/apply/params.rs
```

`spsa params`が生成したパラメーターファイルは次の内容であり、書き換えずに使った。
各行は、係数の名前、開始値、最小値、最大値、最後の反復での摂動幅、および最後の反復での学習率の比である。

```text
PuctInit, 144, 100, 200, 16.666666666666668, 0.002
PuctFpuReduction, 47, 0, 80, 13.333333333333334, 0.002
PuctInitRoot, 116, 100, 200, 16.666666666666668, 0.002
PolicyTemperature, 140, 100, 200, 16.666666666666668, 0.002
LcbMinVisitRatio, 50, 10, 100, 15, 0.002
```

基本シードと`spsa apply`の書き換え先は、ほかの測定と作業ツリーに影響しないように選んだ。
基本シードは`20261226000000`であり、同じ対局の列が重ならないように、[回数測定](mcts-puct-spsa-stc-nodes.md)の基本シード`20261222001000`から総ペア数の24より十分に離した。
`spsa apply`の`--source`には、作業ツリーを書き換えないように、対象コミットの係数表`crates/minase/src/search/mcts/params.rs`を写したファイルを指定した。

## エンジン

調整の対象は、ブランチ`mcts-puct-spsa`のコミット`7bc84bd7155b6d422c935b3f4e0467c7295cc4d3`（設計書のコミット`T`）である。
このコミットは2つの探索の変更を含み、係数表の既定値を調整の開始値にしている。
1つ目の変更は、未訪問の手に仮に与える価値（First Play Urgency）を下げる量の計算に使う、方策の和の定義の変更である。
2つ目の変更は、価値の信頼下限（lower confidence bound、以下LCB）による最終手の選択である。
`minase spsa`は、このコミットを`--features tuning`つきの調整用ビルドにして`target/match-cache/`へ置き、起動引数`--protocol usi --search mcts`でモンテカルロ木探索（以下MCTS）を選んで起動した。
実行条件の記録`manifest.json`には、エンジンの実行ファイルのSHA-256として`0b80fe03a96d6f7f2e5e835b1c3b9a1f13d676f69bf36404073fc5630516f98d`、追加の起動引数として`["--search", "mcts"]`が記録された。
一方、セッションを動かした側の`minase` 3.9.0は同じコミットのリリースビルドであり、「結果」の節で述べる3回の起動について`invocations.json`に記録された実行ファイルのSHA-256は、どれも`d0d31b5fab3f91051de895f495d85685b2161581e8aa2818dde89e6704ba3c88`であった。

ネットには、1回目の強化学習のサイクル32の重みを現行の入出力の形式へ書き換えた`data/nets/rl1-cycle-0032-u8f16.onnx`を使った。
設計書では同じ学習の状態から`export-onnx`で書き出し直したファイルを使う予定だったが、このファイルも重みは同じであり、2026年11月29日以降のMCTSの測定で使ってきたものなので、新しく書き出さずに流用した（[変換の手順と元のネットとの照合](../mcts-search-gpu-speedup/mcts-search-gpu-speedup-bundle-smoke.md)）。
`manifest.json`に記録された`network_sha256`は`1c3c0589885b65b38f1fb37bd219b41e552a178d2862f7218b4338816f4c0a37`であり、`sha256sum`で求めたファイルの値と一致した。

エンジンの設定と対局の条件は、全対局で共通である。
エンジンへ固定で送ったオプションは、`NnModel`、ネットの価値を評価値へ換算する尺度`NnCpPerLogit=1072.6529541015625`、および1回の推論に送る局面数の上限`NnBatchSize=16`である。
ワーカー数と探索木の容量はエンジンの既定値（`Threads=1`、`USI_Hash=256`）のままとし、推論にはNVIDIAの推論ランタイムTensorRTを使った。
対局には規則セット`lishogi`（正規化後の規則コードは`L1,L2,P0,P3,R1,E1,E3`）を使い、思考制限は1手のシミュレーションの回数を800回に固定する`nodes=800`、手数上限は4,096手、応答の期限は120秒とした。

## 環境

測定は開発と測定を兼ねる作業機`whitebase`で実行した。
CPUは物理20コア、論理20コアのIntel Core Ultra 7 265KF、物理メモリは33,218,715,648バイト（約30.9 GiB）、GPUはビデオメモリ8 GBのNVIDIA GeForce RTX 3060 Ti 1枚である。

対局は2ペアを同時に進め、その間に同じ機械で動いていた処理は次のとおりである。
ほかの対局の測定、学習、およびGPUを使う計算は動いていなかったが、「結果」の節で述べる2回目と3回目の起動の実行中は、この設計書のテストのビルドと実行が並行して動いていた。
思考制限は1手のシミュレーションの回数を固定する指定なので、この並行の処理は対局の内容を変えず、経過時間だけに影響する。

## 結果

セッションは3回の起動で完了した。
各起動の経過は次のとおりである。

| 起動 | 開始 | 終わり方 | 保存した反復 |
|---|---|---|---|
| 1回目（新しいセッション） | 12時14分05秒 | 開始から120秒後に、どの反復も終わる前にプロセスを止めた | なし |
| 2回目（`--resume`） | 12時16分38秒 | 反復1を12時27分36秒、反復2を12時34分34秒に保存した後、反復3の対局の途中でプロセスを止めた | 反復1、反復2 |
| 3回目（`--resume`） | 12時35分42秒 | 反復3を12時43分32秒に保存して正常に終了した（この起動の経過時間は469.12秒） | 反復3 |

2回の再開はどちらも、`manifest.json`から実行条件と追加の起動引数を読み、同じコミットの調整用ビルドをMCTSで起動して、ネットのSHA-256を照合したうえで残りの反復を進めた。

1回目と2回目の起動で`minase spsa`を止めた後、対局用のエンジンのプロセスは1つも残っていなかった。

終了時の要約と反復の記録から得た値を次の表に示す。
ペアの分類は、正の側に揺らした設定から見た1ペア2局の合計得点であり、勝ちを1点、引き分けを0.5点として0、0.5、1、1.5、2点の5段階に分ける。

| 項目 | 値 |
|---|---|
| 適用した反復の数 | 3（総反復数3） |
| 有効ペア数と破棄ペア数 | 有効24ペア、破棄0ペア |
| ペアの分類の度数（0、0.5、1、1.5、2点） | `[5, 2, 9, 4, 4]` |
| 正の側に揺らした設定から見た、反復ごとの勝ち数と負け数の差`D` | 反復1は−11、反復2は+5、反復3は+6 |
| 48局の終局の内訳 | 王駒の捕獲による勝ち38局、裸玉による勝ち4局、同一局面の反復による引き分け6局 |
| 異常件数（`engine_failures`） | 不正着手`illegal_moves=0`、クラッシュ`crashes=0`、応答タイムアウト`timeouts=0`、時間切れ`time_forfeits=0`、拒否着手`rejected_moves=0` |

係数の開始値と最終値は次のとおりである。

| 係数 | 開始値 | 最終値 | 四捨五入した最終値 |
|---|---:|---:|---:|
| `PuctInit` | 144 | 144.17613993900125 | 144 |
| `PuctFpuReduction` | 47 | 46.53908804879902 | 47 |
| `PuctInitRoot` | 116 | 115.82386006099878 | 116 |
| `PolicyTemperature` | 140 | 140.97376959058056 | 141 |
| `LcbMinVisitRatio` | 50 | 49.12360736847748 | 49 |

`spsa apply`は、係数表の写しの既定値がセッションの開始値と等しいことを検査したうえで、`PolicyTemperature`の既定値を140から141へ、`LcbMinVisitRatio`の既定値を50から49へ書き換え、残りの3つの係数は変更なしと報告した。
書き換えた後のファイルと元の係数表との差分は、この2行の既定値だけであった。

## 結論

`--engine-args`によるMCTSの起動、ネットのSHA-256の記録と再開時の照合、反復を1つも保存する前の中断と一部の反復を保存した後の中断の2通りからの再開、およびMCTSの係数表への反映がすべて動き、エンジンの異常は0件だったので、フェーズ2の道具の動作の確認を終えた。
