# nnue-teacher-without-adjudication-pilot-hachu

## 目的

[3処理を外した教師の設計書](../../plans/archived/nnue-teacher-without-adjudication.md)のフェーズ0として、判定のエンジンに対照のネット（世代反復の第3世代のネット）を与えて外部の中将棋エンジンHaChuと120の開始手順で対局させ、判定のエンジンが異常なく指せること、対照のネットが先後とも適格になる開始手順の割合、および開始手順ごとの寄せの手数のばらつきを確かめる。
本測定は予備の測定であり、結果はフェーズ5の比較に使わない。

寄せの手数は、HaChuとの1局で、駒得差が初めて+1,500以上になった局面から、HaChuの投了までの手数である。
駒得差は、HaChuの駒価値を歩兵1枚＝100へ換算して数えた盤上の駒価値の差（王駒を除く）であり、minaseから見た符号で、開始手順の終了時を0とする。
開始手順は、対局の初めに乱数で選んで指す着手列であり、対局ハーネス（`minase match run`）は同じ開始手順で先後を入れ替えた2局を1ペアとして指す。
開始手順が適格であるとは、その開始手順の2局がどちらもHaChuの投了によるminaseの勝ちで、2局とも駒得差+1,500に達したことをいう。
これらの定義は設計書と[調査報告](../../audits/mating-speed-against-hachu-2026-11-25.md)に従う。

## コマンドライン

```console
data/worktrees/nnue-teacher-without-adjudication/target/release/minase match run \
  --run-dir data/matches/nnue-teacher-without-adjudication-pilot-hachu --seed 20263126 \
  --baseline "cecp:../hachu-debian/hachu" --rules L1,L3,P0,P5,P6,R2,E1,E2 --max-ply 1900 \
  --each time=10000+1000 --concurrency 5 \
  --candidate commit:cd3e2b5c1b55cf34db33cb52ff025d1e3f86afe6 \
  --candidate-option EvalFile=/mnt/synology_nas/minase/nnue/nets/cbbccf6f5ee7097fd890086d2cf4bca72ed969da28353cb0c4a2f4d781acc244.bin \
  elo --pairs 120
```

`--each time=10000+1000`は、両側に持ち時間10,000ミリ秒と1手ごとの加算1,000ミリ秒を与える指定であり、`--max-ply 1900`は1局の手数の上限である。
`elo --pairs 120`は、逐次検定で止めずに120ペアを指し切る指定である。
コマンドはリポジトリのルートディレクトリで実行した。
対局ハーネスは、本書のブランチ`nnue-teacher-without-adjudication`の作業ツリー（コミット`d292b6955bb92646f5dd6196cd4f5fb3b60a2322`、minase 3.2.0）でビルドしたもので、実行ファイルのSHA-256は`808834b73d3138d34af0170cc53cbedbd821809404c9ab218bcc9decb521dfaa`である。

集計は、付随ディレクトリの[`mating.py`](nnue-teacher-without-adjudication-pilot-hachu/mating.py)で行い、出力を同じディレクトリの[`pilot.json`](nnue-teacher-without-adjudication-pilot-hachu/pilot.json)に置いた。
スクリプトは、駒得差を数えるために各局の着手を初期局面から再生して盤面を得る。
この再生には、調査報告と同じくminase 3.1.0の実行ファイルとminase 3.1.0の標準のネットを使った。

```console
D=docs/measurements/nnue-teacher-without-adjudication/nnue-teacher-without-adjudication-pilot-hachu
python3 $D/mating.py pilot \
  --replay target/match-cache/532b6e34c99eed1789ddca4d06eb1f09ecce2b55/minase \
  --net /mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin \
  data/matches/nnue-teacher-without-adjudication-pilot-hachu > $D/pilot.json
```

## エンジン

対局ハーネスの候補（`--candidate`）には判定のエンジンを指定した。
判定のエンジンのコミット`cd3e2b5c1b55cf34db33cb52ff025d1e3f86afe6`は、世代反復が教師の生成と判定に使った反復のコミット`f2eb705febe317229addc561ff8a0838c545e2eb`に、探索スレッドのスタックを8 MiBにする修正`b74f11c45e7ba6cb43062014c4c34508398bf6a7`だけを`git cherry-pick -x`で移したものであり、Gitの参照`refs/nnue-teacher-without-adjudication/judge`が指す。
この修正は、深く延長した探索でスタックが足りずにエンジンが異常終了することを防ぐ。
移した差分は`crates/minase/src/search/alphabeta/team.rs`だけであり、差分の内容から求める`git patch-id --stable`の値は元の修正と一致した。
対局ハーネスがこのコミットからビルドした実行ファイルのSHA-256は`3b89c7c3cb79433ab19d7f0f3fc3b06aa3f9e74112aed5b76eaf25438d91aaf4`である。
評価関数のネットは対照のネット（第3世代のネット、構造記述の名前はP型）であり、実行ディレクトリ`data/matches/nnue-teacher-without-adjudication-pilot-hachu`の`manifest.json`に記録された`network_sha256`は`cbbccf6f5ee7097fd890086d2cf4bca72ed969da28353cb0c4a2f4d781acc244`である。

判定のエンジンのコミットでは、`cargo build --release`、`cargo fmt --all --check`、および`cargo test --workspace`（1,983件が成功、失敗0件、`#[ignore]`による除外30件）が通った。
`cargo clippy --workspace --all-targets -- -D warnings`は、作業機のrustc 1.100.0では、cherry-pickで変えていない3つのファイル（`crates/minase-core/src/board/bitboard.rs`の2か所、`crates/minase/src/bin/minase/selfplay_gen/output.rs`、`crates/minase/src/bin/minase/zero_selfplay/mod.rs`）でlintの違反4件を報告して失敗する。
判定のエンジンは反復のコミットにスタックの修正だけを加えた構成に保つので、これらの違反は直していない。

対局ハーネスの基準（`--baseline`）にはHaChu（`../hachu-debian/hachu`、SHA-256は`10db1299f95626fe58875b1c24a1cee6acce0eee5fb42ed8b17ce1373a9dcbdf`、ソースのコミット`822d5121`）を指定し、チェスエンジンの通信規約CECPで接続した。
規則は、HaChuの既定設定に合わせた規則コードL1、L3、P0、P5、P6、R2、E1、E2（各規則コードの定義は[競技規則](../../rules/chu-shogi.md)にある）である。

## 環境

測定は2026年12月4日に、作業機（Intel Core Ultra 7 265KF、物理20コア、論理20コア）で行った。
minaseの探索のワーカー数は1、置換表の容量の指定（`manifest.json`の`hash_mb`）は両側とも256 MBであり、同時対局数は5である。
持ち時間は10秒、1手ごとの加算は1秒である。
作業機では、常駐するlishogiのBotとminase-guiのコンテナも動いていた。
調査報告の対局では3つの版の対局を同時対局数5ずつ並行して動かしたが、本測定では本測定の対局だけを動かした。

## 結果

### 対局の結果

120ペアがすべて有効で、手数の上限で破棄したペアはない。
ペンタノミアル度数は、候補から見たペアの得点が0、0.5、1、1.5、2点だったペアの数を順に並べたもので、[0, 0, 0, 0, 120]だった。
240局すべてがHaChuの投了によるminaseの勝ちである。
全勝なのでEloは推定できない。
minaseとHaChuの不正着手、クラッシュ、応答タイムアウト、時間切れ（`time_forfeits`）、および拒否着手（`rejected_moves`）は、いずれも0件である。
両対局者のすべての手のうち、1手の思考時間の最大は13.2秒だった。
累計実行時間（`summary.json`の`active_wall_time_ns`による壁時計の時間）は7,727秒である。

### 適格と寄せの手数

適格な開始手順は120のうち119（99.2%）だった。
適格でない1つはペア94であり、minaseが後手の局で、minaseは駒得差+1,500に達しないまま、開始手順の後142手でHaChuの投了により勝った。
駒得差+1,500に達した局は240局のうち239局（99.6%）である。

表の手数はいずれも開始手順の後の手数である。
下の4行は、適格な119の開始手順のそれぞれで先手の局と後手の局の寄せの手数を平均した値（先後平均）についての値である。

| 指標 | 値（手） |
|---|---:|
| 1局の手数の中央値（240局） | 203.5 |
| 駒得差+1,500に達するまでの手数の中央値（239局） | 58 |
| 寄せの手数の中央値（239局） | 148 |
| 寄せの手数の標準偏差（239局） | 62.8 |
| 先後平均の平均 | 149.0 |
| 先後平均の中央値 | 149.0 |
| 先後平均の標準偏差 | 44.5 |
| 先後平均の最小と最大 | 34.0と285.0 |

先後平均の標準偏差44.5手は、1局の標準偏差62.8手を√2で割った44.4手とほぼ等しく、同じ開始手順の先手の局と後手の局の寄せの手数がほとんど相関していないことを示す。
調査報告で測ったminaseのv3.0.1fixとv3.1.0では、寄せの手数の中央値が140手と131手であり、本測定の148手は同じ程度である。
ただし、開始手順、エンジンのコミット、および機械の負荷が違うので、この比較は目安にとどまる。

### 検出力の見積り

設計書は、候補のネットと対照のネットの寄せの手数の20手の差を、両側5%の有意水準（z＝1.96）と80%の検出力（z＝0.84）で検出するのに必要な適格な開始手順の数を、開始手順ごとの差の標準偏差σから（(1.96＋0.84)×σ÷20）²で求めている。
候補のネットの先後平均のばらつきが対照と同じ44.5手で、同じ開始手順での2つのネットの手数が相関しないと仮定すると、σは√(44.5²＋44.5²)＝√2×44.5≒63手であり、必要な開始手順の数は78になる。
この仮定は見込みであり、フェーズ5の対局では実際の差の標準偏差を求める。

### 集計スクリプトの照合

新しく作った集計スクリプト`mating.py`が調査報告と同じ基準で集計すること、および本測定の開始手順が調査報告と重ならないことを、次のとおり確かめた。

`mating.py games`で調査報告の3つの実行ディレクトリを集計し直すと、出力は調査報告の`games.json`と完全に一致した。

```console
python3 $D/mating.py games --replay <minase 3.1.0の実行ファイル> --net <minase 3.1.0の標準のネット> \
  v2.6.0=data/matches/diag-mating-v260-hachu v3.0.1fix=data/matches/diag-mating-v301fix-hachu \
  v3.1.0=data/matches/diag-mating-v310-hachu
```

`mating.py paired`で調査報告の版の対を比べると、20の開始手順のすべてで両方の版が適格であり、開始手順ごとの差の標準偏差σは、v2.6.0とv3.0.1fixで60.5手、v2.6.0とv3.1.0で57.5手、v3.0.1fixとv3.1.0で73.3手だった。
この値は、設計書が調査報告の記録から求めた57.5〜73.3手と一致する。
設計書の規則では適格な開始手順が30未満なら判定しないので、`paired`は3つの対のいずれについても判定しない（`not_judged`）と出力した。

`mating.py openings`で照合すると、本測定の120の開始手順と、調査報告の20の開始手順（基本シード20261125）の間に、着手列の重なりはなかった。

## 結論

判定のエンジンは、対照のネットでHaChuと240局を異常なく指し、すべて勝った。対照のネットは120の開始手順のうち119で先後とも適格であり、開始手順ごとの先後平均の寄せの手数の標準偏差は44.5手だった。
