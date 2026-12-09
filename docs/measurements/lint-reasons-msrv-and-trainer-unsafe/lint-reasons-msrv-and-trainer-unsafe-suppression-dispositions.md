# 54件の抑制の扱い（検証の2）

## 目的

[lintの抑制の理由、最小対応版、および学習器のunsafeの範囲を検査で強制する設計書](../../plans/archived/lint-reasons-msrv-and-trainer-unsafe.md)の「検証」節の2として、2026年12月8日の時点で3つのcrate（`minase-core`、`minase`、および`minase-trainer`）にあった54件の`#[allow]`のそれぞれを、フェーズ1でどう扱ったかを記録する。

## コマンドライン

扱いは、[フェーズ0の記録](lint-reasons-msrv-and-trainer-unsafe-phase0-suppressions.md)の構成ごとの状態から、設計書の「項目1の既存の抑制の扱い」節の表に従って決めた。
すべての構成で発火しなかった抑制は削り、すべての構成で発火した抑制は理由を書いた`#[expect]`にし、一部の構成でだけ発火した抑制は、発火する構成に限る条件つきの`#[expect]`（`#[cfg_attr(<条件>, expect(...))]`）にした。
扱いの後に`#[allow]`が残っていないことは、次の検索が0件であることで確かめた。

```console
rg -n '#!?\[allow\(' crates
```

残した`#[expect]`のすべてに理由があることは、理由のない抑制を拒否するclippyの`allow_attributes_without_reason`が発火しないことで確かめた。どの構成でも抑える対象のlintが実際に発火していることは、発火しない`#[expect]`を検出する`unfulfilled_lint_expectations`が発火しないことで確かめた。どちらも、[テストの手引き](../../guides/testing-minase-rules.md)の「マージ前の検査」に挙げた4つの`cargo clippy`のコマンドで実行した。

## エンジン

対象は、ブランチ`lint-reasons-msrv-and-trainer-unsafe`のコミット`512cd41d`（フェーズ1の実装）である。
対局はしていないので、対局に使う規則の組（規則セット）は関係しない。

## 環境

作業用の計算機（Intel Core Ultra 7 265KF、20コア20スレッド）、rustc 1.100.0（`0ef1bc386` 2026-11-09）、clippy 0.1.100で確かめた。

## 結果

54件の内訳は、`#[expect]`にしたものが43件、条件つきの`#[expect]`にしたものが3件、削ったものが8件である。設計書が挙げた残りの2つの区分（理由つきの`#[allow]`として残す、先にマージされた別の設計書の変更で既に取り除かれている）に当たるものは、どちらも0件だった。
表の行番号は、フェーズ1で変える前の位置を示すために、2026年12月8日の時点（コミット`9980d295`）のものを使う。「書いた理由」の列は、属性の`reason`に書いた文である。

| ファイル | 行 | 対象の項目 | lint | 扱い | 書いた理由 |
|---|---:|---|---|---|---|
| `crates/minase/src/bin/minase/match_runner/manifest.rs` | 75 | `pub(super) fn run_manifest(` | `clippy::too_many_arguments` | `#[expect]`にした | CLIで解釈した対局条件と、既定設定の照会に必要な両エンジンの設定を個別に受け取る |
| `crates/minase/src/bin/minase/match_runner/scheduler.rs` | 68 | `pub(super) fn run_worker_pool<S>(` | `clippy::too_many_arguments` | `#[expect]`にした | ワーカーが共有する対局処理と、管理側だけが行う継続判定・集計・保存を別々に受け取る |
| `crates/minase/src/bin/minase/match_runner/summary.rs` | 109 | `pub(super) fn integrate_pair_statistics(` | `clippy::too_many_arguments` | `#[expect]`にした | ペアの採否を反映する各集計先と逐次検定の判定を、呼び出し側の状態から個別に借りる |
| `crates/minase/src/bin/minase/selfplay_gen/output.rs` | 245 | `pub(super) fn new(` | `clippy::too_many_arguments` | `#[expect]`にした | 局面生成の設定と、再開時の一致確認に使うコミットおよびネットの識別情報を受け取る |
| `crates/minase/src/bin/minase/selfplay_gen/output.rs` | 503 | `pub(super) generated_games: u64,` | `dead_code` | 条件つきの`#[expect]`にした | 今回生成した対局数はテストで検査する |
| `crates/minase/src/bin/minase/selfplay_gen/output.rs` | 505 | `pub(super) committed_games: u64,` | `dead_code` | 条件つきの`#[expect]`にした | 保存済みの対局数はテストで検査する |
| `crates/minase/src/bin/minase/selfplay_gen/output.rs` | 820 | `fn generate_chunks(` | `clippy::too_many_arguments` | 削った | （削ったので理由はない） |
| `crates/minase/src/eval/mod.rs` | 16 | `pub mod pst;` | `dead_code` | `#[expect]`にした | 比較用PSTと、フィーチャなしでも差分更新の内部APIを保持する。 |
| `crates/minase/src/harness/game.rs` | 75 | `pub fn play_game(` | `clippy::too_many_arguments` | `#[expect]`にした | 公開APIで開始局面と着手履歴、両エンジンの設定と種、対局の停止条件を個別に指定する |
| `crates/minase/src/harness/game.rs` | 179 | `pub(super) fn play_started_game<L: Link>(` | `clippy::too_many_arguments` | `#[expect]`にした | 起動済みの両エンジンを個別に可変借用し、探索制限と起動前の時刻を対局記録へ渡す |
| `crates/minase/src/harness/pair.rs` | 122 | `pub fn run_pair(` | `clippy::too_many_arguments` | `#[expect]`にした | 公開APIで両局が共有する規則と対局条件を指定し、両エンジンの設定とペア番号を個別に渡す |
| `crates/minase/src/harness/records/convert.rs` | 111 | `pub(in crate::harness) fn recorded_game<L: Link>(` | `clippy::too_many_arguments` | `#[expect]`にした | 終局結果と着手列を所有し、資源使用量を読むための両エンジンの借用とは分けて受け取る |
| `crates/minase/src/protocol/engine.rs` | 57 | `pub enum EngineCommand {` | `clippy::large_enum_variant` | `#[expect]`にした | 確定設計の値型境界を保ち、未要求の間接化を避ける。 |
| `crates/minase/src/protocol/usi.rs` | 231 | `pub enum IdleAction {` | `clippy::large_enum_variant` | `#[expect]`にした | 探索依頼をヒープへ移さずに所有権を渡す。 |
| `crates/minase/src/protocol/usi.rs` | 1862 | `fn write_info(` | `clippy::too_many_arguments` | `#[expect]`にした | 反復中・完了時のどちらからも、読み筋を借用したままUSIの出力項目と下界の有無を指定する |
| `crates/minase/src/protocol/usi.rs` | 1905 | `fn write_final_info_if_deeper(` | `clippy::too_many_arguments` | 削った | （削ったので理由はない） |
| `crates/minase/src/search/alphabeta/correction.rs` | 72 | `pub(super) fn update_correction(` | `clippy::too_many_arguments` | `#[expect]`にした | 再帰探索がノードを閉じるときに持っている境界・評価値・駒の情報をそのまま補正履歴へ渡す |
| `crates/minase/src/search/alphabeta/correction.rs` | 451 | `pub(super) fn correction_update_bonus(` | `clippy::too_many_arguments` | 削った | （削ったので理由はない） |
| `crates/minase/src/search/alphabeta/deepening.rs` | 146 | `pub(super) fn run_main_worker(` | `clippy::too_many_arguments` | `#[expect]`にした | 主ワーカーにだけ渡す時間制御を、共有の置換表と主ワーカー専用の履歴の借用から分ける |
| `crates/minase/src/search/alphabeta/deepening.rs` | 211 | `pub(super) fn run_main_worker_with_iteration_hook(` | `clippy::too_many_arguments` | `#[expect]`にした | 主ワーカーと同じ借用を保ったまま、深さの反復ごとに実行するフックを差し替えられる |
| `crates/minase/src/search/alphabeta/deepening.rs` | 488 | `pub(super) fn run_auxiliary_worker(` | `clippy::too_many_arguments` | `#[expect]`にした | 共有の停止状態と置換表とは別に、担当番号で分けた補助ワーカー専用の履歴を可変借用する |
| `crates/minase/src/search/alphabeta/engine.rs` | 271 | `pub(in crate::search) fn start(` | `clippy::result_large_err` | `#[expect]`にした | 失敗時も呼び出し側が探索状態を回収する。 |
| `crates/minase/src/search/alphabeta/negamax.rs` | 900 | `pub(super) fn search_move(` | `clippy::too_many_arguments` | `#[expect]`にした | 再帰の各着手で、可変借用した局面とは別に探索窓・深さ・後続手の削減条件を渡す |
| `crates/minase/src/search/alphabeta/ordering.rs` | 940 | `fn quiet_move_ordering_value(` | `clippy::too_many_arguments` | 削った | （削ったので理由はない） |
| `crates/minase/src/search/alphabeta/root.rs` | 538 | `pub(super) fn search_root(` | `clippy::too_many_arguments` | `#[expect]`にした | 根の局面を借りたまま、MultiPVごとの候補手と窓の再探索で変わる深さ・上下界・基準手を渡す |
| `crates/minase/src/search/alphabeta/searcher.rs` | 101 | `pub(super) fn new_searcher<'a>(` | `clippy::too_many_arguments` | `#[expect]`にした | 置換表・反復履歴の共有借用と、ワーカーごとに分割された履歴表の可変借用を区別する |
| `crates/minase/src/search/alphabeta/searcher.rs` | 219 | `pub(super) piece: PieceCode,` | `dead_code` | 削った | （削ったので理由はない） |
| `crates/minase/src/search/alphabeta/searcher.rs` | 222 | `pub(super) captured: Option<PieceKind>,` | `dead_code` | 削った | （削ったので理由はない） |
| `crates/minase/src/search/alphabeta/team.rs` | 249 | `pub(in crate::search) fn run_search_team(` | `clippy::too_many_arguments` | `#[expect]`にした | 探索条件とスレッド数を受け取り、停止通知・置換表の共有借用とは別に履歴を分割する |
| `crates/minase/src/search/alphabeta/team.rs` | 292 | `pub(in crate::search) fn run_search_on_current_thread(` | `clippy::too_many_arguments` | `#[expect]`にした | スレッドを起動せず、呼び出し側の履歴を借りながら時計・停止制御・通知処理を個別に使う |
| `crates/minase/src/search/alphabeta/team.rs` | 334 | `fn run_search_with_workers(` | `clippy::too_many_arguments` | `#[expect]`にした | ワーカー間で置換表と停止状態を共有し、履歴の可変借用と主ワーカーの通知処理を分ける |
| `crates/minase/src/search/alphabeta/tests/handle.rs` | 66 | `fn run(` | `clippy::type_complexity` | `#[expect]`にした | 決定性の検査で反復ごとの進捗と最終結果の各項目をまとめて比較する |
| `crates/minase/src/search/alphabeta/tests/mod.rs` | 794 | `fn run_search(` | `clippy::too_many_arguments` | 削った | （削ったので理由はない） |
| `crates/minase/src/search/alphabeta/tests/mod.rs` | 816 | `fn run_search_with_histories(` | `clippy::too_many_arguments` | `#[expect]`にした | テスト間で再利用する履歴表と置換表を別々に借り、各ケースの探索条件を指定する |
| `crates/minase/src/search/alphabeta/tests/mod.rs` | 943 | `fn event_reports(` | `clippy::type_complexity` | `#[expect]`にした | イベントの検査で進捗の各項目を分解して比較し、完了報告とは別に取り出す |
| `crates/minase/src/search/alphabeta/tests/null_move.rs` | 47 | `fn run_candidate(` | `clippy::too_many_arguments` | `#[expect]`にした | 各テストが探索窓・深さ・直前のヌルムーブの有無と禁止区間を独立に指定する |
| `crates/minase/src/search/alphabeta/tt.rs` | 325 | `pub(super) fn store(` | `clippy::too_many_arguments` | `#[expect]`にした | 探索ノードで得た境界・着手・静的評価を個別に受け取り、深さとplyを用いて置換表へ格納する |
| `crates/minase/src/search/handle.rs` | 229 | `pub fn search_on_current_thread(` | `clippy::too_many_arguments` | `#[expect]`にした | 公開APIで表と履歴を呼び出し側に残し、時計・停止制御・通知の各借用を分ける |
| `crates/minase/src/search/mcts/engine/batch.rs` | 88 | `pub(super) fn receive(` | `clippy::too_many_arguments` | `#[expect]`にした | 推論結果の反映先である木・キャッシュ・重複履歴と、往復時間の計測に使う時計を別々に借りる |
| `crates/minase/src/search/mcts/engine.rs` | 489 | `pub(in crate::search) fn start(` | `clippy::result_large_err` | `#[expect]`にした | 探索開始に失敗した呼び出し側へ、再試行できるよう探索器の所有権を返す |
| `crates/minase/src/search/mcts/engine.rs` | 506 | `fn start_with_clock(` | `clippy::result_large_err` | `#[expect]`にした | 準備やスレッド起動に失敗したとき、消費した探索器を呼び出し側に戻す |
| `crates/minase/src/search/mcts/engine.rs` | 658 | `pub(crate) fn run(` | `clippy::too_many_arguments` | `#[expect]`にした | 推論側へ渡す評価器と入力バッファを、探索側で更新する木・キャッシュ・計測値から分けて借りる |
| `crates/minase/src/search/mcts/engine.rs` | 784 | `fn new(` | `clippy::too_many_arguments` | `#[expect]`にした | 推論パイプラインを所有し、探索をまたいで保持するキャッシュと計測値は個別に可変借用する |
| `crates/minase/src/search/params.rs` | 506 | `FmScale(fm_scale): 1024, 0, 1024;` | `dead_code` | 条件つきの`#[expect]`にした | SPSAで調整する倍率を読むのはtuningビルドだけ |
| `crates/minase/src/search/searcher.rs` | 505 | `pub fn start(` | `clippy::result_large_err` | `#[expect]`にした | 再試行に必要な探索状態を所有権ごと返す。 |
| `crates/minase-core/src/promotion.rs` | 97 | `pub fn promotion_choice_for(` | `clippy::too_many_arguments` | `#[expect]`にした | 公開APIでは成り済み・捕獲・成り保留の状態を移動元と移動先とは別に指定できる |
| `crates/minase-core/src/rng.rs` | 54 | `pub fn next(&mut self) -> u64 {` | `clippy::should_implement_trait` | `#[expect]`にした | 設計で定めた乱数生成APIのため |
| `crates/minase-trainer/src/data/shuffle.rs` | 124 | `pub fn next(&mut self) -> u32 {` | `clippy::should_implement_trait` | `#[expect]`にした | 呼び出すたびにbucketを割り当て、列の終端を表すOptionは返さない |
| `crates/minase-trainer/tests/common/mnsd.rs` | 1 | `mnsd.rs のモジュール全体` | `dead_code` | 削った | （削ったので理由はない） |
| `crates/minase-trainer/tests/common/mod.rs` | 1 | `mod.rs のモジュール全体` | `dead_code` | `#[expect]`にした | 統合テストごとに使う局面・データセット・学習の補助が異なる |
| `crates/minase-trainer/tests/fm_train.rs` | 4 | `mod checkpoint_contract;` | `dead_code` | `#[expect]`にした | 共有の検査補助のうちFM学習に必要なものだけを使う |
| `crates/minase-trainer/tests/joint_train.rs` | 6 | `mod checkpoint_contract;` | `dead_code` | `#[expect]`にした | 共有の検査補助のうち同時学習に必要なものだけを使う |
| `crates/minase-trainer/tests/pst.rs` | 4 | `mod checkpoint_contract;` | `dead_code` | `#[expect]`にした | 共有の検査補助のうちPSTの性質の検証に必要なものだけを使う |
| `crates/minase-trainer/tests/pst_train.rs` | 3 | `mod checkpoint_contract;` | `dead_code` | `#[expect]`にした | 共有の検査補助のうちPST学習に必要なものだけを使う |

## 結論

54件のすべてに扱いが決まった。`#[allow]`は残っておらず、残した`#[expect]`にはすべて理由がある。
削った8件は、どの構成でも元のlintが発火しなくなっていた抑制である。
