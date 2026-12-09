# テストの方針の強制に向けた点検（2026年12月4日）

[テストの手引き](../guides/testing-minase-rules.md)が禁じる書き方のテスト（実時間を待つテストと、確かめたい判断に要らない資源を確保するテスト）が、規則を書いた後にも加わっていたので、規則を既定値と機械的な検査に置き換えるために必要な現状を調べた。
点検の対象は2026年12月4日時点の`master`、コミット`c6b1305d`である。
範囲は、ワークスペースの3つのcrate（`minase-core`、`minase`、`minase-trainer`）、`.github/workflows/ci.yml`、`scripts/bench/`、および`docs/`に同梱されたPythonのテストである。
本書が根拠になる設計書は、[テストの方針を既定値と機械的な検査で強制する設計書](../plans/archived/test-policy-enforcement.md)である。

## 方法

ソースと規範文書を静的に照合し、件数は`rg`と`git log`で数えた。
継続的インテグレーション（CI）の所要時間は、GitHub Actionsの実行の記録から読んだ。
テスト、bench、およびビルドは実行していない。
本書では、開発者と対話してこの点検をまとめたAIエージェントを主エージェント、主エージェントの依頼でテストの本体を読み、設計書をレビューした別のAIエージェントを議論の相手と呼ぶ。
5節の仕分けは、議論の相手がテストの本体を読んで行い、主エージェントが約10件の本体を読んで矛盾がないことを確かめた。
5節のうち、思考時間を増減する倍率の式のテスト9件は、主エージェントと議論の相手が別の機会に仕分けた。

## 1. 時計の読み取りと待機の直接の使用

実時間を読む、または実時間だけ待つ標準ライブラリの呼び出しを、テストのコードも含めて数えた。
設計書は、これらの呼び出しをRustの静的検査の道具clippyで禁じ、必要な場所だけを例外として許すので、対象の数と例外の数の見積もりが要る。

| 呼び出し | `minase-core` | `minase` | `minase-trainer` |
|---|---:|---:|---:|
| `Instant::now()` | 0 | 43 | 49 |
| `SystemTime::now()` | 0 | 7 | 5 |
| `recv_timeout(` | 0 | 42 | 2 |
| `park_timeout(` | 0 | 2 | 0 |
| `sleep` | 0 | 0 | 0 |

`minase-core`は時計に触れていない。
`minase`の`Instant::now()`は23ファイルにあり、用途は、対局ハーネス（エンジンどうしを対局させる道具）、診断のコマンド、モンテカルロ木探索（MCTS）、および入出力のログに分かれる。
minaseの探索はαβ探索とMCTSの2系統であり、どちらも時計を`SearchClock`トレイト（`crates/minase/src/search/clock.rs`）で受け取る。
手動で進める時計`ManualClock`は、`crates/minase/src/search/alphabeta/tests/mod.rs`と`crates/minase/src/search/mcts/engine/tests.rs`に別々に定義されている。
実時間を読む本番の時計`MonotonicClock`を、`MonotonicClock::new()`で直接渡すテストは5か所ある。
リポジトリに`clippy.toml`はなく、CIのclippyは既定のフィーチャの構成だけを検査する。

手引きは2026年10月15日のコミット`eca8c4d0`で加わったが、禁じただけでは違反するテストの追加を防げなかった。
その後、固定時間のあいだ通知が来ないことを成功の条件にするテストが2回加わった。
2026年11月28日の`7a749de7`は`assert!(starts.recv_timeout(Duration::from_millis(10)).is_err())`を、2026年11月29日の`56e89574`は`recv_timeout(Duration::from_millis(30))`が期限切れを返すことの検査を足している。
どちらも2026年12月3日までの修正で消えており、現在のツリーには残っていない。

clippyで禁じたときに例外として許す必要がある関数、つまり禁止する呼び出しを直接含む関数の数は、本番のコードで`minase`が35、`minase-trainer`が27、`minase-core`が0と見積もった。
テストの側の直接の使用は78か所で、少数の補助へ集めれば、テストの側の例外を7関数にできる見込みである。
この段落の数は、議論の相手による静的な検索の見積もりであり、型を解決して数えた値ではない。

## 2. 子プロセスを起動するテストの準備

探索の準備をするテストは、置換表（探索の結果を覚えておく表）の容量を最小の1 MiBにし、評価関数にはテスト用に重みを決め打ちしたネット（固定ネット）を使うのが、現在の書き方である。
エンジンとGUIの通信プロトコルUSIでは、置換表の容量をオプション`USI_Hash`で、ネットのファイルを`EvalFile`で指定し、コマンド`isready`で探索の準備を指示する。
プロセスの中で使うテスト補助は、何も指定しなければ資源を準備しない。
`test_protocol()`は`UsiProtocol::new()`と`CecpProtocol::new()`を返すだけであり（`crates/minase/src/protocol/usi.rs`、`cecp.rs`）、準備する補助は別の名前で、`USI_Hash=1`と固定ネットを明示する。

エンジン`minase`の実行ファイルを子プロセスとして起動する統合テストは、`crates/minase/tests/`の10ファイルにある。
このうち、`io_log.rs`にあるテストの2件と`debugging_tools.rs`にあるテストの1件は、子プロセスに`EvalFile`と`isready`を送り、`USI_Hash`を送らない。
この3件の子プロセスは、本番の既定である256 MiBの置換表と履歴の表を確保する。
`io_log.rs`の2件のうち1件は実際に探索してログと照合するが、もう1件は標準出力がログの有無で変わらないことを確かめるだけで、探索しない。
`debugging_tools.rs`の1件は、固定の局面集を探索して結果を出力するUSIの独自コマンド`bench`を実行する。`bench`は、`USI_Hash`で決まる対局用の置換表とは別に、既定の256 MiBの置換表を確保する（`crates/minase/src/diagnostics/bench.rs`）。
残りの8ファイルと、この2ファイルのほかのテストについて、子プロセスが確保する資源は調べていない。
10ファイルの外にある`network_loading.rs`は、子プロセスを起動せず、プロセスの中でプロトコルの処理を呼ぶテストであり、`USI_Hash value 1`を明示している。

## 3. CIのジョブの所要時間

終わらないテストが長時間走り続けることを防ぐ上限を決める材料として、現在の所要時間を調べた。
`.github/workflows/ci.yml`の4つのジョブに、時間の上限（`timeout-minutes`）の指定はない。
指定がないときのGitHub Actionsの既定は360分である。
`master`へのpushで起動した直近8回の実行の所要時間は次のとおりである。

| ジョブ | 最小 | 最大 | 備考 |
|---|---:|---:|---|
| Rust fmt, clippy, and tests | 4分45秒 | 6分38秒 | 成功した7回の値である。残る1回は13秒で失敗した |
| Rust feature-gated engine tests | 3分27秒 | 5分41秒 | 8回の値である |
| Python script and tool tests | 24秒 | 35秒 | 8回の値である |
| Rust wasm build checks | 19秒 | 28秒 | 8回の値である |

この値は、キャッシュが効いた実行と効かなかった実行を分けていない。

## 4. 探索結果の比較の現状

探索木を変えないはずの変更は、`bench`の出力（局面ごとの深さ、ノード数、最善手、および評価値）を変更前のコミットと手で比べて確かめている（[デバッグの手引き](../guides/debugging.md)）。
`docs/measurements/`の下で、ノード数の一致に触れる記録は55ファイルある。

`scripts/bench/bench_compare.py`は、作業ツリー（候補）のbenchを参照コミットのbenchと照合し、あわせて速度を測る道具である。
照合だけを行う道具としては、次の点で使えない。

- 探索結果を照合する相手`--reference`、速度を比べる相手`--baseline`と`--parent`、およびネット`--eval-file`をすべて要求し、候補として作業ツリーをビルドする。コミット済みの2点を比べる使い方ができない。
- 局面の行の最善手と評価値の欠落を許し、形式に合わない行を読み飛ばすので、出力が壊れたことを見逃す。
- 比べる相手のコミットを`target/bench-cache/<ハッシュ>/src`へ展開してビルドする。リポジトリの中なので、cargoは作業ツリーの`.cargo/config.toml`も読み、古いコミットのビルドの条件が作業ツリーの設定で変わる（[教訓](../lessons/do-not-mix-builds-across-cargo-config-changes.md)が避けるよう定める配置である）。
- ビルド済みかどうかを、バイナリの有無だけで決めるので、ツールチェーンやビルドの設定が変わっても再ビルドしない。

コミットの種別は、探索結果を変えるかどうかの申告として使える。
[CONTRIBUTING.md](../../CONTRIBUTING.md)は、`perf`を「棋力を変えない速度改善」、`refactor`を「挙動を変えない構造変更」、`feat`を「探索・評価・時間管理のうち棋力に影響する変更」と定めている。
直近250件の種別の分布は次のとおりである。

| 種別 | 件数 |
|---|---:|
| `docs` | 143 |
| `test` | 28 |
| マージ | 22 |
| `refactor` | 15 |
| `perf` | 13 |
| `feat` | 12 |
| `chore` | 9 |
| `fix` | 3 |
| `revert` | 3 |
| `build` | 1 |
| `ci` | 1 |

種別だけでは、エンジンのビルドに使うファイルが変わったかどうかを判定できない。
`docs`のコミット`5ac3cdaf`は、2つのcrateのRustのファイル7本のドキュメンテーションコメント（docコメント）を変えている。変更したファイルのパスで対象を絞ると、探索結果を変えないこうしたコミットも比べることになる。
1回のpushが約50件のコミットを含むことがあるので、コミットを1件ずつ親と比べるとビルドの回数が増える。
`revert`の3件は、コミットメッセージの本文の書き方が揃っておらず、取り消したコミットを本文から機械的に特定できない。

## 5. 式と閾値を数値例で固定するテスト

αβ探索のテスト519件を、次の基準で仕分けた。
棋力測定で選ぶ探索の方策（枝刈りや手の順序づけのように、式と係数を自己対局で選ぶ経験則）について、現在選んだ式、重み、または深さや手数の境界を再現することだけを確かめるテストを、廃止の候補とする。
規則、手法に固有の健全性、有効な入力での数値の安全性、状態の不変条件、外部仕様への準拠、調整オプション（フィーチャ`tuning`のビルドで、係数を外から変えられるようにするオプション）の効力、時間予算、および探索の外部契約の検査は、候補にしない。

| 区分 | 件数 |
|---|---:|
| 丸ごと廃止の候補 | 37 |
| 数値の観測だけを外す候補 | 72 |
| 判断が分かれる | 3 |
| 残す | 407 |
| 計 | 519 |

丸ごと廃止の候補と数値の観測だけを外す候補があるのは`crates/minase/src/search/alphabeta/`の18ファイルであり、判断が分かれる候補だけを持つ`alphabeta/tests/team.rs`を含めると19ファイルになる。丸ごと廃止の候補は9ファイルにあり、うち21件は`alphabeta/tests/pruning.rs`にある。
上の表は、探索の式に基準を当てた結果である。
思考時間を増減する倍率の式を数値例で固定するテストは、上の表とは別の機会に仕分けて9件あった。7件は`alphabeta/tests/time.rs`にあり、探索の式のテストではないので、上の表では「残す」の407件に数えている。2件は`crates/minase/src/search/budget/tests.rs`にあり、519件の外にある。
調整オプションを有効にしたビルドの27個のシナリオは、数値の観測だけを外す候補の1件（`alphabeta/tests/tuning.rs`のテスト）の内訳であり、別のテストではない。
表の件数はソースに書かれた`#[test]`の数であり、1つの属性から複数の関数を生成する箇所があるので、テストの実行の一覧の件数とは一致しない。
ニューラルネットの出力を使うモンテカルロ木探索（PV-MCTS）のテストには、候補に入れたものがない。
PV-MCTSで手を選ぶ式（PUCT）の係数の既定値が、先行する将棋エンジンdlshogiの値と同じであることを固定する`puct_defaults_match_dlshogi`は、起案中の[PUCTの係数の設計書](../plans/mcts-puct-spsa.md)が直す対象なので、ここでは数えていない。
テストの名前、残す内容、および外す部分の全一覧は[仕分けの一覧](test-policy-enforcement-2026-12-04/policy-pinning-tests.md)にある。

基準を当てるときに、テストの名前からは内容を判定できなかった。
`zero_window_tt_cutoff_matches_f5_examples`は、名前に`examples`を含むが、置換表（名前の`tt`）の上界と下界を逆向きに使わない検査を含む。
`late_move_limits_follow_quadratic_depth_rule`は、名前に`examples`を含まないが、2乗則の数値例である。
このため、名前による機械的な選別はせず、本体を読んで仕分けた。

数値例のテストの保守の手間と効果を確かめるために、履歴を調べた。

- 2026年10月16日から23日に、テストを調整済みの既定値から切り離すコミットが9件あった。最初の`557a9253`は、本番の式を書き写していたテストを、独立した数値例に替える変更でもあった。
- その後のSPSA（自己対局による係数の自動調整）の反映である2026年11月25日の`2b4bbbcb`は、`crates/minase/src/search/params.rs`の100行だけを変え、テストを変えていない。
- 数値例だけのテストが本番の算術の不具合を最初に見つけた記録は、監査、測定記録、および設計書からは見つからなかった。全履歴について一度もなかったとまでは確かめていない。

数値例のテストを廃止して`bench`の比較に任せると、検出できなくなる誤りがある。
既定値が0の係数（`LmrMoveCount`、`ReverseFutilityImproving`、`HistoryEvalDiff`）を掛ける項は、係数が0のあいだ計算結果に寄与しないので、既定の構成のbenchには現れない。
有効な入力の端で途中の積が`i32`を超える式もある。
深さ64、`LmpSlope=3600`、非改善の倍率150では、除算の前の積が2,211,840,000になる。
この式は現在、積を64ビットの整数で計算してから割っているので、誤りではない。積を32ビットで計算するように変える誤りは、既定の係数では現れない。

## 6. `docs/`に同梱されたテスト

`docs/`の下の`test_*.py`は7ファイルあり、`def test_`は合計258件である。
CI、マージ前の検査、および手引きのどこにも、この7ファイルを実行するコマンドはない。
2026年12月2日のテスト監査では、このうち9件が引数の解析で失敗したまま気づかれていなかった。

| テスト（`docs/`の下） | 件数 | 対象と、現行の手順からの参照 |
|---|---:|---|
| `audits/third-party-code-provenance-2026-09-28/mechanical/test_checks.py` | 10 | 対象は監査の`checks.py`であり、参照は監査自身の再現手順だけである |
| `measurements/nnue-material-linear-init/nnue-material-linear-init-kirin/test_kirin_diag.py` | 25 | 対象は旧バイナリ用の診断`kirin_diag.py`であり、参照はない |
| `measurements/alphazero-inference-transfer/test_measure_generation.py` | 35 | 対象は`measure-generation.py`であり、参照は見つからなかった |
| `measurements/alphazero-rl-2/alphazero-rl-2-routine-scripts/test_scripts.py` | 12 | 対象は`check_outputs.py`と`run_rl2_match.py`である。進行中の定例の測定が、特定のコミットに固定した別の作業ツリーにある版を使う |
| `measurements/mcts-fixed-opponents/mcts-fixed-opponents-scripts/test_scripts.py` | 40 | 対象は`run_match.py`、`summarize.py`、および`check_hachu_forfeits.py`である。同じく固定した版を使う |
| `measurements/alphazero-multi-gpu/test_launch_vast.py` | 51 | 対象は`launch-vast.py`である。[学習機の手引き](../guides/alphazero-machines.md)がvast.aiの機械の起動に使い、`tools/train/zero/tests/test_runner.py`がこの`launch-vast.py`を読み込む |
| `measurements/alphazero-rl-2/alphazero-rl-2-sessions/test_launch_vast.py` | 85 | 対象は別の`launch-vast.py`である。[学習の手引き](../guides/alphazero-training.md)がAlphaZero型の学習の2回目の起動に使う |

下の2行がテストする2つの`launch-vast.py`は、vast.aiの機械を借りて、終わったら削除する操作を含み、現在も手引きの手順から使われている。

## 限界

件数は静的な検索によるものであり、テストは実行していない。
5節の仕分けは、変異（実装へ一時的に入れる誤り）を入れてテストの検出力を確かめたものではない。
議論の相手は、`alphabeta/tests/pruning.rs`、`alphabeta/tests/root.rs`、および`alphabeta/tests/tuning.rs`について、盤面を準備する全行までは逐行で確かめていないと報告している。
1節の例外にする関数の数は、主エージェントが数え直していない。
