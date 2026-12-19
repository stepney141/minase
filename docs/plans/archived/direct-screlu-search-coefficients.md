# 旧系列の評価関数でv2.6.0の探索係数を使う効果を測る

## 先に読む要約

中将棋エンジンminaseは、何手先まで読めるかに加え、どの手を深く読むかでも強さが変わる。
指し手の候補を調べる探索では、後回しにした手を浅く読む手法（late move reductions、以下LMR）を使う。
どれだけ浅く読むか、どの手を省くかといった判断には、探索用の係数が関わる。
現行の係数は[第3世代の評価関数に合わせて調整した](../../measurements/adhoc/nnue-gen3-search-retune.md)。
一方、[評価関数の比較](direct-screlu-evaluation.md)を経て、今回の実験ブランチの通常対局には旧系列の評価関数を補正したもの（以下、補正版）を採用した。
そこで評価関数を補正版に固定し、補正した当時の探索係数（v2.6.0と同じ値）に戻すと今より強くなるかを調べる。
v2.6.0と値が異なる探索係数83項目をまとめて変更し、持ち時間の配分に使う係数と探索の計算式は変えない。
変更前後で先後を入れ替えて対局し、短時間の対局で選別を通過した場合に限り、持ち時間を延ばして優位かどうかを検定する。
長時間の対局で優位と判定され、対局の異常がない場合だけ、変更を採用する。

## 状態

本書は完了時点で凍結した記録であり、以後の変更を反映しない。現行の仕様はコードのコメントに、設計判断は[docs/adr/](../../adr/README.md)にある。

2026年12月14日に起案して同日に着手し、2026年12月15日に完了した（採用）。
探索と自己対局生成のテストを、係数の既定値に依存しないよう改めた。
[事前対局](../../measurements/direct-screlu-search-coefficients/direct-screlu-search-coefficients-smoke.md)で異常がないことを確かめ、[短時間での選別](../../measurements/direct-screlu-search-coefficients/direct-screlu-search-coefficients-stc.md)を通過した候補を、短時間の選別とは別の開始手順で[長時間の対局](../../measurements/direct-screlu-search-coefficients/direct-screlu-search-coefficients-ltc.md)にかけた。
検定で変更後の版の優位が認められたため、[探索係数83項目をv2.6.0の値に戻した設定を既定値として採用した](../../adr/use-the-v260-search-coefficients-with-the-corrected-direct-network.md)。
時間配分の係数は変更していない。

## 目的

同じ評価関数を使う2つのエンジンで探索係数だけを変え、対局成績が改善するかを調べる。
対象は、[旧系列の2候補](../../measurements/direct-screlu-evaluation/direct-screlu-evaluation-compatibility.md)のうち補正版の重みを選んだ状態の通常対局である。
重みの選別時には両候補とも現行の探索係数を使ったので、ここで得た結論をもう一方の重みに広げることはできない。

v2.6.0は、2026年10月23日に[対局で調整した係数](../../measurements/time-instability-scaling/time-instability-scaling.md)を反映したコミット`1930dcb2`と、探索係数も内蔵の重みも同じだった。
当時は[短時間対局で優位](../../measurements/time-instability-scaling/time-instability-scaling-stc.md)と判定されたが、長時間対局での判定は行わなかった。
今回の補正版は、v2.6.0の後に[別の初期値から学習した評価関数](../../measurements/nnue-material-linear-init/nnue-material-linear-init-noninferiority-ltc.md)で、駒の位置に応じて序中盤に与える点数を[自己対局の勝敗に合うように補正した](../../measurements/adhoc/direct-screlu-correction-and-piece-removal.md)ものである。
この補正版が[長時間の対局で選ばれたとき](../../measurements/nnue-outcome-regression/nnue-outcome-regression-ltc.md)のコミット`da460a24`にも、v2.6.0と同じ探索係数が入っていた。
ただし、当時の対局は`L0,P0,R1,E0`の規則で評価関数だけを変えたため、係数の効果は分からない。
[規則コード](../../rules/chu-shogi.md#第10章ローカルルール)の`L`は獅子、`P`は成り、`R`は反復、`E`は終局の扱いを表す。
後に第3世代の重みで調整し直したときは、探索と時間管理の計100項目が変わり、[長時間対局](../../measurements/adhoc/nnue-gen3-search-retune-ltc.md)で調整した側の得点率は0.615だった。
その成績は第3世代と100項目の変更との組合せについてのもので、今回の83項目を旧系列の重みに合わせて戻す効果は分からない。

[12局面で探索局面数を各40万に制限した診断](../../measurements/adhoc/direct-screlu-parameter-groups.md)では、係数83項目をv2.6.0の値に戻すと、補正版の重みで探索の深さが平均1.92手増えた。
後述する4群の係数を入れ替える順序を24通りすべて考え、各群を入れ替えたときの深さの差を平均すると、LMRによる増加が1.44手と最も大きかった。
さらに、[自己対局から取った64局面](../../measurements/adhoc/direct-screlu-search-profile.md)を深さ14まで読むのに要した総探索局面数は42.32%減り、26局面で最善手が変わった。
深く読めても重要な手を浅く切り上げている可能性があるので、採否は勝敗から決める。

## 適用範囲

最善の応手を双方が選ぶとして指し手を読むとき、結論に関係のない枝を省く方法をαβ探索という。
通常対局のαβ探索を対象に、本体では[探索の係数表](../../../crates/minase/src/search/params.rs)の既定値だけを変更する。
探索の計算式、学習済みの重み、評価値の換算、手を指すために与えられた時間の配分方法、通信の処理は変えない。
今回の対局で係数の再調整や学習を行わず、別の手法も追加しない。
テストでは、LMRを適用するかの判定を係数の既定値とは独立に検査できるようにする。
採用とは、この実験ブランチの対局で使う探索係数を変更することである。
`master`へのマージ、外部への公開、対局サービスへの配備は含めない。

## 依存関係

[旧系列の評価関数を比べた計画](direct-screlu-evaluation.md)を完了したコミット`2d33c8bf0313f8ee6bf25b7a1d3de3ad939d3623`は、この実験ブランチに取り込んである。
候補と基準の両方に、[評価関数の手引き](../../guides/evaluation-nnue.md#探索の測定に使う標準のネット)に従い、同じファイル（補正版の重み）を指定する。
重みファイル全体のSHA-256は`d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451`である。
重みのファイルは実行時に読み込むので、対局の記録にある両者のSHA-256を確認する。

## 設計判断

### v2.6.0の探索係数を1組として比べる

[評価関数の採否は探索係数を固定して決める](../../adr/judge-evaluation-candidates-without-retuning-search-coefficients.md)。
この判断に従って重みの選別を先に済ませ、今回の対局では両者が同じ重みを使う。
重みと係数を同時に変えると、どちらが成績差を生んだかを識別できない。

LMRだけを戻す案と、探索の開始局面（根）で初めに読む評価値の範囲（aspiration window）を決める3項目を現行のままにして残る80項目を戻す案も検討した。
LMR以外にも最善手を変える係数がある。
また、[80項目だけを戻すときの探索量](../../measurements/adhoc/direct-screlu-search-profile.md)が少なくても、83項目を戻した設定や現行の設定より強いとは限らない。
v2.6.0が実際に使った探索係数全体を比較対象に絞る。
[測定後に一部の係数を選び直さない](../../adr/adopt-spsa-values-only-through-the-staged-gate.md)。
時間管理の18項目のうち既定値が異なる17項目も戻すと、探索に割り当てる時間を直接変えてしまうので含めない。
現行の探索と時間管理の係数は一緒に調整されており、両者には相互作用があり得る。
例えば、次の深さの探索を始めるかどうかに関わる[時間の見積もり](../../../crates/minase/src/search/alphabeta/time.rs)は、`IterationRatio`をv2.6.0の152に戻さず現行の190とする。
今回検定するのは83項目と現行の時間管理の組み合わせだけである。
採否から、時間管理も含めた100項目を戻す効果や、枝刈りの手法自体の有効性は判断できない。
[枝刈りの手法を捨てる前の再調整](../../lessons/retune-rejected-pruning-before-discarding.md)は、手法を残して既定値だけを比べる今回は行わない。

### 先行実装の係数は移植しない

やねうら王とStockfishでは、探索の深さや局面の評価が改善しているかどうかに応じて、読んでも評価が届きそうにない手を省く枝刈りの余裕幅を変えている。
Fairy-Stockfishでは競技の規則を、HaChuでは王手への対応の要否を、枝刈りや後の手を浅く読む判断に使う。
係数は探索の計算式や評価値の尺度に依存するので、他のエンジンから数値を借りず、minaseが実際に使った値を試す。

### 対局の進行とエンジンの起動条件を分ける

対局ツールのcutechess-cliとfastchessはエンジンごとの起動条件と対局の進行を分けている。
minaseでも[別々のコミットを独立したプロセスで起動する方法](../../guides/sprt.md#原則)を使い、対局実行器に候補を選ぶ処理は加えない。

## 既定値の置き換え

v2.6.0のコミット`bac8e2c9367107d47d8cb3c71ae6757044d0ddc8`の`crates/minase/src/search/alphabeta/params.rs`と、現行の`crates/minase/src/search/params.rs`で、係数を名前で対応付ける。
[既定値のリテラルだけを書き換える方針](../../adr/apply-spsa-results-by-rewriting-default-literals.md)に従い、全104項目の名前、順序、読み出す関数、許容範囲は保つ。
`LmrDivisor`から`QsearchMoveLimit`までの85項目のうち、値が等しい`LmrMoveCount`と`CorrectionMaterialWeight`を除いた83項目だけを書き換える。
`ExpectedPlies`以降に並ぶ時間管理の18項目と、別の評価方式である因子分解機（factorization machine）の補正に掛ける倍率`FmScale`の値は変えない。

| 変更する処理 | 係数表の範囲 | 変更数 |
|---|---|---:|
| 後回しにした手を浅く読むLMR | `LmrDivisor`〜`LmrShallowerMargin` | 27 |
| 枝刈りと根の探索 | `ContinuationPruning`〜`NullMoveFailHighBonus` | 30 |
| 手の順序付けと静的評価の補正（correction history） | `HistoryBonusSlope`〜`CorrectionFailLowBonus` | 23 |
| 末端で駒の取り合いなどを読む静止探索 | `DeltaMargin`〜`QsearchMoveLimit` | 3 |

## 実装フェーズ

1. LMRの適用条件を係数の既定値に依存せず検査できるようにし、テストだけの変更をコミットする。
2. 自己対局の残り時間を使ってすでに行った確認を踏まえ、候補の既定値を変更する。
   [検査](#検証)を通し、測定用のコミットを作る。
3. 事前対局で異常がないことを確認してから短時間で選別し、通過した場合に長時間で判定する。採否、対局の異常の有無、時間の使い方、および測定結果を記録する。

## 検証

### 対局中の残り時間で探索の変化を確かめる

[対局の持ち時間を与えた事前の診断](../../measurements/adhoc/direct-screlu-search-activation.md)では、短時間の設定で12局面中8局面、長時間の設定で12局面中6局面の最善手が変わった。
ただし、規則は`L1,P0,P3,R1,E1,E2`で、今回の対局で使う`lishogi`と獅子や終局の扱いが異なる。
また、両者に対局開始時の持ち時間を与えた。
そこで[実際の測定条件で候補が働くか](../../lessons/measure-feature-activation-before-sprt.md)を確かめるため、規則を`lishogi`にし、[短時間](../../measurements/direct-screlu-evaluation/direct-screlu-evaluation-corrected-stc.md)と[長時間](../../measurements/direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md)の対局から局面と残り時間を取り出した。
結果を見て局面を選ばないよう、各測定の先頭から8ペアを取り、両局を使った。
開始手順を除いて補正版の側だけで手数を数え、対局の早い時点と進んだ時点を比べるため、35手目と101手目の直前を取った。
対局の条件は短時間が10秒に1手0.1秒加算、長時間が60秒に1手0.2秒加算である。
8ペアの各2局から2局面ずつ取ったので、持ち時間ごとに32局面となる。
ペア数と手数は発動を確かめるために便宜上選んだもので、対局全体で手が変わる頻度を推定するための標本ではない。
実行ごとの時間のばらつきと係数の効果を区別するため、同じ局面と残り時間を与えて各条件を2回ずつ試した。
棋譜から局面を再現したため、実戦でそれ以前の手を読んだときの探索結果は引き継いでいない。

[この追加の比較](../../measurements/adhoc/direct-screlu-recorded-clocks.md)では短時間と長時間の各32局面すべてで、係数を変えると深さ1から評価値が変わった。
深さ1で探索局面数も変わったのは、短時間では17局面、長時間では21局面だった。
最終的な最善手が変わったのは短時間で14局面、長時間で13局面だった。
同じ係数で2回試したときは、深さ1の評価値と探索局面数、最終的な最善手がすべて一致した。
両方の持ち時間で探索に違いが出ることを確認したので、実装に進める。

### LMRの適用条件を係数とは独立に検査する

[LMRの適用条件](../../adr/reduce-all-later-moves-and-root-moves-by-lmr-with-stat-score-and-correction.md)は、残り深さが2手以上で、先頭の手ではないことである。
手の種類を理由に除外しない。
適用の結果としてどれだけ浅く読むかはその場の情報と係数によって変わり、深さが変わらないこともある。

[既存のテスト](../../../crates/minase/src/search/alphabeta/tests/pruning.rs)の`lmr_excludes_the_first_move_but_applies_to_later_move_kinds`は、置換表に記録された手も既定値で必ず浅く読むものと仮定している。
このテストの条件では、残り深さ8手で11番目に調べる置換表の手を、現行の係数では1手浅く読む。
候補の係数では減深量の絶対値が1手に満たず、端数を0に向けて丸めると深さが変わらない。
[方策の式や係数を期待値にしない原則](../../guides/testing-minase-rules.md)に従い、残り深さが1手と2手、先頭の手と2番目の手という境界は、適用判定の関数に直接渡して検査する。
捕獲手、履歴の良い手、置換表の手については、子の深さの下限が影響しないよう残り深さを8手とする。
減深できるように係数と表から読み出す値を固定し、手の種類だけを理由に減深が取り消されないことを調べる。
境界をずらすか対象の手を除く誤りを一時的に入れ、テストが検出することも確かめる。
この変更で対局時の探索は変えない。

### 実装した値と探索結果を照合する

探索の85項目の既定値がv2.6.0の値に一致し、残り19項目の既定値と全104項目の許容範囲が変更直前と一致することを確認する。
変更前後の差分が係数表の対象83項目の既定値だけであることも確かめる。
設定した係数が各処理に渡ることと、計算式の契約は既存のテストで確かめる。
採否に応じて変わる係数表の複製をテストに埋め込まない。
[マージ前の検査](../../guides/testing-minase-rules.md#マージ前の検査)を通し、係数を外から指定できる調整用の`tuning`機能を有効にしてもライブラリのテストを通す。

[12局面の比較](../../measurements/adhoc/direct-screlu-search-activation.md)のうち上限を40万局面にした条件で、候補の通常ビルドと、基準のコミットの`tuning`ビルドに同じ83項目を指定した場合を比べる。
LMRの表は初回の使用時に決まるため、構成と局面ごとに新しいプロセスを使い、探索前に係数をすべて指定する。
実行ごとに変動する経過時間と探索速度は照合から外す。
完了した各反復の深さ、探索局面数、評価値、最善応手列と、最後に返す指し手が一致することを求める。
設定どおりに計算したことの照合に限り、探索の深さや局面数で棋力を判定しない。

### 同じ評価関数で対局する

[棋力測定の手引き](../../guides/sprt.md)に従い、候補は既定値を変更したコミット、基準はその直前のコミットで、両方とも通常のリリースビルドを使う。
規則は`lishogi`、各エンジンは1スレッドで、探索結果を保存する置換表は256 MiB、先読みは使わない。
物理20コアの作業機で常駐の対局プログラムに余力を残すため、先の評価関数の測定と同じく同時に10局を進める。
1ペアの2局は順に指すので、同時に進めるペア数は最大10である。

開始手順をそろえて先後を入れ替えた2局を1ペアとする。
[対局実行器の既定値](../../../crates/minase/src/bin/minase/match_runner/cli.rs)どおり4,096手を上限とし、手数上限で打ち切った対局を含むペアを破棄する。
残る有効ペアで、候補の勝ちを1点、引き分けを0.5点、負けを0点とし、合計得点が0、0.5、1、1.5、2の各ペア数をペア番号順に更新する。
対局の得点率から換算する棋力の差をEloで表し、正の値は候補が強いことを示す。
[一般化逐次確率比検定（GSPRT）](../../adr/judge-adoption-by-pentanomial-gsprt.md)では、ペアが増えるごとにどちらの仮説をより強く支持するかを調べる。
[標準の仮説](../../adr/archive/set-gsprt-h1-to-10-elo.md)に従い、差が0 Eloの場合を帰無仮説`H0`、+10 Eloの場合を対立仮説`H1`とする。
両方向の名目の誤り率は個々の検定でそれぞれ0.05とする。
対数尤度比が上側の境界に達すれば`H1`、下側の境界に達すれば`H0`とする。
境界はそれぞれ自然対数で $\ln 19$ と $-\ln 19$ である。

| 測定 | 持ち時間 | 1手の加算 | 開始手順のシード | 測定名 |
|---|---:|---:|---:|---|
| 事前対局 | 10秒 | 0.1秒 | 6,813,009,000,000 | `direct-screlu-search-coefficients-smoke` |
| 短時間の選別（short time control、STC） | 10秒 | 0.1秒 | 6,813,011,000,000 | `direct-screlu-search-coefficients-stc` |
| 長時間の判定（long time control、LTC） | 60秒 | 0.2秒 | 6,813,012,000,000 | `direct-screlu-search-coefficients-ltc` |

まず[係数を変更した後の事前対局](../../guides/spsa.md#7-値の採否を判定する)に倣い、同時に進める10ペアの2回分にあたる20ペアを`elo --pairs 20`で指す。
時間切れ、エンジン異常、拒否着手がいずれも0件であることを確かめ、時間の使い方を記録してからSTCに進む。
この局数だけでまれな異常は否定できない。
事前対局の勝敗はSTC、LTCのいずれにも合算しない。

[短時間での選別と長時間での判定の規定](../../adr/screen-at-stc-and-decide-at-ltc.md)に従い、STCで`H1`となるか、上限の3,000ペアまで未決で対数尤度比が0以上ならLTCに進める。
STCで`H0`となるか、上限の3,000ペアまで未決で、かつ対数尤度比が負なら不採用とする。
LTCは対局実行器の既定値である上限100,000ペアで始め、未決なら同じ対局列を判定まで延長する。
STCとLTCの勝敗は合算しない。
`H0`は+10 Eloの改善を支持しないという判定であり、互角の証明ではない。
エンジン異常、時間切れ、または対局実行器が合法とした相手の指し手の拒否があれば、測定を止めて原因を調べる。
シードを変えてやり直さず、[異常時の裁定](../../guides/sprt.md#異常時の裁定)に従う。
測定機側の要因による時間切れが疑われる場合は、発生時の記録と当該ペアを除いた対数尤度比を調べる。
本計画だけで例外を認めることはせず、例外の適用には別途プロジェクトの決定を要する。

時間管理の係数が同じでも、最善手の変化などに応じて実際の思考時間は変わる。
[起動直後と打ち切りの扱い](../../lessons/separate-discarded-games-and-engine-startup-in-smoke-metrics.md)に従い、有効ペアと破棄ペアに分け、双方の総思考時間、終局時の残り時間、停止理由と完了した反復の深さを測定記録に残す。
各エンジンの初手とそれ以降を分けて集計する。
これとは別に、開始手順に続く最初の100手と101手目以降でも完了した反復の深さを比べる。
反復を完了できなかった手も数え、深さの平均からは除く。
時間配分の方式を変える実験ではないため、総思考時間の比で検定へ進むかどうかや採否を決めない。

先の[STCの154ペア](../../measurements/direct-screlu-evaluation/direct-screlu-evaluation-corrected-stc.md)には2,116秒、[LTCの164ペア](../../measurements/direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md)には7,085秒かかった。
同じ速さで進むとすれば、STCは上限の3,000ペアで約11.5時間、LTCは1,000ペアにつき約12時間を要する。
検定が終わるまでのペア数は事前には分からない。

## 完了条件

LTCで`H1`となり、エンジン異常、時間切れ、拒否着手がいずれも0件のときだけ採用する。
LTCで`H0`なら不採用とする。
判定保留または異常が未解決の間は現行の係数を使い続け、計画を完了にしない。
不採用の場合は、測定用コミットを履歴に残したうえで探索係数を変更前の状態に戻し、基準に対して対局用のコードに差分がないことを確認する。
係数に依存しないテストは採否によらず残す。
採否が決まったら検査を通したうえで、`docs/measurements/direct-screlu-search-coefficients/`に該当する測定をすべて記録する。
採否とその根拠を[設計判断の記録](../../adr/README.md)に移し、[設計書の凍結](../README.md#完了時の移し替えと凍結)までを終えたら完了とする。

## 参考資料

- minaseの`1930dcb29cec7d2fc3ebe5bdb65a8f47c9e24eb5`とv2.6.0の`bac8e2c9367107d47d8cb3c71ae6757044d0ddc8`で、`crates/minase/src/search/alphabeta/params.rs`と`crates/minase/nets/nnue.bin`が一致することを確認した。
- [やねうら王](https://github.com/yaneurao/YaneuraOu/blob/3b8d53fa8b976bf6d54656de43026e03f28722ce/source/engine/yaneuraou-engine/yaneuraou-search.cpp#L3186-L3196)と[Stockfish](https://github.com/official-stockfish/Stockfish/blob/3e8fde75412e7c47fc140cd82022a395bc681d92/src/search.cpp#L1018-L1029)で、枝刈りの余裕幅を決める処理を確認した。
- [Fairy-Stockfish](https://github.com/fairy-stockfish/Fairy-Stockfish/blob/ac4564824deed7fd0ea3eb1dcc7b50b91907d1c5/src/search.cpp#L69-L81)と[HaChu](https://salsa.debian.org/debian/hachu/-/blob/822d512180b7d94bb85a55f871445b30393f7f8a/hachu.c#L2326-2329)で、規則や探索の状態による処理の違いを確認した。
- 対局ツールについては、[cutechess-cliのオプション処理](https://github.com/cutechess/cutechess/blob/45e923949e43570886c0ad3392f514e743839c6b/projects/cli/src/main.cpp#L233-L267)と[fastchessの対局開始処理](https://github.com/Disservin/fastchess/blob/d7b47e8dec6b564aaf4cbb2922ab37e6c6761e75/app/src/matchmaking/match/match.cpp#L334-L360)を確認した。
