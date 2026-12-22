# 将棋のNNUE学習器tataraのアーキテクチャと学習技法

本書は、将棋のNNUE学習器tataraが採用しているアーキテクチャ、入力特徴、および学習の技法と、周辺の将棋およびチェスの実装で公開された対局記録を、ソース、コミット、プルリクエスト、および実験記録から調べた調査メモである。
資料は2026年11月3日に参照し、数値の出典の一覧は[付録](tatara-nnue-transfer/sources.md)にまとめた。
当時のminaseへの当てはめ、推論費用の試算、および初期の優先順位は[将棋のNNUE学習器tataraからminaseへ移す技法の初期優先順位と費用試算](../proposals/archived/tatara-nnue-initial-order.md)に、残る未決候補は[NNUEの構成と学習方法の残りの候補](../proposals/nnue-architecture-and-training-candidates.md)にある。

NNUE（efficiently updatable neural network）は、第1層の出力を着手ごとに差分で更新できる小さなニューラルネット評価関数である。
tataraは、RustのホストとCUDAのカーネルで将棋のNNUEを学習するツールであり、学習したネットは同じ作者の将棋エンジンrshogiの評価関数として使われる。
tataraの用語のFT（feature transformer）は第1層にあたり、L1、L2、L3はその後段の全結合層である。
nEloは先後を入れ替えた2局の組の結果から求めた正規化Eloであり、tataraとrshogiの記録はこの単位を使う。
Eloはロジスティック曲線による勝率換算の単位であり、tanuki-の開発者nodchip氏の記事とStockfishの再計算値はこの単位を使う。
2つの単位は換算しない。

## 結論

第1に、tataraとその周辺の資料で、単独またはそれに近い条件の対局によって効果が記録されている技法は限られている。
記録があるのは、活性化のPairwise（SCReLUに対して+29.5 ±13.2 nElo、ただし後段の活性化と第1層の尺度の差を含む）、第1層の初期値のfan-in則への縮小（+31.17 ±13.79 nElo）、局面進行度による後段重みの区分（bucket。王の位置によるbucketに対して+30.72 ±12.10 Elo）、および特徴分解（+8 ±10 nEloで劣化なし、学習量の単位であるsuperbatch 40回時点で+29 Eloかつ学習速度+52.8%）である。
一方、norm loss、勝率モデル損失の一般化、L2とL3のshared項、全結合層の量子化考慮学習（dense QAT）、チェックポイントの平均、および学習率の減衰率`0.992`は、プルリクエストやissueに対局の結果が記録されていない。

第2に、tataraをはじめとする将棋用NNUEの大型構造の利得は、教師データの規模を確認できた事例ではいずれも約80億局面以上の条件で測られている。
また、tataraの`--psqt`（線形の経路）は隠れ層の経路と同じ1つの損失から同時に勾配を受け、線形の経路だけを学習後に対局結果へ回帰する方式はtatara、Stockfish、およびnnue-pytorchのいずれにも見当たらない（`crates/gpu-kernels/src/layerstack/psqt.rs` 11〜30行）。

第3に、tataraにも周辺の公開記録にも、特定の駒の配置の偏りを世代ごとに追跡して測った記録はない。

## 調べた版

本文のtataraのパスは、特に断らない限り次の表の版である。
短く書いたパスの正式な位置は、`cli.rs`と`eval_sfen/src/main.rs`が`bins/`の下（`bins/nnue_train/src/cli.rs`と`bins/eval_sfen/src/main.rs`）、`layerstack_weights.rs`と`simple_weights.rs`が`crates/nnue-format/src/`、`optimizer.rs`と`init.rs`が`crates/nnue-train/src/`、`progress_kpabs.rs`、`kingrank9.rs`、`effect_bucket.rs`、および`threat.rs`が`crates/shogi-features/src/`、`quickstart`、`*.ja.md`、`dense-qat.md`、および`arch-string.md`が`docs/`（`README.ja.md`は最上位）である。
Stockfishの`nnue_architecture.h`、`nnue_accumulator.h`、および`network.cpp`は`src/nnue/`、やねうら王の`evaluate_nnue.cpp`は`source/eval/nnue/`にある。
tataraは2026年10月22日のコミット`1046cb7`で設計記録`docs/decisions/`を削除したので、記録はその親`b76973c`の版で引く。

| 対象 | 版 | 確認の方法 |
|---|---|---|
| [tatara](https://github.com/SH11235/tatara/tree/875f39dccf3c09061af93337dce7fbd21178dc5b) | `875f39d`（2026年11月2日） | 手元の複製、PR、issue、およびリリースノート |
| [tataraの設計記録](https://github.com/SH11235/tatara/tree/b76973c/docs/decisions) | `b76973c` | `git show 1046cb7^:docs/decisions/...` |
| rshogi | [v1.7.0](https://github.com/SH11235/rshogi/releases/tag/v1.7.0)と[実験のリリース](https://github.com/SH11235/rshogi/releases/tag/nnue-experiments-202607) | `gh`の読み取りだけ |
| bullet-shogi | [リポジトリ](https://github.com/SH11235/bullet-shogi)の`docs/` | `gh`の読み取りだけ。実験記録の`docs/experiments/`は見つからなかった |
| Stockfish | `5c4cef0b`（2026年10月13日、SFNNv18） | 手元の複製で件名と勝敗数を照合し、Eloを再計算した |
| やねうら王 | `c1b80eaa`（2026年9月14日） | 手元の複製 |
| nodchip氏の記事6本 | 2026年1月21日から4月5日 | 取得した本文。URLは付録にある |

[将棋の教師生成と学習ツールの調査](archived/teacher-generation-prior-art.md)は、版`536beb6`のtataraの教師形式、付け直し、損失、および検証を扱っている。
本書はそれらを繰り返さず、対局の記録とそれ以降に変わった点を中心に記す。
たとえば教師のシャッフルに使う窓（メモリへ読み込む区間）は、高速な記憶装置では0.43%から6.41%遅くなるだけだったため、2026年8月の[v0.7.1](https://github.com/SH11235/tatara/releases/tag/v0.7.1)で既定の設定から外れた。

## アーキテクチャ

### 活性化（CReLU、SCReLU、Pairwise）

Pairwiseは、第1層の出力の前半と後半を成分ごとに掛けて次元を半分にする活性化である（`cli.rs` 1383〜1388行、整数の式は`eval_sfen/src/main.rs` 383〜391行）。
整数の式は`clamp(a,0,127) * clamp(b,0,127) >> 7`で値域は0から126であり、tataraの`simple`におけるSCReLUは尺度255と`x²>>9`を使う（`simple_weights.rs` 36〜39行）。

効果の記録は[tataraのv0.1.0](https://github.com/SH11235/tatara/releases/tag/v0.1.0)と[issue #165](https://github.com/SH11235/tatara/issues/165)にある。
入力`halfka-hm-merged`、構成`512x2-8-64`、60 superbatchの3本を比べた結果、PairwiseはSCReLUに+29.5 ±13.2 nElo（H1=+5 nEloのSPRTで採択、2,677局）だった。
ただし、tataraの`simple`ではSCReLUとPairwiseで後段の活性化と第1層の尺度も異なるため、活性化単独の差ではない。
1秒秒読みの総当たりでは、Pairwise、SCReLU、およびCReLUの勝率が53.5%、49.5%、および45.5%であり、1秒あたりの探索局面数は372.0K、361.0K、および359.7Kだった。
総当たりの各組の誤差は±48 nEloあり、統計的に確定しているのはPairwiseとSCReLUのSPRTの差だけである。
また、これは隠れ層2段のネットの結果であり、隠れ層のない直接内積での記録はない。

### SimpleとLayerStack、第1層の幅と後段の次元

tataraの`simple`はbucketなしの`256x2-32-32`の4層であり、`layerstack`は標準で入力73,305、幅1536（約1.1億個の重み、`arch-string.md` 95行）の第1層の後に16と32の層をbucket別に持つ（`cli.rs` 1160〜1234行、1365〜1388行）。
LayerStackのL1は出力の1成分を最終出力へ直接足すskip接続に使い、残りをSCReLUとCReLUの両方に通してL2へ渡す（`layerstack_weights.rs` 5〜20行）。
推論時の第1層の累算値には、Stockfishは`i16`を使う（`nnue_accumulator.h` 44行）。

[rshogiの実験のリリース](https://github.com/SH11235/rshogi/releases/tag/nnue-experiments-202607)では、公開データの約80億局面を2周（160億局面）学んだ条件で、水匠5に対してHalfKPの`256x2-32-32`が固定ノードで−83 ±15 nElo、幅1536のLayerStackが1秒秒読みで+61 ±22 nEloだった。
対局条件が違うので2つの数は直接比べられないが、[公開記事](https://note.com/ramu_shogi_dev/n/ndb0d9f2f2187)によると検証局面での符号一致率は0.68060から0.69854へ上がり、LayerStackは探索速度が水匠5の約0.81倍でも勝ち越した。
一方で幅を増やせば常に強くなるわけではなく、nodchip氏の[2026年4月5日の記事](https://nodchip.hatenablog.com/entry/2026/04/05/000000)では、幅2048は幅1536に−39.99 ±16.97 Elo（8秒＋0.08秒、1,632局）で負け、著者は探索速度の低下を理由に挙げている。
Stockfishは利き特徴を入れた後に第1層を縮めて幅1024としており（`nnue_architecture.h` 45行）、第2層を16から32へ広げた[SFNNv13](https://github.com/official-stockfish/Stockfish/commit/a6d055d7)は短時間で+0.03 Elo（189,184局でSPRT棄却）、長時間で+2.97 Eloだった。
[SFNNv16](https://github.com/official-stockfish/Stockfish/commit/f4bcd404)も短時間で棄却されて長時間で採択されており（[付録](tatara-nnue-transfer/sources.md)）、推論費用の重い変更は短時間の検定で落ちることがある。

### 局面に応じて後段を切り替えるbucket

tataraのbucketは、局面ごとにL1、L2、L3の重みの組を1つ選ぶ（`cli.rs` 1184〜1195行、1221〜1234行）。
`kingrank9`は両者の王の段を3段刻みにした9区分である（`kingrank9.rs` 9〜23行）。
`progresskpabs`は、王の升と駒の組を特徴とするロジスティック回帰で局面が1局のどこまで進んだかを推定し、等分した区間へ振り分ける（`progress_kpabs.rs` 1〜13行）。
回帰の教師は対局内の相対位置なので、学習データは対局順のまま渡す（`progress-bin.ja.md` 18〜25行）。
`progresskpabsq16`は同じ方式を整数で計算し、[PR #428](https://github.com/SH11235/tatara/pull/428)の確認では20,000局面のうち実数版とbucketが違ったのは1局面だった。
やねうら王も同様の進行度の和をキャッシュしている（`evaluate_nnue.cpp` 188〜280行、[コミット`9a0df6a5`](https://github.com/yaneurao/YaneuraOu/commit/9a0df6a5)）。

nodchip氏の[2026年2月4日の記事](https://nodchip.hatenablog.com/entry/2026/02/04/000000)では、幅1536で進行度の8区分は王の位置のbucketに+30.72 ±12.10 Elo（8秒＋0.08秒、3,028局、SPRT）であり、検証損失の差は0.0123と0.0122だけだった。
これは進行度と王の位置の比較であり、bucketの有無の比較ではない。
Stockfishの[SFNNv18](https://github.com/official-stockfish/Stockfish/commit/5c4cef0b)はbucketを8から32へ増やし、駒数とクイーンの有無で選ぶ（`network.cpp` 154〜156行）。
同コミットの入力変更と合わせた効果は長時間で+3.60 Elo（再計算）であり、作者は出力bucketの単独追加が最も有望だったと記している。

### L1とL2、L3のshared項

tataraのL1は、bucket共通の項とbucket別の項の和として学習し、書き出すときに畳み込むので、推論側の形式は変わらない（`layerstack_weights.rs` 13行、38〜39行）。
`--init-l1-shared`はその共通項の初期値を指定し、`--stack-shared-delta`は同じ分解をL2とL3へ広げる（`cli.rs` 803〜806行、1236〜1240行）。
どのbucketの局面でも共通項へ勾配が流れるので、bucketの数だけデータが薄まる問題を和らげる狙いがある（推論）。
[PR #391](https://github.com/SH11235/tatara/pull/391)と[設計記録](https://github.com/SH11235/tatara/blob/b76973c/docs/decisions/2026-07-24-layerstack-shared-delta.md)に対局の記録はなく、効果は測られていない。

### PSQTのshortcut

PSQT（piece-square table）のshortcutは、特徴ごとおよびbucketごとのスカラーを後段の出力に直接足す線形の経路であり、tataraでは`--psqt`で有効にする（`cli.rs` 1273〜1303行）。
`--psqt-init material`は駒価値で初期化する。
tataraの作者は最良のレシピではPSQTを使っていないと記しているが（[PR #303](https://github.com/SH11235/tatara/pull/303)）、比較の数値はない。
Stockfishは[SFNNv17](https://github.com/official-stockfish/Stockfish/commit/a17c0ce2)でPSQTを廃止し、非劣性の検定を短時間で+1.82 Elo、長時間で+1.91 Elo（再計算）で通した。

## 入力特徴

### HalfKP、HalfKA系、および特徴分解

tataraの5種の入力は、王の升と駒の組に王自身を含めるかと、左右の鏡映で王の升を減らすかで分かれる（`README.ja.md` 97〜108行）。
特徴分解（factorizer）は、学習の間だけ王の升によらない仮想の行を足し、書き出しのときに畳み込む技法である（`cli.rs` 816〜848行）。
[v0.1.0](https://github.com/SH11235/tatara/releases/tag/v0.1.0)の1,000局ずつの総当たりでは、上位3種の入力の勝率は50.8%、51.1%、および51.8%で区別できなかった。
特徴分解は[PR #303](https://github.com/SH11235/tatara/pull/303)で既定になり、棋力は+8 ±10 nEloで劣化なし、40 superbatchの時点では+29 Eloと学習が早まった。

### threatとeffect

threatは、ある駒が別の駒に利いている関係を1つの特徴にする（`threat.rs` 3〜15行）。
将棋での次元は216,720であり、tataraは幅1536で12 GBのGPUに収めるために半精度の状態を使っている（[PR #306](https://github.com/SH11235/tatara/pull/306)）。
effect bucketは、各駒の升の被攻撃数と被防御数を0、1、2以上へ切り詰め、基底の特徴番号を4倍または9倍に細分する（`effect_bucket.rs` 82〜88行）。

tataraの[設計記録](https://github.com/SH11235/tatara/blob/b76973c/docs/decisions/2026-06-19-threat-feature-set.md)は、threatが深さ固定では基準を上回り、秒読みでは探索速度の低下で負け越したと記している。
数値の出典とされた`bullet-shogi`の実験記録は公開リポジトリで見つからなかった。
effect bucketは[PR #359](https://github.com/SH11235/tatara/pull/359)が等深さのSPRTを進行中と記すだけで、結果は見つからなかった。
Stockfishの[SFNNv10](https://github.com/official-stockfish/Stockfish/commit/8e5392d7)のthreatは長時間で+3.83 Elo（再計算）、同じコミットの別測定で+13.9 ±1.9 Eloであり、半年の開発を経た結果である。

## 学習

### 最適化器（Ranger、RAdam、lookahead）

RangerはRAdamの更新を6回ごとに低速の重みへ半分戻すlookaheadと組み合わせた最適化器であり、tataraの既定は`β1=0.99`、`k=6`、`α=0.5`である（`optimizer.rs` 96〜129行、`cli.rs` 591〜598行）。
低速の重みの分だけAdamWより状態が1本多い（[設計記録](https://github.com/SH11235/tatara/blob/b76973c/docs/decisions/2026-06-19-threat-feature-set.md)のGPUメモリの節）。
tataraの中でRangerとAdamWを直接比べた記録はない。
[実験のリリース](https://github.com/SH11235/rshogi/releases/tag/nnue-experiments-202607)の同じ構成のtatara（Ranger）対BulletOu（AdamW）は+150 ±15 nEloだが、[公開記事](https://note.com/ramu_shogi_dev/n/ndb0d9f2f2187)自身が特徴分解の掛け方も違うと注記している。
nodchip氏の[2026年1月24日の記事](https://nodchip.hatenablog.com/entry/2026/01/24/000000)はSGD+Momentumで−188.75 ±38.45 Eloだが、学習率0.5と別の学習率スケジュールが混ざっている。

### norm loss

norm lossは、出力ニューロンごとの重みのノルムを1へ緩く引き寄せる正則化である（`cli.rs` 641〜657行、[設計記録](https://github.com/SH11235/tatara/blob/b76973c/docs/decisions/2026-06-02-norm-loss.md)）。
[PR #284](https://github.com/SH11235/tatara/pull/284)の棋力検証の項目は未実施のままであり、[issue #283](https://github.com/SH11235/tatara/issues/283)にも対局結果はない。

### 損失の形（WRM、pow_exp、weight boost）

WRM（win-rate model）は、教師とネットの出力を勝率へ換算してその二乗誤差を最小にする損失である（`cli.rs` 535〜541行、`wrm-loss-tuning.ja.md` 15〜33行）。
`--loss-pow-exp`、`--loss-qp-asymmetry`、および`--loss-weight-boost-w1`は誤差のべき乗、過大評価への罰、および決着寄りの局面の重みを変える（同69〜87行）。
tataraの一般化の項目には対局結果がなく、[PR #277](https://github.com/SH11235/tatara/pull/277)はSPRTが要ると記すだけである。
既定のオフセットと尺度はチェス向けで、tataraの`simple`の例はオフセット0で素のシグモイドへ退化させている（`quickstart` 36〜45行）。
対局の記録として最も近いのはnodchip氏の[2026年1月29日の記事](https://nodchip.hatenablog.com/entry/2026/01/29/000000)で、交差エントロピー型の勝率モデルは二乗誤差型に−56.52 ±19.45 Elo（1,172局）であり、著者は理由を不明としている。

### WDL（対局結果）を混ぜる比率のスケジュール

tataraの`--wdl`はWDL（win、draw、loss、すなわち対局結果）を教師へ混ぜる比率であり、線形の変化`--start-wdl`と`--end-wdl`、および余弦の周期`--wdl-cycle-delta`を選べる（`training-schedule.ja.md` 52〜115行、`cli.rs` 343〜391行）。
`--wdl-ignore-draws`は引き分けの行に探索値だけを使わせ、`--validation-wdl`は検証側の比率を固定する。
tataraの中に効果の比較はなく、公開の標準レシピは対局結果を1/3混ぜ（[公開記事](https://note.com/ramu_shogi_dev/n/ndb0d9f2f2187)）、nodchip氏の2026年2月の記事は探索値だけで学んでいる。

### 学習率のスケジュールと初期値

tataraの学習率は既定が`8.75e-4`で1 superbatchごとに0.992倍であり、一定、線形、余弦、および1周期の形も選べる（`cli.rs` 269〜341行）。
第1層の初期値は既定が`uniform:fanin`（半値幅√(1/入力次元)）である（`cli.rs` 782〜797行、`init.rs` 32〜34行）。
第1層の初期値は[PR #363](https://github.com/SH11235/tatara/pull/363)に記録があり、半値幅0.01から0.0037への変更で+31.17 ±13.79 nElo（400 superbatch、1,220ペア、H1採択）だった。
同じPRは、L1からL3の初期値の変更は+5.86 ±12.43 nEloで未決着と記す。
学習率の減衰率は[PR #275](https://github.com/SH11235/tatara/pull/275)に見積もりがあるだけで、測られていない。

### 非線形の経路の倍率（FV_SCALE）

tataraのFV_SCALEは、ネットの出力をセンチポーンの評価値へ換算する係数である。
READMEは、学習の尺度から導いた値は対局での最適値とは限らないので、対局で測って焼き込むよう記しており（`README.ja.md` 73〜74行）、`net_fv_scale`が重みを変えずにこの値を書き換える。
tataraの範囲に測定の結果はなく、rshogiの[PR #1028](https://github.com/SH11235/rshogi/pull/1028)と[#1029](https://github.com/SH11235/rshogi/pull/1029)はネットの出力重みなどをSPSAで調整するツールを持つが、結果の数値はない。

### 教師のリスコア

tataraの`--rescore-input`は、学習済みのネットの静的評価で全局面の値を付け直し、行が対応する別ファイルへ書く（`cli.rs` 453〜479行、[PR #411](https://github.com/SH11235/tatara/pull/411)）。
tataraに効果の記録はなく、PR #411は自分より強い大きなネットで付け直すStockfishの方式を目的に挙げている。

### 重複の除去と静止探索の末端への置換

[実験のリリース](https://github.com/SH11235/rshogi/releases/tag/nnue-experiments-202607)は、tataraの学習器と同じレシピで教師の加工だけを変えた6本を比べている。
重複の除去（dedup）は完全に同じ局面を除き、静止探索の置換（qsearch）は各局面を静止探索の末端へ置き換えて元の探索値を保つ。
固定300kノードの約2,000局で、HalfKPのdedupは+29 ±15 nElo、qsearchは+111 ±15 nEloであり、幅1536のLayerStackではそれぞれ−2 ±15 nEloと−5 ±15 nEloだった。
qsearchは2つの構造でともに検証局面の符号一致率を下げている。

### チェックポイントの平均

`ckpt_average`は、複数の学習チェックポイントの重みを一様または指数移動平均（EMA）で平均して書き出すCPUツールである（[PR #431](https://github.com/SH11235/tatara/pull/431)）。
確率的勾配平均（SWA）は[issue #268](https://github.com/SH11235/tatara/issues/268)で未実装のまま研究扱いであり、いずれも棋力への効果は測られていない。

### 量子化の扱いとdense QAT

tataraの`--qat dense`は、既存のチェックポイントからの追加学習で、L1からL3の順伝播を整数で行い、丸めの勾配を素通しする部分的な量子化考慮学習である（`dense-qat.md` 30〜51行）。
これとは別に、tataraは実数の順伝播の中でPairwiseの出力へ`127/128`を掛け、整数推論の`>> 7`と目盛りを揃えている（`layerstack_weights.rs` 10行）。
dense QATの棋力は測られていない（`dense-qat.md` 56〜57行、[PR #413](https://github.com/SH11235/tatara/pull/413)）。

### held-out検証

tataraの公開の標準実験は、学習データとは別の出所であるfloodgateの強豪対局856,923局面で符号一致率を測っている（[実験のリリース](https://github.com/SH11235/rshogi/releases/tag/nnue-experiments-202607)）。
同リリース自身が、実験の範囲では符号一致率の高低が棋力と一致していないと注記している。

## ライセンス

tatara、bullet-shogi、bullet、およびBulletOuはMITライセンスである。
rshogi、Stockfish、やねうら王、およびnnue-pytorchはGPL-3.0ライセンスである。
本書は第三者のコードと文章を長く引用せず、式と手順の要旨にとどめている。

## 未確認の事項

- nnue-lab（<https://nnue-lab.sh11235.com/t/sh11235>）の実験ページはJavaScriptで描画されるため、公開APIで取得できた数値以外の学習曲線や掃引の有無は確認していない。
- bullet-shogiの`docs/experiments/`は公開リポジトリで見つからず、threatが深さ固定で勝って秒読みで負けたという記述の数値を確認できなかった。
- effect bucketの等深さSPRTの結果は見つからなかった。
- PairwiseのSPRTの時間条件と教師の規模は、リリースノートとissueに書かれていない。総当たりは1秒秒読みである。
- tataraの主流レシピでの進行度bucketと`kingrank9`の直接比較は見つからず、nodchip氏の記事は別の学習器（nnue-pytorchの派生）の結果である。
- 公開教師約80億局面の独立な対局数は確認していない。
