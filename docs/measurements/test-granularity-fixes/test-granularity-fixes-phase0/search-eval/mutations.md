# 探索、評価、局面の演算の変異（フェーズ0）

基点：`e473d33598004e6c7a6b712c8da182543a5bf01c`。

組Aは、基点のテストが検出した変異である。組Bは候補の弱さ、段の接続、または設計が名指しする変異であり、基点で検出された場合も組Bを優先する。
各変異は1つずつ適用する。同じ誤りを2つの箇所へ入れるパッチは1つの変異として数える。
ログのエラーは終了コードだけでは検出としない。無変異で指定テストが通り、変異下でも指定テストが実行され、そのテスト名が `FAILED` になった場合だけを検出とする。
予定テスト名はフェーズ2での担当を示し、このフェーズで新しいテストは追加していない。

パス略号：`S/`＝`crates/minase/src/`、`A/`＝`crates/minase/src/search/alphabeta/`、`T/`＝`crates/minase/src/search/alphabeta/tests/`、`N/`＝`crates/minase/src/eval/nnue/network/`、`P/`＝`crates/minase/src/eval/pst/`、`C/`＝`crates/minase-core/src/`。

## 再現手順

基点の作業ツリーで `python3 docs/measurements/test-granularity-fixes/test-granularity-fixes-phase0/search-eval/run.py` を実行する。候補または変異IDで絞れる。
`--prepare` はパッチの生成だけ、`--resume` は記録済みの検出と生存を飛ばす。
コマンドごとに `CARGO_BUILD_JOBS=2`、`RUST_TEST_THREADS=2`、`nice -n 10`、`--exact --test-threads=2` を使う。
minaseのライブラリでは `search-stats,tuning` を有効にし、調整係数は `MINASE_TUNING_TEST_CHILD` が選ぶ既存の隔離シナリオだけを実行する。
最初のGP07-A1、GP07-A2、GP07-B1は通常のtestプロファイル、残りはコンパイルの負荷を抑えるため最適化なし、デバッグ情報なしのtestプロファイルを使った。
各パッチの後に逆適用し、`git diff --exit-code` と `git status --short` で復元を確かめる。

## 候補ごとの件数

| 候補 | 組A | 組B | 検出 | 生存 | 適用不可 | 未確定 |
|---|---:|---:|---:|---:|---:|---:|
| GP07 | 2 | 3 | 5 | 0 | 0 | 0 |
| GS01 | 1 | 3 | 3 | 1 | 0 | 0 |
| GS02 | 4 | 3 | 7 | 0 | 0 | 0 |
| GS03 | 5 | 3 | 6 | 2 | 0 | 0 |
| GS04 | 3 | 2 | 5 | 0 | 0 | 0 |
| GS06 | 2 | 3 | 2 | 3 | 0 | 0 |
| GS07 | 3 | 2 | 5 | 0 | 0 | 0 |
| GS09 | 2 | 3 | 5 | 0 | 0 | 0 |
| GS10 | 2 | 1 | 2 | 1 | 0 | 0 |
| GS11 | 2 | 3 | 5 | 0 | 0 | 0 |
| GS12 | 1 | 2 | 2 | 1 | 0 | 0 |
| GS16 | 1 | 3 | 3 | 1 | 0 | 0 |
| GS17 | 2 | 2 | 2 | 2 | 0 | 0 |
| GS18 | 3 | 5 | 8 | 0 | 0 | 0 |
| GS20 | 8 | 4 | 12 | 0 | 0 | 0 |
| GS21 | 2 | 3 | 3 | 2 | 0 | 0 |
| GS22 | 6 | 3 | 9 | 0 | 0 | 0 |
| GS23 | 3 | 2 | 4 | 1 | 0 | 0 |
| GS25 | 2 | 2 | 3 | 1 | 0 | 0 |
| GC10 | 3 | 2 | 5 | 0 | 0 | 0 |
| GC14 | 6 | 5 | 11 | 0 | 0 | 0 |
| GC15 | 3 | 2 | 5 | 0 | 0 | 0 |
| 合計 | 66 | 61 | 112 | 15 | 0 | 0 |

## GP07

基点で実行するテスト：

- `T/time.rs::ponder_bonus_adds_one_quarter_with_floor_and_hard_cap`
- `T/time.rs::deadline_gate_is_strict_regardless_of_ponder_hit_or_stability`
- `T/time.rs::deadline_searches_start_iterations_before_the_deadline`
- `T/team.rs::instability_scaling_requires_a_zero_byoyomi_clock_without_movetime`
- `T/tuning.rs::tuning_parameters_in_isolated_process`（`search-stats,tuning`、`ponder bonus integration`）
  - 対象の呼び出し：`T/time.rs::ponder_bonus_requires_a_marked_normal_zero_byoyomi_clock`
  - 対象の呼び出し：`T/time.rs::ponder_bonus_excludes_hit_ponder_movetime_and_byoyomi_period`

判断のある段と接続：`A/time.rs::should_start_next_iteration`、`A/time.rs::ponder_bonus_time_budget`、`A/team.rs::run_search_with_workers`、`A/team.rs::uses_instability_scaling`。

| 変異ID | 箇所（ファイルと関数） | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 変更前の結果 |
|---|---|---|---|---|---|---|
| `GP07-A1` | `A/time.rs::should_start_next_iteration` | 締切ちょうどでは次の反復を始めない判定を、等号でも開始する判定にする。 | [`GP07-A1.patch`](patches/GP07-A1.patch) | `T/time.rs::deadline_gate_is_strict_regardless_of_ponder_hit_or_stability` | ネット、置換表、履歴、実探索、子プロセス | 検出（`search::alphabeta::tests::time::deadline_gate_is_strict_regardless_of_ponder_hit_or_stability`） |
| `GP07-A2` | `A/time.rs::ponder_bonus_time_budget` | 先読み後のsoftへの25%加算を20%に下げる。 | [`GP07-A2.patch`](patches/GP07-A2.patch) | `T/time.rs::ponder_bonus_adds_one_quarter_with_floor_and_hard_cap` | ネット、置換表、履歴、実探索、子プロセス | 検出（`search::alphabeta::tests::tuning::tuning_parameters_in_isolated_process`（`ponder bonus integration`）） |
| `GP07-B1` | `A/team.rs::run_search_with_workers` | 適格な探索の時間予算を補正する代わりに、補正前のsoftを実ワーカーへ渡す。 | [`GP07-B1.patch`](patches/GP07-B1.patch) | `T/time.rs::ponder_then_normal_search_uses_the_carried_bonus` | 既定容量の置換表、学習済みネット、子プロセス | 検出（`search::alphabeta::tests::tuning::tuning_parameters_in_isolated_process`（`ponder bonus integration`）） |
| `GP07-B2` | `A/team.rs::run_search_with_workers` | 前回の印がある時計だけに加算する代わりに、印がない時計にも加算する。 | [`GP07-B2.patch`](patches/GP07-B2.patch) | `T/time.rs::effective_time_budget_checks_ponder_bonus_eligibility` | ネット、置換表、履歴、実探索、子プロセス | 検出（`search::alphabeta::tests::tuning::tuning_parameters_in_isolated_process`（`ponder bonus integration`）） |
| `GP07-B3` | `A/team.rs::uses_instability_scaling` | 固定時間が付いた時計を先読み加算と伸縮の対象外にする代わりに、固定時間が付いていても対象にする。 | [`GP07-B3.patch`](patches/GP07-B3.patch) | `T/time.rs::effective_time_budget_checks_ponder_bonus_eligibility` | ネット、置換表、履歴、実探索、子プロセス | 検出（`search::alphabeta::tests::team::instability_scaling_requires_a_zero_byoyomi_clock_without_movetime`、`search::alphabeta::tests::tuning::tuning_parameters_in_isolated_process`（`ponder bonus integration`）） |

## GS01

基点で実行するテスト：

- `T/capture_history.rs::changed_worker_count_uses_decayed_initial_history`
- `T/ponder.rs::ponder_sets_mark_after_worker_count_rebuild`
- `T/handle.rs::current_thread_search_matches_the_threaded_single_worker`
- `T/history.rs::history_carry_survives_handle_round_trips_and_ages_once_per_go`

判断のある段と接続：`A/team.rs::run_search_with_workers`。

| 変異ID | 箇所（ファイルと関数） | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 変更前の結果 |
|---|---|---|---|---|---|---|
| `GS01-A1` | `A/team.rs::run_search_with_workers` | 人数が変わるたび履歴を作り直す代わりに、増員時だけ作り直す。 | [`GS01-A1.patch`](patches/GS01-A1.patch) | `T/history.rs::prepare_root_rebuilds_history_when_worker_count_changes` | ネット、置換表、探索ワーカー、子プロセス | 検出（`search::alphabeta::tests::handle::current_thread_search_matches_the_threaded_single_worker`、`search::alphabeta::tests::capture_history::changed_worker_count_uses_decayed_initial_history`） |
| `GS01-B1` | `A/team.rs::run_search_with_workers` | 再構築を終えてから先読み印を立てる代わりに、古い表に先に印を立て、人数が変わると印を捨てる。 | [`GS01-B1.patch`](patches/GS01-B1.patch) | `T/history.rs::prepare_root_marks_ponder_after_rebuilding_history` | ネット、置換表、探索ワーカー、子プロセス | 検出（`search::alphabeta::tests::ponder::ponder_sets_mark_after_worker_count_rebuild`） |
| `GS01-B2` | `A/team.rs::run_search_with_workers` | 通常探索か先読みかを見て印を立てる代わりに、通常探索にも先読み印を立てる。 | [`GS01-B2.patch`](patches/GS01-B2.patch) | `T/history.rs::prepare_root_marks_only_ponder_searches` | ネット、置換表、探索ワーカー、子プロセス | 生存 |
| `GS01-B3` | `A/team.rs::run_search_with_workers` | 人数を変えた時だけ表を再構築する代わりに、同じ人数の探索でも旧表を捨てる。 | [`GS01-B3.patch`](patches/GS01-B3.patch) | `T/history.rs::prepare_root_reuses_history_when_worker_count_is_unchanged` | ネット、置換表、探索ワーカー、子プロセス | 検出（`search::alphabeta::tests::history::history_carry_survives_handle_round_trips_and_ages_once_per_go`） |

## GS02

基点で実行するテスト：

- `T/capture_history.rs::history_tables_new_and_clear_use_stockfish_initial_values`

判断のある段と接続：`A/history.rs::HistoryTables::clear`、`A/history.rs::HistoryTables::new`、`A/history.rs::PawnHistory::new`、`A/correction.rs::CorrectionValues::new`、`A/correction.rs::CorrectionValues::new`、`A/history.rs::PawnHistory::new`。

点検の案は3人と4人の容量の一致を挙げるが、基点の `history_tables_new_and_clear_use_stockfish_initial_values` は両表の1、2、3、4人分の絶対エントリ数を既に検査する。
組B1の定数化は設計書が名指しするため、基点で検出されても組Bに置く。基準エントリ数そのものへの変異は組A4に置く。
組B2とB3は、切り出した容量計算を片方のコンストラクタが通らない場合に対応する。計算のテストとは別に、その表だけを3人分作り、基準の4倍のエントリ数を検査する。
3人分の位置補正表の値配列は `65,536 × 4 × 2色 × 5区分 × 2 B = 5,242,880 B`（5 MiB）。
3人分のpawn履歴の値配列は `1,024 × 4 × 2色 × 29駒種 × 144升 × 2 B = 68,419,584 B`（65.25 MiB）。
いずれも `AtomicI16` の値配列だけの計算値であり、実測の最大常駐メモリではない。

| 変異ID | 箇所（ファイルと関数） | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 変更前の結果 |
|---|---|---|---|---|---|---|
| `GS02-A1` | `A/history.rs::HistoryTables::clear` | 全ワーカーの捕獲履歴を消す代わりに先頭ワーカーだけを消す。 | [`GS02-A1.patch`](patches/GS02-A1.patch) | `T/capture_history.rs::history_tables_reset_both_workers_and_shared_tables` | ネット、置換表、実探索、子プロセス、3人以上の全履歴 | 検出（`search::alphabeta::tests::capture_history::history_tables_new_and_clear_use_stockfish_initial_values`） |
| `GS02-A2` | `A/history.rs::HistoryTables::new` | 継続補正の表を人数分作る代わりに、1人分しか作らない。 | [`GS02-A2.patch`](patches/GS02-A2.patch) | `T/capture_history.rs::history_tables_reset_both_workers_and_shared_tables` | ネット、置換表、実探索、子プロセス、3人以上の全履歴 | 検出（`search::alphabeta::tests::capture_history::history_tables_new_and_clear_use_stockfish_initial_values`） |
| `GS02-A3` | `A/history.rs::HistoryTables::clear` | 共有のpawn履歴も消す代わりに、その共有表の旧値を残す。 | [`GS02-A3.patch`](patches/GS02-A3.patch) | `T/capture_history.rs::history_tables_reset_both_workers_and_shared_tables` | ネット、置換表、実探索、子プロセス、3人以上の全履歴 | 検出（`search::alphabeta::tests::capture_history::history_tables_new_and_clear_use_stockfish_initial_values`） |
| `GS02-A4` | `A/history.rs::PawnHistory::new` | pawn履歴の基準のエントリ数を1024とする代わりに、512とする。 | [`GS02-A4.patch`](patches/GS02-A4.patch) | `T/capture_history.rs::history_entry_count_rounds_up_to_the_next_power_of_two` | ネット、置換表、履歴の確保、実探索、子プロセス | 検出（`search::alphabeta::tests::capture_history::history_tables_new_and_clear_use_stockfish_initial_values`） |
| `GS02-B1` | `A/history.rs::PawnHistory::new`、`A/correction.rs::CorrectionValues::new` | いずれの共有表も人数を切り上げた2のべきで容量を変える代わりに、どの人数でも1倍の容量を返す。 | [`GS02-B1.patch`](patches/GS02-B1.patch) | `T/capture_history.rs::history_entry_count_rounds_up_to_the_next_power_of_two` | ネット、置換表、履歴の確保、実探索、子プロセス | 検出（`search::alphabeta::tests::capture_history::history_tables_new_and_clear_use_stockfish_initial_values`） |
| `GS02-B2` | `A/correction.rs::CorrectionValues::new` | 補正履歴の容量だけ、上の2のべきまで切り上げる代わりにワーカー数をそのまま掛ける。 | [`GS02-B2.patch`](patches/GS02-B2.patch) | `T/correction.rs::position_correction_constructor_uses_rounded_entry_count` | ネット、置換表、実探索、子プロセス、他の履歴の表 | 検出（`search::alphabeta::tests::capture_history::history_tables_new_and_clear_use_stockfish_initial_values`） |
| `GS02-B3` | `A/history.rs::PawnHistory::new` | pawn履歴だけ上の2のべきまで切り上げる代わりに、ワーカー数をそのまま掛ける。 | [`GS02-B3.patch`](patches/GS02-B3.patch) | `T/capture_history.rs::pawn_history_constructor_uses_rounded_entry_count` | ネット、置換表、実探索、子プロセス、他の履歴の表 | 検出（`search::alphabeta::tests::capture_history::history_tables_new_and_clear_use_stockfish_initial_values`） |

## GS03

基点で実行するテスト：

- `T/partial.rs::partial_requires_previous_best_and_non_upper_maximum_in_the_current_window`
- `T/partial.rs::partial_root_order_moves_only_previous_best_ahead_of_existing_order`
- `T/partial.rs::hard_partial_preserves_completed_values_and_root_tt_only_for_eligible_searches`
- `T/partial.rs::hard_interruption_before_previous_best_and_in_research_has_no_partial`
- `T/partial.rs::partial_preserves_public_score_and_depth_but_carries_partial_score_and_average`

判断のある段と接続：`A/root.rs::RootResults::partial_result`、`A/root.rs::Searcher::order_root_moves`、`A/team.rs::run_search_with_workers`、`A/time.rs::uses_partial_results`、`A/root.rs::RootResults::record`。

| 変異ID | 箇所（ファイルと関数） | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 変更前の結果 |
|---|---|---|---|---|---|---|
| `GS03-A1` | `A/root.rs::RootResults::partial_result` | hard中断になった時だけ途中結果を選ぶ代わりに、外部停止でも選ぶ。 | [`GS03-A1.patch`](patches/GS03-A1.patch) | `T/partial.rs::partial_requires_previous_best_and_non_upper_maximum_in_the_current_window` | ネット、置換表、履歴、実探索、子プロセス | 検出（`search::alphabeta::tests::partial::hard_partial_preserves_completed_values_and_root_tt_only_for_eligible_searches`、`search::alphabeta::tests::partial::partial_requires_previous_best_and_non_upper_maximum_in_the_current_window`） |
| `GS03-A2` | `A/root.rs::Searcher::order_root_moves` | 前回の最善手を既存の先頭手より優先する代わりに、直前の最善手を末尾へ移す。 | [`GS03-A2.patch`](patches/GS03-A2.patch) | `T/partial.rs::partial_root_order_moves_only_previous_best_ahead_of_existing_order` | 既定容量の置換表、学習済みネット、ワーカー起動、子プロセス | 検出（`search::alphabeta::tests::partial::hard_partial_preserves_completed_values_and_root_tt_only_for_eligible_searches`、`search::alphabeta::tests::partial::partial_root_order_moves_only_previous_best_ahead_of_existing_order`） |
| `GS03-A3` | `A/root.rs::RootResults::partial_result` | 前回最善手の探索完了を採用条件とする代わりに、その手が未完了でも他の手の値を採る。 | [`GS03-A3.patch`](patches/GS03-A3.patch) | `T/partial.rs::partial_requires_previous_best_and_non_upper_maximum_in_the_current_window` | ネット、置換表、履歴、実探索、子プロセス | 検出（`search::alphabeta::tests::partial::hard_interruption_before_previous_best_and_in_research_has_no_partial`、`search::alphabeta::tests::partial::partial_requires_previous_best_and_non_upper_maximum_in_the_current_window`） |
| `GS03-A4` | `A/root.rs::RootResults::record` | 同点の途中候補なら先に読み終えた手を保つ代わりに、後から読み終えた手で置き換える。 | [`GS03-A4.patch`](patches/GS03-A4.patch) | `T/partial.rs::partial_requires_previous_best_and_non_upper_maximum_in_the_current_window` | ネット、置換表、履歴、実探索、子プロセス | 検出（`search::alphabeta::tests::partial::partial_requires_previous_best_and_non_upper_maximum_in_the_current_window`） |
| `GS03-A5` | `A/root.rs::RootResults::record` | 読んだ窓のαと同じ値を上界として除く代わりに、途中結果の候補へ加える。 | [`GS03-A5.patch`](patches/GS03-A5.patch) | `T/partial.rs::partial_requires_previous_best_and_non_upper_maximum_in_the_current_window` | ネット、置換表、履歴、実探索、子プロセス | 検出（`search::alphabeta::tests::partial::partial_requires_previous_best_and_non_upper_maximum_in_the_current_window`） |
| `GS03-B1` | `A/team.rs::run_search_with_workers` | 採用可能な制限を主ワーカーへ伝える代わりに、全ての制限で途中結果を無効にする。 | [`GS03-B1.patch`](patches/GS03-B1.patch) | `T/partial.rs::eligible_hard_interruption_preserves_public_pv_and_root_tt` | 既定容量の置換表、学習済みネット、子プロセス | 生存 |
| `GS03-B2` | `A/time.rs::uses_partial_results` | 秒読みと固定時間の双方を採用可能とする代わりに、固定時間だけを採用可能とする。 | [`GS03-B2.patch`](patches/GS03-B2.patch) | `T/partial.rs::partial_result_eligibility_matches_limit_matrix` | ネット、置換表、履歴、実探索、子プロセス | 検出（`search::alphabeta::tests::partial::hard_partial_preserves_completed_values_and_root_tt_only_for_eligible_searches`、`search::alphabeta::tests::partial::partial_root_order_moves_only_previous_best_ahead_of_existing_order`） |
| `GS03-B3` | `A/root.rs::Searcher::order_root_moves` | 前回最善手を先頭へ安定移動する代わりに、先頭と単純に交換して他の手の順序を崩す。 | [`GS03-B3.patch`](patches/GS03-B3.patch) | `T/partial.rs::partial_root_order_moves_only_previous_best_ahead_of_existing_order` | 既定容量の置換表、学習済みネット、ワーカー起動、子プロセス | 生存 |

## GS04

基点で実行するテスト：

- `T/lazy_accumulators.rs::lazy_accumulator_matches_eager_update_once_per_move_across_rules`
- `T/lazy_accumulators.rs::lazy_accumulator_skips_normal_and_qsearch_tt_cutoffs`
- `T/lazy_accumulators.rs::lazy_accumulator_skips_tt_static_eval_when_stand_pat_cuts_off`
- `T/lazy_accumulators.rs::lazy_accumulator_computes_tt_static_eval_parent_before_descending`
- `T/lazy_accumulators.rs::lazy_accumulator_skips_null_tt_cutoff_and_applies_lion_expiry_on_read`

判断のある段と接続：`A/searcher.rs::Searcher::ensure_accumulator`、`A/negamax.rs::Searcher::search_move`、`N/layer_stack.rs::LayerStackNetwork::update_after_move`。

| 変異ID | 箇所（ファイルと関数） | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 変更前の結果 |
|---|---|---|---|---|---|---|
| `GS04-A1` | `A/searcher.rs::Searcher::ensure_accumulator` | 保留手を確定済みにする代わりに、再読時も差分更新を実行する。 | [`GS04-A1.patch`](patches/GS04-A1.patch) | `T/lazy_accumulators.rs::pending_move_updates_accumulator_only_once` | 学習済みネット、既定容量の置換表、子プロセス、フル探索 | 検出（`search::alphabeta::tests::lazy_accumulators::lazy_accumulator_matches_eager_update_once_per_move_across_rules`） |
| `GS04-A2` | `A/searcher.rs::Searcher::ensure_accumulator` | ヌルムーブで失効した先獅子の特徴を差分へ渡す代わりに、先獅子がなかったものとして更新する。 | [`GS04-A2.patch`](patches/GS04-A2.patch) | `T/lazy_accumulators.rs::lazy_accumulator_skips_null_tt_cutoff_and_applies_lion_expiry_on_read` | 学習済みネット、既定容量の置換表、子プロセス、規則別の全合法手走査 | 検出（`search::alphabeta::tests::lazy_accumulators::lazy_accumulator_skips_null_tt_cutoff_and_applies_lion_expiry_on_read`） |
| `GS04-A3` | `N/layer_stack.rs::LayerStackNetwork::update_after_move` | 追加と除去に従ってPSQTを加減する代わりに、着手の差分の符号を逆にする。 | [`GS04-A3.patch`](patches/GS04-A3.patch) | `S/eval/search.rs::move_shape_accumulator_updates_match_full_evaluation_across_rules` | 履歴、置換表、ワーカー起動、実探索、学習済みネット、子プロセス | 検出（`search::alphabeta::tests::lazy_accumulators::lazy_accumulator_matches_eager_update_once_per_move_across_rules`） |
| `GS04-B1` | `A/negamax.rs::Searcher::search_move` | 親の累算値を着手適用前に確定する代わりに、親を保留のまま子を探索する。 | [`GS04-B1.patch`](patches/GS04-B1.patch) | `T/lazy_accumulators.rs::lazy_accumulator_computes_tt_static_eval_parent_before_descending` | 学習済みネット、既定容量の置換表、子プロセス、規則別の全合法手走査 | 検出（`search::alphabeta::tests::lazy_accumulators::lazy_accumulator_computes_tt_static_eval_parent_before_descending`） |
| `GS04-B2` | `A/negamax.rs::Searcher::search_move` | 未評価の子を未計算のまま戻す代わりに、戻す直前に必ず評価の累算値を確定する。 | [`GS04-B2.patch`](patches/GS04-B2.patch) | `T/lazy_accumulators.rs::lazy_accumulator_skips_normal_and_qsearch_tt_cutoffs` | 学習済みネット、既定容量の置換表、子プロセス、規則別の全合法手走査 | 検出（`search::alphabeta::tests::lazy_accumulators::lazy_accumulator_skips_normal_and_qsearch_tt_cutoffs`、`search::alphabeta::tests::lazy_accumulators::lazy_accumulator_skips_tt_static_eval_when_stand_pat_cuts_off`） |

## GS06

基点で実行するテスト：

- `T/team.rs::panicking_worker_stops_and_joins_the_remaining_team_before_propagation`
- `T/history.rs::history_carry_workers_update_their_own_table`
- `T/team.rs::multi_worker_teams_finish_once_and_return_the_shared_table`
- `T/history.rs::history_carry_survives_handle_round_trips_and_ages_once_per_go`

判断のある段と接続：`A/team.rs::run_worker_team`、`A/team.rs::run_search_with_workers`。

| 変異ID | 箇所（ファイルと関数） | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 変更前の結果 |
|---|---|---|---|---|---|---|
| `GS06-A1` | `A/team.rs::run_worker_team` | 補助ワーカーのパニックを全員の回収後に伝播する代わりに、正常な主ワーカーの結果を返す。 | [`GS06-A1.patch`](patches/GS06-A1.patch) | `T/team.rs::panicking_worker_stops_and_joins_the_remaining_team_before_propagation` | ネット、置換表、履歴、実探索、子プロセス | 検出（`search::alphabeta::tests::team::panicking_worker_stops_and_joins_the_remaining_team_before_propagation`） |
| `GS06-A2` | `A/team.rs::run_worker_team` | 補助ワーカーへ対応する番号を渡す代わりに、補助の並びの逆順の番号を渡す。 | [`GS06-A2.patch`](patches/GS06-A2.patch) | `T/history.rs::worker_team_updates_each_workers_own_value_pair` | ネット、置換表、履歴、実探索、子プロセス | 検出（`search::alphabeta::tests::history::history_carry_workers_update_their_own_table`） |
| `GS06-B1` | `A/team.rs::run_search_with_workers` | 同じ番号の捕獲履歴を各ワーカーに束ねる代わりに、捕獲履歴だけ逆順のワーカーから渡す。 | [`GS06-B1.patch`](patches/GS06-B1.patch) | `T/team.rs::threaded_search_routes_each_history_to_its_worker` | 学習済みネット、既定容量の置換表、3人以上の全履歴、子プロセス | 生存 |
| `GS06-B2` | `A/team.rs::run_search_with_workers` | 同じ番号の継続補正を各ワーカーに渡す代わりに、継続補正だけ逆順のワーカーから渡す。 | [`GS06-B2.patch`](patches/GS06-B2.patch) | `T/team.rs::threaded_search_routes_each_history_to_its_worker` | 学習済みネット、既定容量の置換表、3人以上の全履歴、子プロセス | 生存 |
| `GS06-B3` | `A/team.rs::run_search_with_workers` | 同じ番号の通常履歴を各ワーカーに渡す代わりに、通常履歴だけ逆順のワーカーから渡す。 | [`GS06-B3.patch`](patches/GS06-B3.patch) | `T/team.rs::threaded_search_routes_each_history_to_its_worker` | 学習済みネット、既定容量の置換表、3人以上の全履歴、子プロセス | 生存 |

## GS07

基点で実行するテスト：

- `T/history.rs::history_carry_ages_every_worker_once_before_the_first_iteration`
- `T/history.rs::history_carry_survives_handle_round_trips_and_ages_once_per_go`
- `T/capture_history.rs::capture_history_decay_boundaries`
- `T/capture_history.rs::capture_history_decay_preserves_large_values_and_truncates_toward_zero`
- `T/tuning.rs::tuning_parameters_in_isolated_process`（`search-stats,tuning`、`disabled history decay`）
  - 対象の呼び出し：`T/history.rs::zero_decay_clears_history_between_searches`
- `T/tuning.rs::tuning_parameters_in_isolated_process`（`search-stats,tuning`、`disabled capture history decay`）
  - 対象の呼び出し：`T/capture_history.rs::zero_decay_clears_capture_history_between_searches`

判断のある段と接続：`A/capture_history.rs::CaptureHistory::decay`、`A/team.rs::run_search_with_workers`。

| 変異ID | 箇所（ファイルと関数） | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 変更前の結果 |
|---|---|---|---|---|---|---|
| `GS07-A1` | `A/capture_history.rs::CaptureHistory::decay` | 負の積を0へ丸める代わりに、負の無限大へ丸める。 | [`GS07-A1.patch`](patches/GS07-A1.patch) | `T/capture_history.rs::capture_history_decay_preserves_large_values_and_truncates_toward_zero` | ネット、置換表、他の履歴の表、実探索、子プロセス | 検出（`search::alphabeta::tests::capture_history::capture_history_decay_preserves_large_values_and_truncates_toward_zero`、`search::alphabeta::tests::capture_history::capture_history_decay_boundaries`、`search::alphabeta::tests::history::history_carry_ages_every_worker_once_before_the_first_iteration`） |
| `GS07-A2` | `A/team.rs::run_search_with_workers` | 通常履歴を設定した割合で減衰する代わりに、設定値0だけを100%へ置き換えて履歴を保持する。 | [`GS07-A2.patch`](patches/GS07-A2.patch) | `T/history.rs::quiet_history_decay_clears_at_zero` | ネット、置換表、全履歴の確保、実探索、子プロセス | 検出（`search::alphabeta::tests::tuning::tuning_parameters_in_isolated_process`（`disabled history decay`）） |
| `GS07-A3` | `A/team.rs::run_search_with_workers` | 通常履歴の負の減衰値を0方向に丸める代わりに、負の無限大へ丸める。 | [`GS07-A3.patch`](patches/GS07-A3.patch) | `T/history.rs::quiet_history_decay_truncates_negative_values_toward_zero` | ネット、置換表、全履歴の確保、実探索、子プロセス | 検出（`search::alphabeta::tests::history::history_carry_ages_every_worker_once_before_the_first_iteration`） |
| `GS07-B1` | `A/team.rs::run_search_with_workers` | 全ワーカーの捕獲履歴を根の開始時に1回処理する代わりに、主ワーカーだけを処理する。 | [`GS07-B1.patch`](patches/GS07-B1.patch) | `T/history.rs::prepare_root_decays_every_worker_once` | ネット、置換表、実探索、子プロセス、3人以上の全履歴 | 検出（`search::alphabeta::tests::history::history_carry_ages_every_worker_once_before_the_first_iteration`、`search::alphabeta::tests::history::history_carry_survives_handle_round_trips_and_ages_once_per_go`、`search::alphabeta::tests::tuning::tuning_parameters_in_isolated_process`（`disabled capture history decay`）） |
| `GS07-B2` | `A/team.rs::run_search_with_workers` | 共有のpawn履歴を持ち越す代わりに、根の開始時にその表を初期化する。 | [`GS07-B2.patch`](patches/GS07-B2.patch) | `T/history.rs::prepare_root_preserves_shared_history_sentinels` | ネット、置換表、実探索、子プロセス、3人以上の全履歴 | 検出（`search::alphabeta::tests::history::history_carry_ages_every_worker_once_before_the_first_iteration`） |

## GS09

基点で実行するテスト：

- `T/stats.rs::best_move_rank_histogram_counts_each_bucket_and_research_calls`
- `T/stats.rs::fail_low_and_interrupted_nodes_do_not_enter_rank_histogram`

判断のある段と接続：`S/search/stats.rs::SearchStats::record_best_move_rank`、`A/negamax.rs::Searcher::negamax`、`A/negamax.rs::Searcher::search_move`。

| 変異ID | 箇所（ファイルと関数） | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 変更前の結果 |
|---|---|---|---|---|---|---|
| `GS09-A1` | `S/search/stats.rs::SearchStats::record_best_move_rank` | 3番目の手を専用欄で数える代わりに、4番目以降の欄へ足す。 | [`GS09-A1.patch`](patches/GS09-A1.patch) | `S/search/stats/tests.rs::best_move_rank_zero_through_five_use_the_expected_buckets` | ネット、置換表、履歴、実探索、子プロセス | 検出（`search::alphabeta::tests::stats::best_move_rank_histogram_counts_each_bucket_and_research_calls`） |
| `GS09-A2` | `S/search/stats.rs::SearchStats::record_best_move_rank` | αが上がらなかった場合の順位0を集計外にする代わりに、順位1として足す。 | [`GS09-A2.patch`](patches/GS09-A2.patch) | `S/search/stats/tests.rs::best_move_rank_zero_through_five_use_the_expected_buckets` | ネット、置換表、履歴、実探索、子プロセス | 検出（`search::alphabeta::tests::stats::fail_low_and_interrupted_nodes_do_not_enter_rank_histogram`） |
| `GS09-B1` | `A/negamax.rs::Searcher::negamax` | 最善手を実際に探索した手の1始まりの順位で計上する代わりに、0始まりで伝える。 | [`GS09-B1.patch`](patches/GS09-B1.patch) | `T/stats.rs::alpha_improvement_records_the_late_searched_move_rank` | 学習済みネット、既定容量の置換表、子プロセス、順位全域の繰り返し探索 | 検出（`search::alphabeta::tests::stats::best_move_rank_histogram_counts_each_bucket_and_research_calls`） |
| `GS09-B2` | `A/negamax.rs::Searcher::negamax` | 全手走査した場合だけ最善手順位を計上する代わりに、β打ち切りも計上する。 | [`GS09-B2.patch`](patches/GS09-B2.patch) | `T/stats.rs::beta_cutoff_does_not_record_a_best_move_rank` | 学習済みネット、既定容量の置換表、子プロセス、順位全域の繰り返し探索 | 検出（`search::alphabeta::tests::stats::best_move_rank_histogram_counts_each_bucket_and_research_calls`） |
| `GS09-B3` | `A/negamax.rs::Searcher::search_move` | 後の手が零窓でαを超えβに届かなければ全窓で読み直す代わりに、深さ1では読み直さない。 | [`GS09-B3.patch`](patches/GS09-B3.patch) | `T/stats.rs::alpha_improvement_records_the_late_searched_move_rank` | 学習済みネット、既定容量の置換表、子プロセス、順位全域の繰り返し探索 | 検出（`search::alphabeta::tests::stats::best_move_rank_histogram_counts_each_bucket_and_research_calls`） |

## GS10

基点で実行するテスト：

- `T/team.rs::external_stop_takes_priority_over_the_node_limit`
- `T/team.rs::four_worker_node_limit_never_exceeds_the_team_budget`
- `T/handle.rs::immediate_stop_request_finishes_with_a_legal_best_move`

判断のある段と接続：`A/team.rs::SharedSearch::observe_external_stop`、`A/team.rs::SharedSearch::stop`、`A/team.rs::SharedSearch::reserve_node`。

| 変異ID | 箇所（ファイルと関数） | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 変更前の結果 |
|---|---|---|---|---|---|---|
| `GS10-A1` | `A/team.rs::SharedSearch::observe_external_stop` | 外部停止を記録する代わりに、外部停止をノード上限と分類する。 | [`GS10-A1.patch`](patches/GS10-A1.patch) | `T/team.rs::external_stop_takes_priority_in_both_orders` | ネット、置換表、履歴、実探索、子プロセス | 検出（`search::alphabeta::tests::handle::immediate_stop_request_finishes_with_a_legal_best_move`、`search::alphabeta::tests::team::external_stop_takes_priority_over_the_node_limit`） |
| `GS10-A2` | `A/team.rs::SharedSearch::reserve_node` | 上限到達後の予約を拒否する代わりに、ちょうど上限ならさらに1ノードを予約する。 | [`GS10-A2.patch`](patches/GS10-A2.patch) | `T/team.rs::external_stop_takes_priority_in_both_orders` | ネット、置換表、履歴、実探索、子プロセス | 検出（`search::alphabeta::tests::team::four_worker_node_limit_never_exceeds_the_team_budget`） |
| `GS10-B1` | `A/team.rs::SharedSearch::stop` | 既存理由と新しい理由の高い方を保存する代わりに、最後に来た理由で上書きする。 | [`GS10-B1.patch`](patches/GS10-B1.patch) | `T/team.rs::external_stop_takes_priority_in_both_orders` | ネット、置換表、履歴、実探索、子プロセス | 生存 |

## GS11

基点で実行するテスト：

- `T/repetition_tree.rs::repetition_filter_preserves_collisions_nearest_occurrence_and_null_boundary`
- `T/repetition_tree.rs::repetition_filter_matches_linear_scan_on_random_game_positions`
- `T/repetition_tree.rs::article_31_r1_nearest_occurrence_excludes_an_earlier_quiet_move`
- `T/repetition_tree.rs::article_31_r1_cycle_to_post_null_position_starts_after_the_null_move`
- `T/repetition_tree.rs::article_31_r1_attacking_cycle_does_not_match_before_null_move`
- `T/repetition_tree.rs::article_31_r1_snapshot_selects_the_rule_and_r2_r3_keep_draws`
- `T/repetition_prohibition.rs::articles_31_r2_r3_and_23_p2_live_paths_use_repetition_keys_and_tt_keeps_rights`

判断のある段と接続：`A/searcher.rs::Searcher::find_repetition`、`A/negamax.rs::Searcher::search_move`。

| 変異ID | 箇所（ファイルと関数） | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 変更前の結果 |
|---|---|---|---|---|---|---|
| `GS11-A1` | `A/searcher.rs::Searcher::find_repetition` | 履歴の最後の出現を返す代わりに、履歴の最初の出現を返す。 | [`GS11-A1.patch`](patches/GS11-A1.patch) | `T/repetition_tree.rs::repetition_matches_linear_scan_on_fixed_key_sequences` | ネット、置換表、履歴の表、局面生成、実探索、子プロセス | 検出（`search::alphabeta::tests::repetition_tree::article_31_r1_nearest_occurrence_excludes_an_earlier_quiet_move`、`search::alphabeta::tests::repetition_tree::repetition_filter_preserves_collisions_nearest_occurrence_and_null_boundary`、`search::alphabeta::tests::repetition_tree::repetition_filter_matches_linear_scan_on_random_game_positions`） |
| `GS11-A2` | `A/searcher.rs::Searcher::find_repetition` | フィルタを通った履歴のキーを全64ビットで照合する代わりに、下位15ビットだけ照合する。 | [`GS11-A2.patch`](patches/GS11-A2.patch) | `T/repetition_tree.rs::repetition_matches_linear_scan_on_fixed_key_sequences` | ネット、置換表、履歴の表、局面生成、実探索、子プロセス | 検出（`search::alphabeta::tests::repetition_tree::repetition_filter_matches_linear_scan_on_random_game_positions`、`search::alphabeta::tests::repetition_tree::repetition_filter_preserves_collisions_nearest_occurrence_and_null_boundary`） |
| `GS11-B1` | `A/searcher.rs::Searcher::find_repetition` | ヌルムーブ直後の位置を含めて照合する代わりに、その次の位置から照合する。 | [`GS11-B1.patch`](patches/GS11-B1.patch) | `T/repetition_tree.rs::repetition_matches_linear_scan_on_fixed_key_sequences` | ネット、置換表、履歴の表、局面生成、実探索、子プロセス | 検出（`search::alphabeta::tests::repetition_tree::article_31_r1_cycle_to_post_null_position_starts_after_the_null_move`、`search::alphabeta::tests::repetition_tree::repetition_filter_matches_linear_scan_on_random_game_positions`、`search::alphabeta::tests::repetition_tree::repetition_filter_preserves_collisions_nearest_occurrence_and_null_boundary`） |
| `GS11-B2` | `A/negamax.rs::Searcher::search_move` | R2/R3の局面同一性に専用の反復キーを使う代わりに、置換表用のキーを渡す。 | [`GS11-B2.patch`](patches/GS11-B2.patch) | `T/repetition_prohibition.rs::articles_31_r2_r3_and_23_p2_live_paths_use_repetition_keys_and_tt_keeps_rights` | 学習済みネット、既定容量の置換表、子プロセス | 検出（`search::alphabeta::tests::repetition_prohibition::articles_31_r2_r3_and_23_p2_live_paths_use_repetition_keys_and_tt_keeps_rights`） |
| `GS11-B3` | `A/searcher.rs::Searcher::find_repetition` | 経路の一致を優先する代わりに、対局履歴にあれば経路の一致を無視する。 | [`GS11-B3.patch`](patches/GS11-B3.patch) | `T/repetition_tree.rs::repetition_matches_linear_scan_on_fixed_key_sequences` | ネット、置換表、履歴の表、局面生成、実探索、子プロセス | 検出（`search::alphabeta::tests::repetition_tree::article_31_r1_nearest_occurrence_excludes_an_earlier_quiet_move`、`search::alphabeta::tests::repetition_tree::repetition_filter_matches_linear_scan_on_random_game_positions`、`search::alphabeta::tests::repetition_tree::repetition_filter_preserves_collisions_nearest_occurrence_and_null_boundary`） |

## GS12

基点で実行するテスト：

- `T/improving.rs::improving_compares_stored_evaluations_across_null_moves`
- `T/improving.rs::futility_pruning_is_independent_of_improving`

判断のある段と接続：`A/pruning.rs::is_improving`、`A/negamax.rs::Searcher::improving`、`A/negamax.rs::Searcher::negamax`。

| 変異ID | 箇所（ファイルと関数） | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 変更前の結果 |
|---|---|---|---|---|---|---|
| `GS12-A1` | `A/pruning.rs::is_improving` | 2手前より大きい場合だけ良化とみなす代わりに、評価値が等しい場合も良化とみなす。 | [`GS12-A1.patch`](patches/GS12-A1.patch) | `T/improving.rs::improving_requires_a_strictly_greater_evaluation` | ネット、置換表、履歴、局面、実探索、子プロセス | 検出（`search::alphabeta::tests::improving::futility_pruning_is_independent_of_improving`、`search::alphabeta::tests::improving::improving_compares_stored_evaluations_across_null_moves`） |
| `GS12-B1` | `A/negamax.rs::Searcher::improving` | 同じ手番の2手前を読む代わりに、相手手番の1手前を読む。 | [`GS12-B1.patch`](patches/GS12-B1.patch) | `T/improving.rs::improving_reads_exactly_the_two_plies_earlier_slot` | ネット、置換表、履歴、実探索、子プロセス | 検出（`search::alphabeta::tests::improving::futility_pruning_is_independent_of_improving`、`search::alphabeta::tests::improving::improving_compares_stored_evaluations_across_null_moves`） |
| `GS12-B2` | `A/negamax.rs::Searcher::negamax` | ヌルムーブ後にも現在の補正付き評価を保存する代わりに、その部分木の評価を保存しない。 | [`GS12-B2.patch`](patches/GS12-B2.patch) | `T/improving.rs::static_evaluation_is_saved_on_the_null_move_path` | 学習済みネット、既定容量の置換表、子プロセス | 生存 |

## GS16

基点で実行するテスト：

- `T/time.rs::ponder_bonus_adds_one_quarter_with_floor_and_hard_cap`
- `T/time.rs::deadline_gate_is_strict_regardless_of_ponder_hit_or_stability`
- `T/time.rs::deadline_searches_start_iterations_before_the_deadline`
- `T/ponder.rs::ponder_sets_mark_after_worker_count_rebuild`
- `T/tuning.rs::tuning_parameters_in_isolated_process`（`search-stats,tuning`、`time instability integration`）
  - 対象の呼び出し：`T/time.rs::initial_previous_time_reduction_controls_the_first_scaled_budget`
- `T/tuning.rs::tuning_parameters_in_isolated_process`（`search-stats,tuning`、`ponder bonus integration`）
  - 対象の呼び出し：`T/time.rs::ponder_bonus_requires_a_marked_normal_zero_byoyomi_clock`
  - 対象の呼び出し：`T/time.rs::ponder_bonus_excludes_hit_ponder_movetime_and_byoyomi_period`

判断のある段と接続：`A/time.rs::InstabilityScaling::new`、`A/team.rs::run_search_with_workers`、`A/deepening.rs::IterationBudgets::can_start_next_iteration`、`A/team.rs::uses_instability_scaling`。

| 変異ID | 箇所（ファイルと関数） | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 変更前の結果 |
|---|---|---|---|---|---|---|
| `GS16-A1` | `A/time.rs::InstabilityScaling::new` | 前回の短縮率を反復の時間計算へ使う代わりに、短縮率を常に中立値1000に戻す。 | [`GS16-A1.patch`](patches/GS16-A1.patch) | `T/time.rs::effective_time_budget_carries_previous_time_reduction` | ネット、置換表、履歴、実探索、子プロセス | 検出（`search::alphabeta::tests::tuning::tuning_parameters_in_isolated_process`（`time instability integration`）） |
| `GS16-B1` | `A/team.rs::run_search_with_workers` | 先読みとして開始した探索を加算の対象外にする代わりに、既に先読み印があれば現在も先読みである探索へ加算する。 | [`GS16-B1.patch`](patches/GS16-B1.patch) | `T/time.rs::effective_time_budget_checks_ponder_bonus_eligibility` | ネット、置換表、履歴、実探索、子プロセス | 検出（`search::alphabeta::tests::tuning::tuning_parameters_in_isolated_process`（`ponder bonus integration`）） |
| `GS16-B2` | `A/deepening.rs::IterationBudgets::can_start_next_iteration` | 締切予算を実際の反復継続へ使う代わりに、締切方式の反復を常に開始可能とする。 | [`GS16-B2.patch`](patches/GS16-B2.patch) | `T/time.rs::deadline_worker_does_not_begin_an_iteration_past_its_budget` | 学習済みネット、既定容量の置換表、子プロセス、実時間待機 | 生存 |
| `GS16-B3` | `A/team.rs::uses_instability_scaling` | 秒読みが0の時計だけを加算と伸縮の対象にする代わりに、持ち時間が残った正の秒読み付き時計も対象にする。 | [`GS16-B3.patch`](patches/GS16-B3.patch) | `T/time.rs::effective_time_budget_checks_ponder_bonus_eligibility` | ネット、置換表、履歴、実探索、子プロセス | 検出（`search::alphabeta::tests::tuning::tuning_parameters_in_isolated_process`（`ponder bonus integration`）） |

## GS17

基点で実行するテスト：

- `T/ponder.rs::ponderhit_records_only_the_first_notification_even_before_worker_start`
- `T/handle.rs::dropping_search_handle_requests_stop_and_joins_the_thread`
- `T/handle.rs::search_handle_join_returns_the_coordinator_panic`
- `T/handle.rs::join_returns_the_transposition_table_for_reuse`

判断のある段と接続：`S/search/handle.rs::record_ponderhit`、`S/search/handle.rs::SearchHandle::drop`、`S/search/handle.rs::SearchHandle::spawn`。

| 変異ID | 箇所（ファイルと関数） | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 変更前の結果 |
|---|---|---|---|---|---|---|
| `GS17-A1` | `S/search/handle.rs::record_ponderhit` | 最初の先読み通知だけを採用する代わりに、通常探索を除いて2回目以降の通知も上書きする。 | [`GS17-A1.patch`](patches/GS17-A1.patch) | `T/ponder.rs::spawned_ponder_handle_records_only_the_first_notification` | ネット、置換表、履歴、実探索、子プロセス | 検出（`search::alphabeta::tests::ponder::ponderhit_records_only_the_first_notification_even_before_worker_start`） |
| `GS17-A2` | `S/search/handle.rs::SearchHandle::drop` | Dropで停止を要求してスレッドをjoinする代わりに、停止だけを要求して待たない。 | [`GS17-A2.patch`](patches/GS17-A2.patch) | `T/handle.rs::dropping_search_handle_requests_stop_and_joins_the_thread` | ネット、置換表、履歴、実探索、子プロセス | 検出（`search::alphabeta::tests::handle::dropping_search_handle_requests_stop_and_joins_the_thread`） |
| `GS17-B1` | `S/search/handle.rs::SearchHandle::spawn` | 先読みだけ未的中で起動する代わりに、先読みも通常探索と同じ的中済み時刻0で起動する。 | [`GS17-B1.patch`](patches/GS17-B1.patch) | `T/ponder.rs::spawned_handles_begin_with_the_correct_hit_state` | ネット、置換表、履歴、実探索、子プロセス | 生存 |
| `GS17-B2` | `S/search/handle.rs::SearchHandle::spawn` | ハンドルとワーカーに同じ先読み時刻を持たせる代わりに、起動時に値を複製して以後の通知をワーカーへ伝えない。 | [`GS17-B2.patch`](patches/GS17-B2.patch) | `T/ponder.rs::spawned_worker_observes_the_handle_hit_notification` | ネット、置換表、履歴、実探索、子プロセス | 生存 |

## GS18

基点で実行するテスト：

- `T/network.rs::ambiguous_prince_candidates_are_rejected_at_all_search_entries`
- `S/eval/nnue/network/tests.rs::simple_rejects_missing_or_ambiguous_anchors_without_panicking`
- `S/eval/nnue/input/tests.rs::article_20_anchor_errors_and_root_candidate_checks`

判断のある段と接続：`S/eval/nnue/input/half_kp_vm.rs::HalfKpVm::context`、`S/eval/nnue/input/half_kp_vm.rs::HalfKpVm::check_search_root`、`S/search/handle.rs::search`、`A/team.rs::run_search_on_current_thread`、`A/engine.rs::Engine::start`、`N/mod.rs::Network::check_search_root`、`N/mod.rs::Network::evaluate_for`。

| 変異ID | 箇所（ファイルと関数） | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 変更前の結果 |
|---|---|---|---|---|---|---|
| `GS18-A1` | `S/eval/nnue/input/half_kp_vm.rs::HalfKpVm::context` | 王なしで太子2枚を検出した場合に複数太子と分類する代わりに、王駒欠落と分類する。 | [`GS18-A1.patch`](patches/GS18-A1.patch) | `S/eval/nnue/input/tests.rs::article_20_anchor_errors_and_root_candidate_checks` | ネット、置換表、履歴、実探索、子プロセス | 検出（`eval::nnue::input::tests::article_20_anchor_errors_and_root_candidate_checks`、`eval::nnue::network::tests::simple_rejects_missing_or_ambiguous_anchors_without_panicking`） |
| `GS18-A2` | `S/eval/nnue/input/half_kp_vm.rs::HalfKpVm::check_search_root` | 太子と未成酔象の合計で将来の候補を数える代わりに、既に盤上にいる太子だけを数える。 | [`GS18-A2.patch`](patches/GS18-A2.patch) | `S/eval/nnue/input/tests.rs::article_20_anchor_errors_and_root_candidate_checks` | ネット、置換表、履歴、実探索、子プロセス | 検出（`eval::nnue::input::tests::article_20_anchor_errors_and_root_candidate_checks`、`search::alphabeta::tests::network::ambiguous_prince_candidates_are_rejected_at_all_search_entries`） |
| `GS18-A3` | `S/eval/nnue/input/half_kp_vm.rs::HalfKpVm::check_search_root` | 王が2枚なら拒否する代わりに、王が3枚になるまで受理する。 | [`GS18-A3.patch`](patches/GS18-A3.patch) | `S/eval/nnue/input/tests.rs::article_20_anchor_errors_and_root_candidate_checks` | ネット、置換表、履歴、実探索、子プロセス | 検出（`eval::nnue::input::tests::article_20_anchor_errors_and_root_candidate_checks`） |
| `GS18-B1` | `S/search/handle.rs::search` | 同期入口で根エラーを返す代わりに、検査結果を捨てて探索へ進む。 | [`GS18-B1.patch`](patches/GS18-B1.patch) | `T/network.rs::synchronous_search_propagates_an_unsupported_root` | 学習済みネット、既定容量の置換表、子プロセス、拒否時の実探索 | 検出（`search::alphabeta::tests::network::ambiguous_prince_candidates_are_rejected_at_all_search_entries`） |
| `GS18-B2` | `A/team.rs::run_search_on_current_thread` | 現在スレッドの入口で根エラーを返す代わりに、検査結果を捨てて探索へ進む。 | [`GS18-B2.patch`](patches/GS18-B2.patch) | `T/network.rs::current_thread_search_propagates_an_unsupported_root` | 学習済みネット、既定容量の置換表、子プロセス、拒否時の実探索 | 検出（`search::alphabeta::tests::network::ambiguous_prince_candidates_are_rejected_at_all_search_entries`） |
| `GS18-B3` | `A/engine.rs::Engine::start` | 非同期入口の根エラーをUnsupportedRootとして返す代わりに、未準備と分類する。 | [`GS18-B3.patch`](patches/GS18-B3.patch) | `T/network.rs::background_search_propagates_an_unsupported_root` | 学習済みネット、既定容量の置換表、重みファイル往復、子プロセス、拒否時の実探索 | 検出（`search::alphabeta::tests::network::ambiguous_prince_candidates_are_rejected_at_all_search_entries`） |
| `GS18-B4` | `N/mod.rs::Network::check_search_root` | 王駒の一意性をSimpleだけに要求する代わりに、A型のLayerStackにも要求する。 | [`GS18-B4.patch`](patches/GS18-B4.patch) | `T/network.rs::layer_stack_accepts_a_root_without_unique_half_kp_anchors` | Simpleのネット、学習済みネット、既定容量の置換表、子プロセス | 検出（`search::alphabeta::tests::network::ambiguous_prince_candidates_are_rejected_at_all_search_entries`） |
| `GS18-B5` | `N/mod.rs::Network::evaluate_for` | Simpleの評価入口で王駒エラーの型を保持する代わりに、全てを欠落と分類する。 | [`GS18-B5.patch`](patches/GS18-B5.patch) | `N/tests.rs::simple_evaluation_propagates_a_typed_anchor_error` | 置換表、履歴、実探索、重みファイル往復、学習済みネット、子プロセス | 検出（`eval::nnue::network::tests::simple_rejects_missing_or_ambiguous_anchors_without_panicking`） |

## GS20

基点で実行するテスト：

- `N/tests/format.rs::header_rejections_distinguish_all_causes`
- `N/tests/format.rs::file_loading_enforces_leb_ranges_accumulator_bounds_and_mirror_sharing`
- `N/tests/format.rs::leb128_encodes_and_decodes_exact_signed_vectors`
- `N/tests/format.rs::truncation_at_every_section_and_hash_padding_psqt_rejections`

判断のある段と接続：`N/mod.rs::read_header`、`N/leb128.rs::decode`、`N/layer_stack.rs::LayerStackNetwork::decode`、`N/mod.rs::validate_ft`。

| 変異ID | 箇所（ファイルと関数） | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 変更前の結果 |
|---|---|---|---|---|---|---|
| `GS20-A1` | `N/mod.rs::read_header` | 長さ16,385のアーキテクチャをサイズエラーで拒否する代わりに、ヘッダ本体の解釈へ進む。 | [`GS20-A1.patch`](patches/GS20-A1.patch) | `N/tests/format.rs::header_only_rejections_distinguish_all_causes` | ネット全体、FT配列、置換表、履歴、探索、子プロセス | 検出（`eval::nnue::network::tests::format::header_rejections_distinguish_all_causes`） |
| `GS20-A2` | `N/mod.rs::read_header` | ネットの識別ハッシュが異なればHashエラーを返す代わりに、その欄を検査しない。 | [`GS20-A2.patch`](patches/GS20-A2.patch) | `N/tests/format.rs::header_only_rejections_distinguish_all_causes` | ネット全体、FT配列、置換表、履歴、探索、子プロセス | 検出（`eval::nnue::network::tests::format::header_rejections_distinguish_all_causes`） |
| `GS20-A3` | `N/leb128.rs::decode` | i16の範囲外をLebRangeで拒否する代わりに、下位16ビットへ切り詰めて受理する。 | [`GS20-A3.patch`](patches/GS20-A3.patch) | `N/tests/format.rs::leb128_short_blocks_check_ranges_and_counts` | ネット、置換表、履歴、探索、子プロセス | 検出（`eval::nnue::network::tests::format::file_loading_enforces_leb_ranges_accumulator_bounds_and_mirror_sharing`） |
| `GS20-A4` | `N/leb128.rs::decode` | 整数を必要個数読めなければLebCountを返す代わりに、途中切れと分類する。 | [`GS20-A4.patch`](patches/GS20-A4.patch) | `N/tests/format.rs::leb128_short_blocks_check_ranges_and_counts` | ネット、置換表、履歴、探索、子プロセス | 検出（`eval::nnue::network::tests::format::file_loading_enforces_leb_ranges_accumulator_bounds_and_mirror_sharing`） |
| `GS20-A5` | `N/leb128.rs::decode` | 10バイト目の符号拡張が不正な値をLebOverflowで拒否する代わりに、LebRangeと誤分類する。 | [`GS20-A5.patch`](patches/GS20-A5.patch) | `N/tests/format.rs::leb128_short_blocks_check_tenth_byte` | ネット、置換表、履歴、探索、子プロセス | 検出（`eval::nnue::network::tests::format::file_loading_enforces_leb_ranges_accumulator_bounds_and_mirror_sharing`） |
| `GS20-A6` | `N/mod.rs::read_header` | 不正なUTF-8のアーキテクチャをUTF-8エラーにする代わりに、長さエラーと分類する。 | [`GS20-A6.patch`](patches/GS20-A6.patch) | `N/tests/format.rs::header_only_rejections_distinguish_all_causes` | ネット全体、FT配列、置換表、履歴、探索、子プロセス | 検出（`eval::nnue::network::tests::format::header_rejections_distinguish_all_causes`） |
| `GS20-A7` | `N/leb128.rs::decode` | 復号後に短いブロックに余ったバイトも拒否する代わりに、余りを無視する。 | [`GS20-A7.patch`](patches/GS20-A7.patch) | `N/tests/format.rs::leb128_short_blocks_check_ranges_and_counts` | ネット、置換表、履歴、探索、子プロセス | 検出（`eval::nnue::network::tests::format::file_loading_enforces_leb_ranges_accumulator_bounds_and_mirror_sharing`） |
| `GS20-A8` | `N/leb128.rs::decode` | 圧縮バイト数が個数の3倍を超えれば拒否する代わりに、3倍より1バイト多くても読もうとする。 | [`GS20-A8.patch`](patches/GS20-A8.patch) | `N/tests/format.rs::leb128_short_blocks_check_ranges_and_counts` | ネット、置換表、履歴、探索、子プロセス | 検出（`eval::nnue::network::tests::format::file_loading_enforces_leb_ranges_accumulator_bounds_and_mirror_sharing`） |
| `GS20-B1` | `N/layer_stack.rs::LayerStackNetwork::decode` | 本体の末尾に余分なバイトがあれば拒否する代わりに、LayerStackの本体の後ろを無視する。 | [`GS20-B1.patch`](patches/GS20-B1.patch) | `N/tests/format.rs::full_body_rejects_three_trailing_bytes` | 実寸の幅、学習済みネット、置換表、履歴、探索、子プロセス | 検出（`eval::nnue::network::tests::format::header_rejections_distinguish_all_causes`） |
| `GS20-B2` | `N/layer_stack.rs::LayerStackNetwork::decode` | FT重みのLEBエラーを重みの区画名で返す代わりに、バイアスの区画名で返す。 | [`GS20-B2.patch`](patches/GS20-B2.patch) | `N/tests/format.rs::full_decode_preserves_ft_section_error_identity` | 実寸の幅、学習済みネット、置換表、履歴、探索、子プロセス | 検出（`eval::nnue::network::tests::format::file_loading_enforces_leb_ranges_accumulator_bounds_and_mirror_sharing`、`eval::nnue::network::tests::format::truncation_at_every_section_and_hash_padding_psqt_rejections`） |
| `GS20-B3` | `N/layer_stack.rs::LayerStackNetwork::decode` | 復号したFTバイアスをそのまま検証する代わりに、後半を前半で上書きしてミラー違反を隠す。 | [`GS20-B3.patch`](patches/GS20-B3.patch) | `N/tests/format.rs::full_decode_rejects_mirror_mismatch` | 実寸の幅、学習済みネット、置換表、履歴、探索、子プロセス | 検出（`eval::nnue::network::tests::format::file_loading_enforces_leb_ranges_accumulator_bounds_and_mirror_sharing`） |
| `GS20-B4` | `N/mod.rs::validate_ft` | 32768を超過として拒否する代わりに、その値まで受理する。 | [`GS20-B4.patch`](patches/GS20-B4.patch) | `N/tests/format.rs::full_decode_rejects_accumulator_bound_violation` | 実寸の幅、学習済みネット、置換表、履歴、探索、子プロセス | 検出（`eval::nnue::network::tests::format::file_loading_enforces_leb_ranges_accumulator_bounds_and_mirror_sharing`） |

## GS21

基点で実行するテスト：

- `N/tests/format.rs::constructor_rejects_lengths_ranges_and_mirror_violations`
- `N/tests/format.rs::simple_constructor_validates_every_parameter_and_extreme_valid_values`

判断のある段と接続：`N/mod.rs::check_width`、`N/mod.rs::check_scale`、`N/simple.rs::SimpleNetwork::new`。

| 変異ID | 箇所（ファイルと関数） | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 変更前の結果 |
|---|---|---|---|---|---|---|
| `GS21-A1` | `N/mod.rs::check_width` | 偶数幅1024を受理する代わりに、1024を上限外とする。 | [`GS21-A1.patch`](patches/GS21-A1.patch) | `N/tests/format.rs::width_and_scale_accept_their_scalar_boundaries` | ネット、FT配列、置換表、履歴、探索、子プロセス | 検出（`eval::nnue::network::tests::format::simple_constructor_validates_every_parameter_and_extreme_valid_values`） |
| `GS21-A2` | `N/mod.rs::check_width` | 範囲内でも奇数幅は拒否する代わりに、範囲だけを検査する。 | [`GS21-A2.patch`](patches/GS21-A2.patch) | `N/tests/format.rs::width_and_scale_accept_their_scalar_boundaries` | ネット、FT配列、置換表、履歴、探索、子プロセス | 検出（`eval::nnue::network::tests::format::constructor_rejects_lengths_ranges_and_mirror_violations`、`eval::nnue::network::tests::format::simple_constructor_validates_every_parameter_and_extreme_valid_values`） |
| `GS21-B1` | `N/mod.rs::check_scale` | 最小の正の除数1を受理する代わりに、除数1も非正数と同じく拒否する。 | [`GS21-B1.patch`](patches/GS21-B1.patch) | `N/tests/format.rs::width_and_scale_accept_their_scalar_boundaries` | ネット、FT配列、置換表、履歴、探索、子プロセス | 生存 |
| `GS21-B2` | `N/simple.rs::SimpleNetwork::new` | 除数を先に検査する代わりに、後続の配列の形と範囲を検査してから除数を拒否する。 | [`GS21-B2.patch`](patches/GS21-B2.patch) | `N/tests/format.rs::constructors_reject_invalid_scalars_before_reading_arrays` | FT配列、ネット、置換表、履歴、探索、子プロセス | 生存 |
| `GS21-B3` | `N/simple.rs::SimpleNetwork::new` | SimpleのL1の入力寸法を両視点分で検査する代わりに、片側分の幅で検査する。 | [`GS21-B3.patch`](patches/GS21-B3.patch) | `N/tests/format.rs::small_valid_network_checks_dense_array_dimensions` | 実寸の幅、学習済みネット、置換表、履歴、探索、子プロセス | 検出（`eval::nnue::network::tests::format::constructor_rejects_lengths_ranges_and_mirror_violations`、`eval::nnue::network::tests::format::simple_constructor_validates_every_parameter_and_extreme_valid_values`） |

## GS22

基点で実行するテスト：

- `P/tests.rs::decode_rejects_invalid_fm_parameters`
- `S/eval/pst/tests.rs::decode_rejects_inconsistent_royal_values`
- `S/eval/pst/tests.rs::decode_rejects_out_of_range_piece_values`
- `S/eval/pst/tests.rs::stored_piece_values_are_validated_independently_of_weights`
- `S/eval/pst/tests.rs::checksum_covers_both_endpoints_and_piece_values`
- `P/tests.rs::v3_rejects_invalid_length_and_checksum`

判断のある段と接続：`P/fm.rs::Fm::decode`、`P/format.rs::validate_piece_value`、`P/format.rs::validate_piece_values`、`P/format.rs::Pst::decode`。

| 変異ID | 箇所（ファイルと関数） | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 変更前の結果 |
|---|---|---|---|---|---|---|
| `GS22-A1` | `P/fm.rs::Fm::decode` | 指数30まで許す代わりに、31も許す。 | [`GS22-A1.patch`](patches/GS22-A1.patch) | `P/fm.rs::fm_header_distinguishes_exponent_and_sign_errors` | 埋め込み、実寸MNPT、実ファイル、探索、子プロセス | 検出（`eval::pst::tests::fm_tests::decode_rejects_invalid_fm_parameters`） |
| `GS22-A2` | `P/fm.rs::Fm::decode` | 符号は−1と1だけ許す代わりに、0も許す。 | [`GS22-A2.patch`](patches/GS22-A2.patch) | `P/fm.rs::fm_header_distinguishes_exponent_and_sign_errors` | 埋め込み、実寸MNPT、実ファイル、探索、子プロセス | 検出（`eval::pst::tests::fm_tests::decode_rejects_invalid_fm_parameters`） |
| `GS22-A3` | `P/format.rs::validate_piece_value` | 盤上に現れる非王駒の価値0を拒否する代わりに、0も許す。 | [`GS22-A3.patch`](patches/GS22-A3.patch) | `P/tests.rs::piece_value_array_distinguishes_range_nonpositive_and_royal_errors` | 埋め込み、MNPT符号化、実ファイル、探索、子プロセス | 検出（`eval::pst::tests::stored_piece_values_are_validated_independently_of_weights`） |
| `GS22-A4` | `P/format.rs::validate_piece_values` | どちらの王駒も最高の非王駒価値と歩兵価値の和に等しいことを要求する代わりに、歩兵価値を足さない。 | [`GS22-A4.patch`](patches/GS22-A4.patch) | `P/tests.rs::piece_value_array_distinguishes_range_nonpositive_and_royal_errors` | 埋め込み、MNPT符号化、実ファイル、探索、子プロセス | 検出（`eval::pst::tests::checksum_covers_both_endpoints_and_piece_values`、`eval::pst::tests::decode_rejects_inconsistent_royal_values`、`eval::pst::tests::fm_tests::decode_rejects_invalid_fm_parameters`、`eval::pst::tests::stored_piece_values_are_validated_independently_of_weights`） |
| `GS22-A5` | `P/format.rs::validate_piece_values` | 駒価値の明示上限を超える欄は拒否する代わりに、上限を1超えた値まで許す。 | [`GS22-A5.patch`](patches/GS22-A5.patch) | `P/tests.rs::piece_value_array_distinguishes_range_nonpositive_and_royal_errors` | 埋め込み、MNPT符号化、実ファイル、探索、子プロセス | 検出（`eval::pst::tests::decode_rejects_out_of_range_piece_values`） |
| `GS22-A6` | `P/format.rs::Pst::decode` | 外側でFMのランクを先に拒否する代わりに、不正な小さいランクをサイズ判定に回す。 | [`GS22-A6.patch`](patches/GS22-A6.patch) | `P/tests.rs::decode_rejects_invalid_fm_rank_before_reading_the_body` | FM埋め込み、実寸MNPT、実ファイル、探索、子プロセス | 検出（`eval::pst::tests::fm_tests::decode_rejects_invalid_fm_parameters`） |
| `GS22-B1` | `P/format.rs::Pst::decode` | 外側の検査和を照合する代わりに、不一致でも読み進める。 | [`GS22-B1.patch`](patches/GS22-B1.patch) | `P/tests.rs::checksum_covers_both_endpoints_and_piece_values` | FM埋め込み、本番の重み、実ファイル、探索、子プロセス | 検出（`eval::pst::tests::checksum_covers_both_endpoints_and_piece_values`、`eval::pst::tests::fm_tests::v3_rejects_invalid_length_and_checksum`） |
| `GS22-B2` | `P/format.rs::Pst::decode` | 格納された駒価値を正しい状態番号で復号する代わりに、全欄を1つずらして別の駒の値を渡す。 | [`GS22-B2.patch`](patches/GS22-B2.patch) | `P/tests.rs::full_decode_reports_invalid_values_for_the_correct_piece_state` | FM埋め込み、本番の重み、実ファイル、探索、子プロセス | 検出（`eval::pst::tests::checksum_covers_both_endpoints_and_piece_values`、`eval::pst::tests::decode_rejects_inconsistent_royal_values`、`eval::pst::tests::decode_rejects_out_of_range_piece_values`、`eval::pst::tests::stored_piece_values_are_validated_independently_of_weights`、`eval::pst::tests::fm_tests::decode_rejects_invalid_fm_parameters`） |
| `GS22-B3` | `P/format.rs::Pst::decode` | チェックサムが正しいだけでは駒価値表を受理しない契約を変え、表の検証を呼ばずに受理する。 | [`GS22-B3.patch`](patches/GS22-B3.patch) | `P/tests.rs::full_decode_reports_invalid_values_for_the_correct_piece_state` | FM埋め込み、本番の重み、実ファイル、探索、子プロセス | 検出（`eval::pst::tests::decode_rejects_inconsistent_royal_values`、`eval::pst::tests::decode_rejects_out_of_range_piece_values`、`eval::pst::tests::stored_piece_values_are_validated_independently_of_weights`） |

## GS23

基点で実行するテスト：

- `P/fm.rs::full_scale_correction_truncates_signed_examples`
- `P/fm.rs::increasing_exponent_quarters_signed_correction`
- `P/fm.rs::pair_correction_truncates_toward_zero_for_every_exponent`
- `P/fm.rs::section_round_trip_preserves_every_embedding_and_signed_self_term`
- `P/fm.rs::extreme_inputs_do_not_overflow`

判断のある段と接続：`P/fm.rs::Fm::correction`、`P/fm.rs::scaled_correction`、`P/fm.rs::Fm::numerator`、`P/fm.rs::Fm::decode`。

| 変異ID | 箇所（ファイルと関数） | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 変更前の結果 |
|---|---|---|---|---|---|---|
| `GS23-A1` | `P/fm.rs::Fm::correction`、`P/fm.rs::scaled_correction` | 負の商の端数を0へ丸める代わりに、負の無限大へ丸める。 | [`GS23-A1.patch`](patches/GS23-A1.patch) | `P/fm.rs::fixed_accumulator_correction_truncates_signed_fractions_toward_zero` | 埋め込み、MNPT符号化、実ファイル、探索、子プロセス | 検出（`eval::pst::fm::tests::full_scale_correction_truncates_signed_examples`、`eval::pst::fm::tests::increasing_exponent_quarters_signed_correction`、`eval::pst::fm::tests::pair_correction_truncates_toward_zero_for_every_exponent`、`eval::pst::fm::tests::section_round_trip_preserves_every_embedding_and_signed_self_term`） |
| `GS23-A2` | `P/fm.rs::Fm::correction`、`P/fm.rs::scaled_correction` | 指数が1増すと分母を4倍にする代わりに、分母を2倍にする。 | [`GS23-A2.patch`](patches/GS23-A2.patch) | `P/fm.rs::fixed_accumulator_correction_obeys_all_exponents` | 埋め込み、MNPT符号化、実ファイル、探索、子プロセス | 検出（`eval::pst::fm::tests::full_scale_correction_truncates_signed_examples`、`eval::pst::fm::tests::increasing_exponent_quarters_signed_correction`、`eval::pst::fm::tests::pair_correction_truncates_toward_zero_for_every_exponent`、`eval::pst::fm::tests::section_round_trip_preserves_every_embedding_and_signed_self_term`） |
| `GS23-A3` | `P/fm.rs::Fm::numerator` | 自己相互作用の和を引く代わりに、自己項を2駒間の補正へ混ぜる。 | [`GS23-A3.patch`](patches/GS23-A3.patch) | `P/fm.rs::fixed_accumulator_correction_subtracts_self_terms` | 埋め込み、MNPT符号化、実ファイル、探索、子プロセス | 検出（`eval::pst::fm::tests::full_scale_correction_truncates_signed_examples`、`eval::pst::fm::tests::extreme_inputs_do_not_overflow`、`eval::pst::fm::tests::pair_correction_truncates_toward_zero_for_every_exponent`、`eval::pst::fm::tests::section_round_trip_preserves_every_embedding_and_signed_self_term`） |
| `GS23-B1` | `P/fm.rs::Fm::numerator` | 次元ごとに符号を使う代わりに、すべての次元で先頭の符号を使う。 | [`GS23-B1.patch`](patches/GS23-B1.patch) | `P/fm.rs::fixed_accumulator_correction_applies_each_dimension_sign` | 埋め込み、MNPT符号化、実ファイル、探索、子プロセス | 生存 |
| `GS23-B2` | `P/fm.rs::Fm::decode` | 埋め込みをファイル上の次元順に復号する代わりに、各行の次元の順序を反転させる。 | [`GS23-B2.patch`](patches/GS23-B2.patch) | `P/fm.rs::section_round_trip_preserves_every_embedding_and_signed_self_term` | 探索器、置換表、履歴、学習済みネット、実ファイル、子プロセス | 検出（`eval::pst::fm::tests::section_round_trip_preserves_every_embedding_and_signed_self_term`） |

## GS25

基点で実行するテスト：

- `S/search/mcts/engine/tests.rs::inference_boundary_batches_queries_and_preserves_raw_logits_and_query_order`
- `S/search/mcts/engine/tests.rs::inference_options_accept_boundaries_and_map_backends_without_fallback`

判断のある段と接続：`S/search/mcts/engine.rs::Engine::evaluate`、`S/search/searcher.rs::Searcher::evaluate`。

| 変異ID | 箇所（ファイルと関数） | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 変更前の結果 |
|---|---|---|---|---|---|---|
| `GS25-A1` | `S/search/mcts/engine.rs::Engine::evaluate` | 律速のバッチ上限に従う代わりに、呼び出しごとに全問い合わせを1バッチへ渡す。 | [`GS25-A1.patch`](patches/GS25-A1.patch) | `S/search/mcts/engine/tests.rs::inference_boundary_batches_queries_and_preserves_raw_logits_and_query_order` | αβ探索器、履歴、置換表、実推論ランタイム、探索、子プロセス | 検出（`search::mcts::engine::tests::inference_options_accept_boundaries_and_map_backends_without_fallback`、`search::mcts::engine::tests::inference_boundary_batches_queries_and_preserves_raw_logits_and_query_order`） |
| `GS25-A2` | `S/search/mcts/engine.rs::Engine::evaluate` | 投入順で各バッチを評価する代わりに、バッチの順序を反転する。 | [`GS25-A2.patch`](patches/GS25-A2.patch) | `S/search/mcts/engine/tests.rs::inference_boundary_batches_queries_and_preserves_raw_logits_and_query_order` | αβ探索器、履歴、置換表、実推論ランタイム、探索、子プロセス | 検出（`search::mcts::engine::tests::inference_boundary_batches_queries_and_preserves_raw_logits_and_query_order`、`search::mcts::engine::tests::inference_options_accept_boundaries_and_map_backends_without_fallback`） |
| `GS25-B1` | `S/search/searcher.rs::Searcher::evaluate` | αβ探索器では非対応と分類する代わりに、未準備と分類する。 | [`GS25-B1.patch`](patches/GS25-B1.patch) | `S/search/searcher.rs::alpha_beta_inference_is_unsupported_even_for_empty_queries` | 新規の重いαβ探索器、ネット、置換表、実推論、探索、子プロセス | 検出（`search::mcts::engine::tests::inference_boundary_batches_queries_and_preserves_raw_logits_and_query_order`） |
| `GS25-B2` | `S/search/searcher.rs::Searcher::evaluate` | 空の問い合わせも探索方式を検査する代わりに、方式の振り分け前に成功として返す。 | [`GS25-B2.patch`](patches/GS25-B2.patch) | `S/search/searcher.rs::alpha_beta_inference_is_unsupported_even_for_empty_queries` | 新規の重いαβ探索器、ネット、置換表、実推論、探索、子プロセス | 生存 |

## GC10

基点で実行するテスト：

- `C/predecessor/tests/input.rs::lion_record_accepts_empty_square_with_falcon_and_promoted_lion`
- `C/predecessor/tests/input.rs::lion_record_rejects_unpromoted_lion_full_stock_and_unexplained_empty_square`
- `C/predecessor/tests/input.rs::article_9_promoted_material_has_its_own_origin`
- `C/predecessor/tests/input.rs::deferred_state_must_match_promotion_rules`

判断のある段と接続：`C/predecessor/mod.rs::lion_record_squares`、`C/predecessor/mod.rs::lion_membership`、`C/predecessor/mod.rs::PredecessorGenerator::generate_predecessors`。

| 変異ID | 箇所（ファイルと関数） | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 変更前の結果 |
|---|---|---|---|---|---|---|
| `GC10-A1` | `C/predecessor/mod.rs::lion_record_squares` | 角鷹と飛鷲のどちらでも空升の記録を認める代わりに、角鷹がある場合しか認めない。 | [`GC10-A1.patch`](patches/GC10-A1.patch) | `C/predecessor/tests/input.rs::lion_record_membership_checks_occupancy_and_lion_stock` | 逆向き列挙、順向き手生成、探索、子プロセス | 検出（`predecessor::tests::input::lion_record_accepts_empty_square_with_falcon_and_promoted_lion`） |
| `GC10-A2` | `C/predecessor/mod.rs::lion_record_squares` | 麒麟由来の成獅子の記録升を認める代わりに、獅子は成否を問わず除外する。 | [`GC10-A2.patch`](patches/GC10-A2.patch) | `C/predecessor/tests/input.rs::lion_record_membership_checks_occupancy_and_lion_stock` | 逆向き列挙、順向き手生成、探索、子プロセス | 検出（`predecessor::tests::input::lion_record_accepts_empty_square_with_falcon_and_promoted_lion`） |
| `GC10-A3` | `C/predecessor/mod.rs::lion_membership` | 手番側に獅子由来か麒麟由来の駒の欠損を要求する代わりに、在庫が完全でも記録を認める。 | [`GC10-A3.patch`](patches/GC10-A3.patch) | `C/predecessor/tests/input.rs::lion_record_membership_checks_occupancy_and_lion_stock` | 逆向き列挙、順向き手生成、探索、子プロセス | 検出（`predecessor::tests::input::lion_record_rejects_unpromoted_lion_full_stock_and_unexplained_empty_square`） |
| `GC10-B1` | `C/predecessor/mod.rs::PredecessorGenerator::generate_predecessors` | 入力領域の違反をその型で返す代わりに、不正な先獅子の記録を「候補なしの正常入力」として返す。 | [`GC10-B1.patch`](patches/GC10-B1.patch) | `C/predecessor/tests/input.rs::generator_rejects_invalid_lion_membership_before_enumeration` | 受理入力の逆向き列挙と順向き手生成、探索、子プロセス | 検出（`predecessor::tests::input::lion_record_rejects_unpromoted_lion_full_stock_and_unexplained_empty_square`） |
| `GC10-B2` | `C/predecessor/mod.rs::PredecessorGenerator::generate_predecessors` | 合法な前局面がなければ空集合を返す代わりに、入力自身を手なしの前局面として返す。 | [`GC10-B2.patch`](patches/GC10-B2.patch) | `C/predecessor/tests/input.rs::admissible_position_without_a_last_mover_has_no_predecessors` | 全列挙オラクル、ランダム対局、探索、子プロセス | 検出（`predecessor::tests::input::article_9_promoted_material_has_its_own_origin`、`predecessor::tests::input::deferred_state_must_match_promotion_rules`、`predecessor::tests::input::lion_record_accepts_empty_square_with_falcon_and_promoted_lion`） |

## GC14

基点で実行するテスト：

- `C/movegen/tests/promotion.rs::article_9_17_promotion_maps_the_eighteen_pairs`
- `C/movegen/tests/promotion.rs::article_18_2a_capture_inside_the_zone_offers_promotion`
- `C/movegen/tests/promotion.rs::article_18_2b_capture_leaving_the_zone_offers_promotion`
- `C/movegen/tests/promotion.rs::article_19_4_lance_gets_no_last_rank_relief`
- `C/movegen/tests/promotion.rs::article_19_18_overlapping_promotion_chances_yield_two_moves`
- `C/movegen/tests/promotion.rs::article_30_p3_lance_gains_last_rank_relief`
- `C/movegen/tests/promotion.rs::article_30_p4_go_between_gains_last_rank_relief`
- `C/movegen/tests/promotion.rs::article_30_p5_unmarked_pawn_has_no_quiet_last_rank_relief`
- `C/movegen/tests/promotion.rs::article_30_p6_forces_promotion_only_for_forward_only_pieces_on_the_last_rank`
- `C/movegen/tests/promotion.rs::article_30_p1_promotion_right_recovers_after_one_wait_and_toggles`
- `C/movegen/tests/promotion.rs::article_30_p2_entry_defers_quiet_promotion_until_the_following_own_turn`
- `C/piece/tests.rs::promotion_pairs_match_article_9_table_and_demotion_is_inverse`

判断のある段と接続：`C/piece/kind.rs::PieceKind::promoted`、`C/promotion.rs::MoveRules::promotion_choice_for`、`C/movegen/expand.rs::push_with_promotion`、`C/promotion.rs::MoveRules::promotion_choice`、`C/position/make_move.rs::Position::make_move_unchecked`。

| 変異ID | 箇所（ファイルと関数） | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 変更前の結果 |
|---|---|---|---|---|---|---|
| `GC14-A1` | `C/piece/kind.rs::PieceKind::promoted` | 麒麟の成り先を獅子とする代わりに、奔王とする。 | [`GC14-A1.patch`](patches/GC14-A1.patch) | `C/piece/tests.rs::promotion_pairs_match_article_9_table_and_demotion_is_inverse` | 局面、手生成、着手適用、探索、子プロセス | 検出（`movegen::tests::promotion::article_9_17_promotion_maps_the_eighteen_pairs`、`piece::tests::promotion_pairs_match_article_9_table_and_demotion_is_inverse`） |
| `GC14-A2` | `C/promotion.rs::MoveRules::promotion_choice_for` | 敵陣を出る捕獲に成りを認める代わりに、移動先が敵陣の捕獲だけに認める。 | [`GC14-A2.patch`](patches/GC14-A2.patch) | `C/movegen/tests/promotion.rs::article_18_capture_promotion_depends_on_both_endpoints` | 盤面、全合法手生成、着手適用、探索、子プロセス | 検出（`movegen::tests::promotion::article_18_2b_capture_leaving_the_zone_offers_promotion`） |
| `GC14-A3` | `C/promotion.rs::MoveRules::promotion_choice_for` | P3が有効な場合だけ最奥段で香車の救済を認める代わりに、P3がない場合に認める。 | [`GC14-A3.patch`](patches/GC14-A3.patch) | `C/movegen/tests/promotion.rs::article_19_and_30_p3_lance_last_rank_promotion_depends_on_p3` | 盤面、全合法手生成、着手適用、探索、子プロセス | 検出（`movegen::tests::promotion::article_19_4_lance_gets_no_last_rank_relief`、`movegen::tests::promotion::article_30_p3_lance_gains_last_rank_relief`） |
| `GC14-A4` | `C/promotion.rs::MoveRules::promotion_choice_for` | P4で仲人を救済する代わりに、香車のP3を参照して仲人を救済する。 | [`GC14-A4.patch`](patches/GC14-A4.patch) | `C/movegen/tests/promotion.rs::article_30_p4_go_between_last_rank_promotion_depends_on_p4` | 盤面、全合法手生成、着手適用、探索、子プロセス | 検出（`movegen::tests::promotion::article_30_p4_go_between_gains_last_rank_relief`） |
| `GC14-A5` | `C/promotion.rs::MoveRules::promotion_choice_for` | P5では通常の最奥段救済を抑える代わりに、保留印がない歩兵にも救済を認める。 | [`GC14-A5.patch`](patches/GC14-A5.patch) | `C/movegen/tests/promotion.rs::article_30_p5_unmarked_pawn_has_no_quiet_last_rank_relief` | 盤面、全合法手生成、着手適用、探索、子プロセス | 検出（`movegen::tests::promotion::article_30_p5_unmarked_pawn_has_no_quiet_last_rank_relief`） |
| `GC14-A6` | `C/promotion.rs::MoveRules::promotion_choice_for` | P6で前進専用駒の最奥段成りを強制する代わりに、成りを選択にする。 | [`GC14-A6.patch`](patches/GC14-A6.patch) | `C/movegen/tests/promotion.rs::article_30_p6_forces_promotion_only_for_forward_only_pieces_on_the_last_rank` | 盤面、全合法手生成、着手適用、探索、子プロセス | 検出（`movegen::tests::promotion::article_30_p6_forces_promotion_only_for_forward_only_pieces_on_the_last_rank`） |
| `GC14-B1` | `C/movegen/expand.rs::push_with_promotion` | 任意の成りで成と不成を1つずつ生成する代わりに、成の手を二重に生成する。 | [`GC14-B1.patch`](patches/GC14-B1.patch) | `C/movegen/tests/promotion.rs::article_19_18_overlapping_promotion_chances_yield_two_moves` | 全対応・全規則分の局面、探索、子プロセス | 検出（`movegen::tests::promotion::article_18_2a_capture_inside_the_zone_offers_promotion`、`movegen::tests::promotion::article_18_2b_capture_leaving_the_zone_offers_promotion`、`movegen::tests::promotion::article_19_18_overlapping_promotion_chances_yield_two_moves`、`movegen::tests::promotion::article_19_4_lance_gets_no_last_rank_relief`、`movegen::tests::promotion::article_30_p1_promotion_right_recovers_after_one_wait_and_toggles`、`movegen::tests::promotion::article_30_p2_entry_defers_quiet_promotion_until_the_following_own_turn`、`movegen::tests::promotion::article_30_p3_lance_gains_last_rank_relief`、`movegen::tests::promotion::article_30_p4_go_between_gains_last_rank_relief`、`movegen::tests::promotion::article_30_p6_forces_promotion_only_for_forward_only_pieces_on_the_last_rank`） |
| `GC14-B2` | `C/promotion.rs::MoveRules::promotion_choice` | 候補手の実際の捕獲を成り判定へ渡す代わりに、すべて非捕獲として渡す。 | [`GC14-B2.patch`](patches/GC14-B2.patch) | `C/movegen/tests/promotion.rs::article_18_2a_generation_offers_promotion_for_a_capture_inside_the_zone` | 全対応・全規則分の局面、探索、子プロセス | 検出（`movegen::tests::promotion::article_18_2a_capture_inside_the_zone_offers_promotion`、`movegen::tests::promotion::article_18_2b_capture_leaving_the_zone_offers_promotion`、`movegen::tests::promotion::article_19_4_lance_gets_no_last_rank_relief`、`movegen::tests::promotion::article_30_p6_forces_promotion_only_for_forward_only_pieces_on_the_last_rank`） |
| `GC14-B3` | `C/promotion.rs::MoveRules::promotion_choice` | 移動元に付いた保留印を成り判定へ渡す代わりに、移動先の印を渡す。 | [`GC14-B3.patch`](patches/GC14-B3.patch) | `C/movegen/tests/promotion.rs::article_30_p1_promotion_right_recovers_after_one_wait_and_toggles` | 全対応・全規則分の局面、探索、子プロセス | 検出（`movegen::tests::promotion::article_30_p1_promotion_right_recovers_after_one_wait_and_toggles`、`movegen::tests::promotion::article_30_p2_entry_defers_quiet_promotion_until_the_following_own_turn`） |
| `GC14-B4` | `C/position/make_move.rs::Position::make_move_unchecked` | P2の入陣不成に保留印を付ける代わりに、P2では適用時に印を記録しない。 | [`GC14-B4.patch`](patches/GC14-B4.patch) | `C/movegen/tests/promotion.rs::article_30_p2_entry_defers_quiet_promotion_until_the_following_own_turn` | 全対応・全規則分の局面、探索、子プロセス | 検出（`movegen::tests::promotion::article_30_p2_entry_defers_quiet_promotion_until_the_following_own_turn`） |
| `GC14-B5` | `C/movegen/expand.rs::push_with_promotion` | 強制成りなら成る手だけ生成する代わりに、不成の手だけ生成する。 | [`GC14-B5.patch`](patches/GC14-B5.patch) | `C/movegen/tests/promotion.rs::article_30_p6_generation_and_application_require_promotion` | 全対応・全規則分の局面、探索、子プロセス | 検出（`movegen::tests::promotion::article_30_p6_forces_promotion_only_for_forward_only_pieces_on_the_last_rank`） |

## GC15

基点で実行するテスト：

- `C/movegen/tests/lion_capture.rs::article_13_4_the_capturers_second_stage_move_does_not_block_a_sliding_foot`
- `C/movegen/tests/lion_capture.rs::article_13_4_a_defender_captured_after_the_lion_still_counts_as_a_foot`
- `C/movegen/tests/lion_capture.rs::articles_16_8_to_16_10_a_go_between_as_the_only_foot_does_not_vanish_mid_move`
- `C/movegen/tests/lion_capture.rs::articles_16_8_to_16_10_a_pawn_as_the_only_foot_does_not_vanish_mid_move`
- `C/movegen/tests/lion_capture.rs::article_14_1_an_adjacent_lion_can_be_captured_unconditionally`
- `C/movegen/tests/lion_capture.rs::articles_16_7_and_15_8_tsukegui_overrides_an_established_senjishi`
- `C/movegen/tests/lion_capture.rs::article_29_l1_forbids_non_lion_recapture_regardless_of_foot`
- `C/movegen/tests/lion_capture.rs::article_29_l3_adopts_stage_wise_foot_judgement`
- `C/movegen/tests/legality.rs::article_15_direct_legality_rejects_protected_sente_lion`
- `C/movegen/tests/legality.rs::article_27_legality_and_checked_application_match_full_generation`

判断のある段と接続：`C/movegen/lion_capture.rs::lion_has_foot_after_capture`、`C/movegen/lion_capture.rs::lion_capture_is_legal`、`C/movegen/mod.rs::MoveGenerator::is_legal_move`、`C/movegen/expand.rs::push_with_promotion`。

| 変異ID | 箇所（ファイルと関数） | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 変更前の結果 |
|---|---|---|---|---|---|---|
| `GC15-A1` | `C/movegen/lion_capture.rs::lion_has_foot_after_capture` | 獅子を取った段階直後の盤で足を調べる代わりに、第2段階の移動後の盤を使う。 | [`GC15-A1.patch`](patches/GC15-A1.patch) | `C/movegen/tests/lion_capture.rs::article_13_4_the_capturers_second_stage_move_does_not_block_a_sliding_foot` | 名指し着手ごとの全合法手生成、探索、子プロセス | 検出（`movegen::tests::lion_capture::article_13_4_a_defender_captured_after_the_lion_still_counts_as_a_foot`、`movegen::tests::lion_capture::article_13_4_the_capturers_second_stage_move_does_not_block_a_sliding_foot`） |
| `GC15-A2` | `C/movegen/lion_capture.rs::lion_has_foot_after_capture` | L3がない時は取られた唯一の歩兵や仲人の利きも足とする代わりに、その利きをL3の有効時にだけ考慮する。 | [`GC15-A2.patch`](patches/GC15-A2.patch) | `C/movegen/tests/lion_capture.rs::articles_16_8_to_16_10_a_pawn_as_the_only_foot_does_not_vanish_mid_move` | 名指し着手ごとの全合法手生成、探索、子プロセス | 検出（`movegen::tests::lion_capture::article_29_l3_adopts_stage_wise_foot_judgement`、`movegen::tests::lion_capture::articles_16_8_to_16_10_a_go_between_as_the_only_foot_does_not_vanish_mid_move`、`movegen::tests::lion_capture::articles_16_8_to_16_10_a_pawn_as_the_only_foot_does_not_vanish_mid_move`） |
| `GC15-A3` | `C/movegen/lion_capture.rs::lion_capture_is_legal` | 隣接した獅子の捕獲を足の有無に関係なく認める代わりに、足がない場合だけ認める。 | [`GC15-A3.patch`](patches/GC15-A3.patch) | `C/movegen/tests/lion_capture.rs::article_14_1_an_adjacent_lion_can_be_captured_unconditionally` | 名指し着手ごとの全合法手生成、探索、子プロセス | 検出（`movegen::tests::lion_capture::article_14_1_an_adjacent_lion_can_be_captured_unconditionally`） |
| `GC15-B1` | `C/movegen/mod.rs::MoveGenerator::is_legal_move` | 通常の駒の直接判定でも先獅子の制限を検査する代わりに、その検査を全生成にだけ残す。 | [`GC15-B1.patch`](patches/GC15-B1.patch) | `C/movegen/tests/legality.rs::article_15_direct_legality_rejects_protected_sente_lion` | 全合法手生成を期待値にすること、探索、子プロセス | 検出（`movegen::tests::legality::article_15_direct_legality_rejects_protected_sente_lion`、`movegen::tests::lion_capture::article_29_l1_forbids_non_lion_recapture_regardless_of_foot`） |
| `GC15-B2` | `C/movegen/expand.rs::push_with_promotion` | 全生成で通常の駒にも獅子捕獲の制限を適用する代わりに、獅子力を持つ駒だけを検査する。 | [`GC15-B2.patch`](patches/GC15-B2.patch) | `C/movegen/tests/lion_capture.rs::article_15_full_generation_and_direct_legality_agree_on_non_lion_recapture` | 条文例ごとの繰り返し全生成、探索、子プロセス | 検出（`movegen::tests::legality::article_15_direct_legality_rejects_protected_sente_lion`、`movegen::tests::lion_capture::article_29_l1_forbids_non_lion_recapture_regardless_of_foot`） |

## 点検と基点ソースの照合

- **GS02**：点検が容量検査の縮小案に挙げた「3人と4人が同じ」は、基点の検査の全てではない。基点は両表の絶対エントリ数を既に検査する。2人分だけの実物に移すと、コンストラクタでだけ切り上げを忘れる変異は検出できない。
- **GS03**：点検の指摘どおり、基点の順序のテストと中断時のTT/PVのテストは、テスト自身が `uses_partial_results(&limits).then(RootResults::default)` を実行する。述語の誤りは見えるが、本番の主ワーカーでの採用の無効化とは区別する必要がある。停止理由を入力する既存の `partial_requires_previous_best_and_non_upper_maximum_in_the_current_window` は、同点や探索済みの前回最善手も検査する。
- **GS03-B3**：前回最善手の安定移動を単純な交換にすると、基点の指定テストはすべて通る。この変異は基点の弱さを表すため組Bに分類した（ログの実行時IDは `GS03-A2`）。
- **GS09**：順位0は「度数分布の欄」ではなく、記録を行わない特別値である。再探索について対象テストが見るのは専用の再探索回数ではなく、2手目以降のα更新時に静止探索の呼び出し数が増えることである。
- **GS10**：`external_stop_takes_priority_over_the_node_limit` は開始時に外部停止を立て、実際に予約したノード数が0である。ノード上限が1でも、上限理由を一度記録してから外部停止を合成したわけではない。
- **GS17**：基点にも終了値を返すクロージャを受ける `SearchHandle::spawn` がある。ただしその型は `Result<Searcher, SearchJoinError>` で、対象の先読みテストの前半は `SearchHandle` を直接組み立てており、起動関数を通らない。新しい開始関数に対応する変異を、現行の共有時刻の初期化と引渡しに当てた。
- **GS20**：NNUE形式の識別用ハッシュはファイル全体の検査和ではない。バイアスを変えた正しい外側の形式がミラー検査へ進むことと、ネットの識別ハッシュが不正な場合のエラーを分けた。
- **GS25**：基点のαβの負例は空でない問い合わせで、事前値の入った出力も使っていない。`Searcher::evaluate` の公開契約ではエラー後の出力は未規定なので、事前値を消すことはαβ非対応の検査の合格条件にしていない。
- **GC10**：先獅子の受理テストは逆生成の結果に名指しの辺を要求しないが、`checked` がすべての返却局面の順方向の辺を検査する。一方、同じ入力モジュールの成駒由来と保留の受理テストは、本当に返却集合が空であることも主張する。
- **GC15**：`is_legal_move` が生成へ委譲するのは獅子、角鷹、飛鷲だけであり、飛車などの通常の駒は別の判定を通る。基点の `is_generated` は両方を個別に走らせて値が一致することを確かめている。

## 変更後に素朴な置き換えでは検出できない変異

以下は変更前のソースと設計案からの推定であり、フェーズ2のテストにはまだ当てていない。

- **GP07-A2**：既存の純粋テストではsoftが11 msなら20%と25%の増分が同じ2 msに丸まり、softが80 ms、hardが90 msならどちらも上限に当たる。判定の表へ移すときはsoftが100 ms、hardが200 msのように、20%と25%の結果が分かれる非飽和の行が要る。
- **GS02-B2とB3**：共通のエントリ数関数を直接検査し、残す実物を2人分にするだけでは、片方の表のコンストラクタが切り上げを忘れても検出できない。表を独立に3人分作る代表例で4倍を照合する。とくにpawn履歴は単体でも65.25 MiBになる。
- **GS03-B1**：純粋な適格性と `RootResults` のテストだけでは主ワーカーへの適用漏れは見えない。実経路のhard中断の例は、公開PVとTTが壊れないことに加えて、適格な途中結果が実際に採用されることも区別する必要がある。
- **GS03-B3**：前回最善手を先頭や2番目に置くと、並びを保つ移動と先頭との交換を区別できない。元の順位が3番目以降の手を前回最善手にし、その手以外の順序も比較する。
- **GS06-B1からB3**：小さい対配列と実スレッドだけでは、本番の3種類の表を束ねる箇所を通らない。2ワーカーの代表例も完了や合法手を見るだけでは表の逆順を区別できない。各表のワーカー別の番兵から、誰がどの表を使ったかを観測する必要がある。
  3種類の表はRustの型が異なり、引数の順番をそのまま交換したコードはコンパイルできないため、各型を保ったまま他方のワーカーの表を渡す変異を独立に当てた。
- **GS09-B3**：順位だけを見ると、後の手でαを更新した後の全窓再探索を失う誤りが通り得る。残す探索の例に、零窓から全窓へ進んだことを区別できる呼び出し数の関係を残す。
- **GS11-B2**：固定キー列では呼び出し側が選んだキーを区別できない。基点では、R2/R3とP2を組み合わせた `articles_31_r2_r3_and_23_p2_live_paths_use_repetition_keys_and_tt_keeps_rights` が、実際に訪れた子の経路キーと、成り保留を含まない局面キーの比較で検出した。この代表経路を固定キー列の検査とは別に残す。
- **GS12-B1とB2**：値の大小を比較するだけでは、2手前の代わりに1手前を読む誤りやヌルムーブ後に記録しない誤りは見えない。前者には異なる番兵の隣接スロット、後者には実際に静的評価を保存してヌルムーブをまたぐ代表を使う。
  基点ではスロットの選択は `Searcher::improving` にあり、純粋な `is_improving` には選択済みの値しか届かない。比較テストだけを移しても、スロット選択には試験対象外のネットや表を準備する問題が残る。
- **GS16-B2**：締切前の深さ2完走だけでは、締切を無視して反復を続ける変異は通り得る。予算の境界関数とは別に、実ワーカーの反復境界へ既知の時刻を渡し、期限に達した反復が開始されないことを観測する。別のhard検査が先に止めるだけの入力では継続判定を検査できない。
- **GS17-B1とB2**：手組みの先読みハンドルでは `spawn` の時刻の初期化や共有を検査できない。通常と先読みを本番の起動入口から作り、受け手のワーカーが最初の的中時刻を実際に読めるようにする必要がある。
- **GS21-B2**：正常な後続配列を不正な除数と組み合わせただけでは、値と配列の検査順を入れ替える誤りを検出できない。空の後続配列でも先に除数エラーが返るようにする。
- **GS23-B1とB2**：全次元の符号が同じ算術例では、先頭の符号を全次元に使う誤りを区別できない。小さい累算値の例では混合符号を使い、埋め込みの配置の誤りは残す実形式の例に割り当てる。
- **GC10-B2**：所属だけを確かめるテストでは、受理された局面に不正な前局面が返るかは分からない。前の手を戻す駒がない代表例の空集合と、既存の往復の検査を残す。
- **GC14-B1からB5とGC15-B2**：駒の型や成り判定のAPIは、生成での重複、捕獲・保留の引渡し、適用での保留の更新、強制成りの展開を観測しない。通常の駒の直接合法性判定では全生成側だけが先獅子の制限を忘れる誤りも見えない。それぞれ生成または適用の代表例を残す。
