# 自己対局の生成、Lishogiの棋譜の取り込み、教師データの記録形式の候補と欠落（テストの棚卸し監査、2026年12月24日）

[テストの棚卸し監査（2026年12月24日）](../test-audit-2026-12-24.md)のうち、自己対局の生成、Lishogiの棋譜の取り込み、教師データの記録形式の範囲について、候補ごとの処置と、テストがない振る舞いの一覧を収める。
監査はこの範囲を次の2つに分けて行った。
テスト数は、Rustではソースコード上の`#[test]`の数、Pythonでは`def test_`の数であり、「前」は基準コミット`b13bf8f5`、「後」は適用後の値である。

| 記号 | 範囲 | テスト数（前→後） |
|---|---|---:|
| SP1 | 自己対局の生成（selfplay_gen、zero_selfplay、datagen）とその統合テスト | 98→102 |
| SP2 | Lishogiの棋譜の取り込み、教師データの記録形式（training/）、teacher_stats、関連する統合テスト、および教師データを読む拡張モジュールmnsd_reader | 80→81 |

## 候補と処置

次の表は、両分析者が挙げた候補と、反証と裁定を経て実際に行った処置である。
「候補」の列のAとBは分析者Aと分析者Bを表し、番号は各分析者の報告の番号である。
両分析者が同じテストを挙げた候補は1行にまとめた。
分析者Bの報告が遅れて届いた範囲では2回に分けて適用したので、同じテストが複数の行に現れることがある。
「分析者の区分」は報告の時点の区分であり、「処置」が最終の結果である。
処置の「適用」は候補の全体を適用したこと、「一部適用」はテストのコードだけで完結する部分を適用して残りを残件または見送りとしたこと、「見送り」は前提が成り立たないか両分析者の間で合意に至らなかったために適用しなかったこと、「残件」は本番コードまたは担当外のファイルの変更が要るために適用しなかったことを表す。
`SPEC_UNCLEAR`は、規範文書から期待値を確定できないので元のテストを残したことを表す。
「対象」の列のテスト名は、基準コミットでの名前か、適用後の名前である。
適用後の差分のレビューで行った修正は、この表には含めていない。

| 候補 | 分析者の区分 | 対象 | 処置 |
|---|---|---|---|
| A SP1-01 | 補強または書き直し | `crates/minase/src/bin/minase/zero_selfplay/tests.rs`の`resume_regenerates_only_missing_chunk_deterministically_across_parallelism`、`crates/minase/src/bin/minase/zero_selfplay/output/tests.rs`の`resume_uses_only_the_target_prefix_without_inference_or_rewriting_files` | 適用 |
| A SP1-02 | 補強または書き直し | `crates/minase/src/bin/minase/zero_selfplay/tests.rs`の`inference_batches_contain_multiple_games_and_max_ply_draws_keep_records` | 適用 |
| A SP1-03 | 補強または書き直し | `crates/minase/src/bin/minase/zero_selfplay/game/tests.rs`の`decision_keeps_final_selection_value_and_policy_when_exploration_plays_another_move` | 適用 |
| A SP1-04 | 補強または書き直し | `crates/minase/src/bin/minase/zero_selfplay/tests.rs`の`generated_calibration_continues_then_records_a_terminal_entry` | 一部適用 |
| A SP1-05／B SP1-04 | 補強または書き直し | `crates/minase/src/bin/minase/zero_selfplay/output/tests.rs`の`output_lock_is_exclusive_and_all_changed_condition_names_are_reported`、`changed_generation_conditions_report_each_differing_field`、`opening_an_existing_output_requires_the_lock_and_matching_conditions` | 適用 |
| A SP1-06／B SP1-06 | 補強または書き直し | `crates/minase/src/bin/minase/selfplay_gen/cli.rs`の`sparse_options_reject_overflow_and_a_zero_cheap_node_limit_at_parse_time`、`crates/minase/tests/selfplay_generation.rs`の`invalid_sparse_search_options_never_start_generation` | 一部適用 |
| A SP1-07／B SP1-05 | 補強または書き直し | `crates/minase/tests/selfplay_generation.rs`の`omitting_sparse_search_records_every_score_after_the_last_planned_injection`、`omitting_sparse_search_reports_only_full_and_opening_searches` | 適用 |
| A SP1-08 | 補強または書き直し | `crates/minase/tests/selfplay_generation.rs`の`sparse_book_has_scored_and_valueless_moves_and_inspect_agrees_with_log` | 適用 |
| A SP1-09／B SP1-02 | 補強または書き直し | `crates/minase/src/bin/minase/selfplay_gen/play.rs`の`opening_selection_is_reused_for_the_first_move_on_a_lottery_hit_or_miss`、`later_injection_disables_recording_even_at_earlier_lottery_hits`、`human_opening_uses_local_plies_and_cheap_scores_also_end_the_game` | 一部適用 |
| A SP1-10／B SP1-02 | 補強または書き直し | `crates/minase/src/bin/minase/selfplay_gen/play.rs`の`injection_on_first_move_discards_the_selection_result` | 一部適用 |
| A SP1-11／B SP1-02 | 補強または書き直し | `crates/minase/src/bin/minase/selfplay_gen/play.rs`の`without_a_lottery_every_search_uses_the_full_budget_even_before_an_injection` | 一部適用 |
| A SP1-12／B SP1-02 | 補強または書き直し | `crates/minase/src/bin/minase/selfplay_gen/play.rs`の`rejected_opening_is_counted_but_has_no_entry`、`ply_cap_skips_unneeded_selection_but_counts_searches_before_discard` | 一部適用 |
| A SP1-13 | 補強または書き直し | `crates/minase/src/bin/minase/selfplay_gen/play.rs`の`injection_plan_has_unique_offsets` | 適用 |
| B SP1-01 | 統合 | `crates/minase/src/bin/minase/selfplay_gen/output/tests.rs`の`sparse_teacher_and_search_statistics_survive_resume_and_parallelism`、`rejected_openings_resume_and_concurrency_preserve_bytes_and_statistics` | 見送り |
| B SP1-03 | 削除 | `crates/minase/src/bin/minase/selfplay_gen/play.rs`の`accepted_opening_is_searched_once_even_when_first_move_is_injected` | 見送り |
| A SP1-14 | 補強または書き直し | `crates/minase/src/bin/minase/selfplay_gen/opening.rs`の`human_opening_is_exact_and_records_start_after_its_original_ply`、`human_opening_restores_the_exact_position_and_original_ply`、`crates/minase/src/bin/minase/selfplay_gen/play.rs`の`human_opening_without_sparse_search_records_from_the_second_move` | 適用 |
| A SP1-15 | 補強または書き直し | `crates/minase/src/bin/minase/selfplay_gen/statistics.rs`の`score_distribution_uses_signed_order_and_nearest_rank` | 適用 |
| A SP1-16 | 補強または書き直し | `crates/minase/src/bin/minase/selfplay_gen/output/tests.rs`の`chunk_summary_number_must_match_its_file_name`、`chunk_summary_first_game_must_match_its_range`、`nonempty_and_locked_directories_are_rejected`ほか1件 | 適用 |
| A SP1-17 | 補強または書き直し | `crates/minase/src/bin/minase/selfplay_gen/output/tests.rs`の`completed_chunks_skip_transposition_table_construction`、`missing_committed_mnsd_fails_before_table_construction` | 見送り |
| A SP1-18 | 補強または書き直し | `crates/minase/src/bin/minase/selfplay_gen/inspect.rs`の`inspect_displays_mcts_value_and_root_visits` | 適用 |
| A SP1-19 | 補強または書き直し | `crates/minase/src/bin/minase/selfplay_gen/output/tests.rs`の`real_workers_reproduce_missing_chunk_across_parallelism`、`rejected_openings_resume_and_concurrency_preserve_bytes_and_statistics`、`crates/minase/src/bin/minase/zero_selfplay/output/tests.rs`の`saved_start_position_matches_cli_spelling_in_config_and_summary` | 見送り |
| A SP1-20 | 補強または書き直し | `crates/minase/src/bin/minase/selfplay_gen/play.rs`の`rules_and_ply_limit_precede_evaluation_adjudication`、`crates/minase/src/bin/minase/zero_selfplay/game/tests.rs`の`proven_root_stops_before_budget_and_terminal_move_has_an_unsearched_last_entry`、`generated_resignation_does_not_record_a_played_move` | 見送り |
| A SP2-01 | 補強または書き直し | `crates/minase/tests/lishogi_import.rs`の`selfplay_summary_counts_saved_entries_and_discards_capped_games` | 残件 |
| A SP2-02 | 補強または書き直し | `tools/train/zero/mnsd_reader/src/tests.rs`の`alpha_beta_policy_positions_match_trainer_records_in_original_order` | 適用 |
| A SP2-03 | 補強または書き直し | `tools/train/zero/mnsd_reader/src/tests.rs`の`mcts_scan_and_selected_columns_match_the_generated_fixture` | 適用 |
| A SP2-04 | 補強または書き直し | `tools/train/zero/mnsd_reader/src/tests.rs`の`legal_columns_match_generated_moves_in_record_order` | 適用 |
| A SP2-05 | 補強または書き直し | `tools/train/zero/mnsd_reader/src/tests.rs`の`control_planes_reject_invalid_codes_deferred_promotion_shapes_and_sides` | 適用 |
| A SP2-06／B SP2-05 | 補強または書き直し | `tools/train/zero/mnsd_reader/src/tests.rs`の`truncated_and_overflowing_input_return_typed_format_errors`、`missing_file_preserves_io_error_cause`、`scan_rejects_truncation_counts_flags_and_trailing_bytes` | 適用 |
| A SP2-07／B SP2-06（修正後） | 補強または書き直し、統合 | `tools/train/zero/mnsd_reader/src/tests.rs`の`scan_and_replay_exclude_check_and_accept_evaluation_adjudication`、`max_ply_draw_keeps_all_policy_positions_with_draw_outcomes` | 適用 |
| A SP2-08 | 補強または書き直し | `crates/minase/tests/lishogi_import.rs`の`games_filter_in_specified_order_and_preserve_details_and_records` | 適用 |
| A SP2-09／B SP2-01 | 補強または書き直し | `crates/minase/tests/lishogi_import.rs`の`openings_keep_unrated_unfinished_games_and_stop_before_illegal_moves` | 一部適用 |
| A SP2-10 | 補強または書き直し | `crates/minase/tests/lishogi_validation.rs`の`actual_replay_distinguishes_illegal_moves_from_moves_after_game_end` | 適用 |
| A SP2-11／B SP2-03 | 補強または書き直し | `crates/minase/src/bin/minase/lishogi_import/validation/tests.rs`の`seed_is_required_and_must_be_a_nonzero_u64` | 適用 |
| A SP2-12／B SP2-04 | 補強または書き直し | `crates/minase/src/bin/minase/teacher_stats/tests.rs`の`histogram_uses_nearest_rank_and_counts_duplicates`、`summary_counts_games_positions_lengths_and_end_reasons_across_files` | 適用 |
| A SP2-13 | 補強または書き直し | `crates/minase/tests/records.rs`の`truncation_excess_bytes_and_header_counts_are_rejected` | 適用 |
| A SP2-14 | 補強または書き直し | `crates/minase/src/training/records.rs`の`no_search_round_trips_header_game_and_entries_in_v3`、`no_search_rejects_values_visits_exclusions_and_other_policies_on_write`、`no_search_rejects_candidate_policies_on_read_including_the_last_entry` | 適用 |
| A SP2-15 | 補強または書き直し | `crates/minase/tests/records.rs`の`promotion_deferred_survives_serialization_and_affects_legal_moves`、`repetition_history_controls_move_indices_for_r2_and_r3`、`terminal_capture_is_restored_and_continuation_is_rejected` | 見送り |
| B SP2-02（撤回） | 判断保留 | `crates/minase/src/bin/minase/lishogi_import/label/tests.rs`の`returns_invalid_move_number_for_an_opening_beyond_the_sfen_limit` | 見送り |

## テストがない振る舞い

次の表は、規範文書に定めがあるのに、対応するテストが見つからなかった振る舞いである。
両分析者がソースと規範文書を静的に突き合わせて挙げたものであり、今回の作業ではテストを追加していない。
同じ範囲で両分析者が同じ振る舞いを挙げた項目は1行にまとめ、指摘者を「A、B」とした。
「根拠の場所」の行番号は基準コミット`b13bf8f5`のものである。
「置く層」は、[minaseのテストの手引き](../../guides/testing-minase-rules.md)の「検証の層」の番号であり、分析者が示した場合だけ記した。

| 番号 | 範囲 | テストがない振る舞い | 根拠の場所 | 置く層 | 指摘者 |
| --- | --- | --- | --- | --- | --- |
| SP-G01 | SP1 | 較正局（投了禁止局）で勝敗が付いたときの勝者ラベル（`black`／`white`／`draw`）の記録である。既存の較正テストは引き分けのみで、先手勝ち・後手勝ちの反転を検出できないため、先手勝ちと後手勝ちの両方（規則終局と`MateInThree`）を記録し、較正の値と結果の対応を`finish()`で確かめる。 | `crates/minase/src/bin/minase/zero_selfplay/game.rs:235-245`、`crates/minase/src/bin/minase/zero_selfplay/output.rs:58-66`、`crates/minase/src/bin/minase/zero_selfplay/output.rs:58-68`、`docs/adr/calibrate-the-zero-self-play-resignation-threshold-as-aobazero-does-and-record-the-gumbel-choice-value.md`、`zero_selfplay/game.rs:236-242`、`crates/minase/src/bin/minase/zero_selfplay/game/tests.rs` | 層1 | A、B |
| SP-G02 | SP1 | 通常局の投了が塊のMNSDに保存されることである。実際に生成した投了局を塊のファイルから読み戻して照合する。 | `docs/adr/commit-zero-self-play-in-fixed-game-chunks-and-close-the-cycle-at-the-target-positions.md:21`、`crates/minase/src/bin/minase/zero_selfplay/game/tests.rs:555`、`crates/minase/src/bin/minase/zero_selfplay/tests.rs:275`、`crates/minase/src/bin/minase/zero_selfplay/output/tests.rs:195` | 層1 | A |
| SP-G03 | SP1 | 教師データから除外する、捕獲を伴わない成りと2段階移動の途中の捕獲である。`best_move_is_tactical`へ合法な成り、経由升だけの捕獲、非捕獲不成を与えて確かめる。 | `crates/minase/src/datagen/mod.rs:46-64`、`crates/minase/src/bin/minase/selfplay_gen/play.rs:329`、`:1260` | 層1 | A |
| SP-G04 | SP1 | 開始局面一覧`read_openings`の経過手数上限と行番号を保ったエラー報告である。65,534の受理、65,535の拒否、合法手なし局面の`InvalidPosition`としての拒否、2行目以降の空行・`#`行・不正UTF-8を読み飛ばさず該当行番号で拒否することを、バイト列を与えて確かめる。 | `crates/minase/src/bin/minase/selfplay_gen/opening.rs:3-5,68-103`、`crates/minase/src/bin/minase/selfplay_gen/play.rs:418-427`、`crates/minase/src/bin/minase/lishogi_import/mod.rs:5-12`、`crates/minase/src/bin/minase/selfplay_gen/opening.rs:3-5,76-88` | 層1 | A、B |
| SP-G05 | SP1 | 開始局面一覧のファイル全体の識別子が生成条件へ届くことである。一覧の元のバイト列から独立に求めた識別子を、保存されたJSONと比較する。 | `crates/minase/src/bin/minase/selfplay_gen/output.rs:49`、`crates/minase/src/bin/minase/selfplay_gen/output/tests.rs:641`、`crates/minase/src/bin/minase/selfplay_gen/generate.rs:148` | 層1 | A |
| SP-G06 | SP1 | 生成統計が桁あふれした場合の更新の原子性である。総数、区分別件数、ノード数、最後のヒストグラム欄のそれぞれで失敗させた前後の構造体を比較し、失敗時にどの欄も更新されないことを確かめる。 | `crates/minase/src/datagen/statistics.rs:105-134,136-192`、`crates/minase/src/datagen/game.rs:205` | 層1 | A |
| SP-G07 | SP1 | NNUEの自己対局生成が失敗したときに、書きかけの塊を消去して確定済みの成果物を保全することである。実ファイルで1つ目の塊を確定させた後に、未確定の塊への書き込みを失敗させて確かめる。 | `crates/minase/src/bin/minase/selfplay_gen/output.rs:89-90,990-1020` | 層2 | A |
| SP-G08 | SP1 | `zero_selfplay`側で目標到達時に開かれたままの別の塊を破棄することである。複数の塊の終了順を制御し、確定済みの後続塊と未確定の一時ファイルを区別して確かめる。 | `crates/minase/src/bin/minase/zero_selfplay/output.rs:14-16,465-485`、`crates/minase/src/bin/minase/zero_selfplay/tests.rs:343`、`crates/minase/src/bin/minase/zero_selfplay/output/tests.rs:653` | 層1 | A |
| SP-G09 | SP1 | `zero_selfplay`でGPUの要求数が実在数を超える場合の拒否である。要求数4・実在数2で拒否されることと、エラーに含まれる両欄の値を確かめる。 | `crates/minase/src/bin/minase/zero_selfplay/mod.rs:113-121`、`crates/minase/src/bin/minase/zero_selfplay/tests.rs:856` | 層1 | A |
| SP-G10 | SP1 | 生成器の入力における相互排他と数値引数の解析である。`--games`と`--openings`の併記および両方の省略、`--nodes`・`--max-ply`・`--concurrency`・`--hash-mb`の0と桁あふれを引数解析表で確かめる。 | `crates/minase/src/bin/minase/selfplay_gen/cli.rs:40-73`、`docs/guides/testing-minase-rules.md:50,88-94` | 層1 | A |
| SP-G11 | SP1 | `selfplay generate`の間引きオプションの受理境界である。有効下限`--record-one-in 2`（`k = 2`）と有効上限`--cheap-nodes = nodes - 1`を受理することを確かめる。 | `crates/minase/src/bin/minase/selfplay_gen/cli.rs:51-58`、`docs/adr/do-not-play-unrecorded-teacher-moves-with-cheap-searches.md`、`crates/minase/src/bin/minase/selfplay_gen/generate.rs` | 層1 | B |
| SP-G12 | SP1 | `zero-selfplay`の`Config::validate`での設定検査（`target_positions == 0`における`Error::InvalidSettings`の各欄）と、`RunReport::print`の標準出力整形（`start_position`の二重出力抑止を含む）である。 | `crates/minase/src/bin/minase/zero_selfplay/output.rs:112-130,333-360,432-435`、`crates/minase/src/bin/minase/zero_selfplay/output/tests.rs` | 層1 | B |
| SP-G13 | SP1 | `selfplay_gen`再開時の速度表示が再利用された塊を除いた新規確定分だけを分子に使う契約である。`searched_positions_per_second`と`recorded_positions_per_second`がその実行で確定した塊の件数のみを使い、組み直しのみの実行では0になることを、出力整形へ固定の`Duration`を渡して確かめる。 | `crates/minase/src/bin/minase/selfplay_gen/output.rs:114-118`、`crates/minase/src/bin/minase/selfplay_gen/output/tests.rs` | 層1 | B |
| SP-G14 | SP2 | 通常取り込みの既存報告ファイルの保全、および報告先ファイルがすでに存在するときに作成済みの出力ファイルを削除することである。報告ファイルがすでにあり、新規のMNSDまたは局面一覧が作成済みの場合に、既存報告ファイルの内容（バイト列）が変わらず新規出力だけが消えることを、一時ディレクトリの実ファイルで確かめる。 | `crates/minase/src/bin/minase/lishogi_import/mod.rs:81-85,190,208-213`、`docs/guides/testing-minase-rules.md:54`、`crates/minase/src/bin/minase/lishogi_import/mod.rs:81-84,196,215-219`、`docs/guides/testing-minase-rules.md#L55` | 層2 | A、B |
| SP-G15 | SP2 | 抽出前の計数と再生における、方策あり・価値なしの独立した除外である。MCTSの価値なし・候補ありと、価値なし・指した手の印ありの双方を検証対象のデータ集合に含め、`scan_file`と`read_selected`の件数と通し番号を照合する。 | `tools/train/zero/mnsd_reader/src/lib.rs:1-4,14-18`、`scan.rs:1-5` | 層1 | A |
| SP-G16 | SP2 | 高速計数器`scan_file`が独自に実装する破損検査である。対局番号の重複・逆順（`GameNumberNotIncreasing`）、予約欄への非ゼロ値（`NonzeroReservedBytes`）、項目数0の対局（`EmptyGame`）、手数超過（`PlyOverflow`）、価値なしなのに非ゼロの値（`NonzeroAbsentValue`）、由来の混在・不正・合成（`MixedOrigins`、`InvalidOrigin`、`SyntheticOrigin`）を直接与えて確かめる。 | `tools/train/zero/mnsd_reader/src/scan.rs:43-48,55-95`、`tools/train/zero/mnsd_reader/src/scan.rs:48,56-97`、`docs/guides/testing-minase-rules.md#L58`、`mnsd_reader/src/tests.rs` | 層1 | A、B |
| SP-G17 | SP2 | MNSDで入出力が失敗した後に利用を継続できないことと、完了時の契約である。読み込み途中の実際のI/Oエラー、完了時のシーク・フラッシュ失敗、成功後に出力の現在位置が末尾にあることを、任意の失敗位置を指定できる模擬入出力で確かめる。 | `crates/minase/src/training/records.rs:94-96,1245-1254,1288-1299` | 層1 | A |
| SP-G18 | SP2 | 取り込み時の探索値・最善手から除外理由を選ぶ優先順位である。詰み帯と戦術手が重なる場合、戦術手と再出現が重なる場合、正負29,000の境界を既知の入力で確かめる。 | `crates/minase/src/bin/minase/lishogi_import/label.rs:60-64,128-147`、`docs/adr/record-excluded-positions-with-a-reason.md:14-18` | 層1 | A |
| SP-G19 | SP2 | 開始局面候補の枚数と手数の境界である。40手未満、40手、20手間隔の内外、盤上46枚と47枚で候補列がどう変わるかを確かめる。 | `crates/minase/src/bin/minase/lishogi_import/filter.rs:150-152`、`replay.rs:38-46` | 層1 | A |
| SP-G20 | SP2 | 通常取り込みでの、再生時に除外された後の同一IDの扱いである。先にメタデータ検査を通過して再生時に除外されたIDも重複判定に残るため、先行する再生不合法の対局と後続する同一IDの正常局の組と、先行局がメタデータで除外された組とを比較して照合する。 | `crates/minase/src/bin/minase/lishogi_import/filter.rs:62-65` | 層1 | A |
| SP-G21 | SP2 | 教師統計の合法手数の分布である。合法手数の平均・分位点・最大値を、合法手数を独立に数えられる小さな局面を用い、ファイルに記された規則の適用、終局面の算入、反復履歴を使わない集計が行われることを確かめる。 | `crates/minase/src/bin/minase/teacher_stats.rs:1-2,177-191,208-212` | 層1 | A |
| SP-G22 | SP2 | 持ち時間情報の優先順である。空でない`speed`、`speed`が空文字列かつ`clock`がオブジェクトである入力、`daysPerTurn`だけの入力、複数欄の競合、どれも使えない入力を区別し、`speed`が省略または空文字列のとき`clock`オブジェクトから`"realTime"`、非nullの`daysPerTurn`から`"correspondence"`を導くことを確かめる。 | `crates/minase/src/bin/minase/lishogi_import/label.rs:38-48`、`input.rs:49-62`、`crates/minase/src/bin/minase/lishogi_import/input.rs:49-60`、`label.rs:42-45` | 層1 | A、B |
| SP-G23 | SP2 | 外部入力の数値あふれと行単位の入力契約である。空行、必須の`moves`だけの欠落、レートの`i32`範囲外、未知キーを含む正常行、非ASCII空白を含むIDについて、受理される値・エラーの原因型・行番号を確かめる。 | `crates/minase/src/bin/minase/lishogi_import/input.rs:5-26,92-113` | 層1 | A |
| SP-G24 | SP2 | `minase_mnsd_reader`のRustユニットテスト22件の自動検査経路である。独立ワークスペースのため`cargo nextest run --workspace`、CIの全ジョブ、標準検査の手順のいずれにも含まれず、22件が実行されていない。CIとマージ前の標準検査コマンドに加える。 | `tools/train/zero/mnsd_reader/Cargo.toml:8`、`Cargo.toml:2`、`.github/workflows/ci.yml`、`docs/guides/testing-operations.md:45-64,155-169`、`docs/adr/archive/read-lishogi-mnsd-into-the-zero-trainer-and-build-control-planes-in-a-rust-extension.md:48` |  | B |
| SP-G25 | SP2 | `minase_mnsd_reader`が反復履歴を無視して`MoveGenerator::generate_moves`で合法手列を生成する契約である。既存テストはすべて`R1`の棋譜で履歴ありの`Game::legal_moves`と差が出ないため、`R2`で禁止手が生じる最小手順で確かめる。 | `tools/train/zero/mnsd_reader/src/lib.rs:25`、`mnsd_reader/src/tests.rs` | 層1 | B |
| SP-G26 | SP2 | `minase data lishogi openings`の除外条件と候補選別境界である。`openings = true`での`Variant`・`InitialSfen`・`Bot`・`Duplicate`の除外、盤上駒数47枚と46枚の境界、探索前に合法手がない候補が`excluded_no_legal_moves`として計上されることを確かめる。 | `crates/minase/src/bin/minase/lishogi_import/filter.rs:15-21,59-60,111-122`、`replay.rs:37-41`、`label.rs:106-109` | 層1 | B |
| SP-G27 | SP2 | `minase data teacher-stats`の合法手数集計（`legal_moves`）・容量見積もり（`bytes_per_position`、`gb_per_million_positions`）と、`end_reason`の15分岐のうち件数0のまま未検証の11分岐（`WinReason::Stalemate` → `"win_no_legal_move"`、`Outcome::MateInThree` → `"win_mate_in_three"`など）である。 | `crates/minase/src/bin/minase/teacher_stats.rs:1-2,115-138,184-212`、`teacher_stats/tests.rs` | 層1 | B |
| SP-G28 | SP2 | `lishogi_import`の`games`・`openings`引数の値域検査である。`Operation::Games`の`--seed`の必須性と`0`拒否、`Common`の`--nodes 0`・`--concurrency 0`・`--hash-mb 0`の拒否を確かめる。 | `crates/minase/src/bin/minase/lishogi_import/cli.rs:18-58`、`docs/guides/testing-minase-rules.md#L51` | 層1 | B |
