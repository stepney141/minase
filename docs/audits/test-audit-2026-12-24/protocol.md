# 通信プロトコルUSIとCECP、実行ファイルの入口の候補と欠落（テストの棚卸し監査、2026年12月24日）

[テストの棚卸し監査（2026年12月24日）](../test-audit-2026-12-24.md)のうち、通信プロトコルUSIとCECP、実行ファイルの入口の範囲について、候補ごとの処置と、テストがない振る舞いの一覧を収める。
監査はこの範囲を次の3つに分けて行った。
テスト数は、Rustではソース上の`#[test]`の数、Pythonでは`def test_`の数であり、「前」は基準コミット`b13bf8f5`、「後」は適用後の値である。

| 記号 | 範囲 | テスト数（前→後） |
|---|---|---:|
| PR1 | USIの本体（protocol/usi.rs）、エンジンの共通部（protocol/engine.rs）、USIの診断コマンド | 85→88 |
| PR2 | USIの独自コマンド（usi/local）とUSIのテスト群（usi/tests/） | 136→139 |
| PR3 | CECP（protocol/cecp.rs）、実行ファイルの入口（main、io_log、usi_random）、および関連する統合テスト（crates/minase/tests/の一部） | 74→75 |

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
| A PR1-18、B PR1-03 | 削除、補強または書き直し | `crates/minase/src/protocol/usi/diagnostics.rs`の`finish_preserves_runtime_failure_source_without_end` | 適用 |
| A PR1-16、B PR1-01 | 補強または書き直し | `crates/minase/src/protocol/usi/diagnostics.rs`の`random_play_defaults_flags_and_numeric_bounds_follow_the_contract`、`bench_defaults_order_and_boundaries_follow_the_contract` | 適用 |
| A PR1-17、B PR1-02 | 補強または書き直し | `crates/minase/src/protocol/usi/diagnostics.rs`の`diagnostics_flush_every_line`、`perft_zero_flushes_each_line_through_the_terminator`、`bench_allocation_failure_retains_its_cause_and_stops_the_session` | 適用 |
| B PR1-09 | 削除 | `crates/minase/src/protocol/usi.rs`の`byoyomi_go_requests_keep_the_session_margin_and_workers` | 見送り |
| B PR1-04 | 統合 | `crates/minase/src/protocol/usi.rs`の`draw_value_r1_selects_the_root_side_option`、`draw_value_r1_parsing_accepts_signed_bounds_and_preserves_rejected_values` | 見送り |
| B PR1-05 | 統合 | `crates/minase/src/protocol/usi.rs`の`native_usi_threads_256_reaches_the_searcher`、`threads_accepts_boundaries_and_rejects_invalid_values` | 見送り |
| B PR1-07 | 統合 | `crates/minase/src/protocol/usi.rs`の`resignation_repetition_band_is_excluded_at_every_threshold`、`article_31_resignation_repetition_band_returns_a_legal_move_or_resigns` | 見送り |
| B PR1-06、A PR1-05（値の検査） | 補強または書き直し、統合 | `crates/minase/src/protocol/usi.rs`の`resign_value_validates_bounds_and_keeps_previous_value` | 適用 |
| A PR1-05（延期） | 補強または書き直し | `crates/minase/src/protocol/usi.rs`の`resignation_option_changes_wait_until_running_result_is_released` | 適用 |
| A PR1-06 | 補強または書き直し | `crates/minase/src/protocol/usi.rs`の`resignation_uses_adopted_score_without_repeating_info` | 適用 |
| A PR1-08 | 補強または書き直し | `crates/minase/src/protocol/usi.rs`の`stop_reasons_have_distinct_protocol_words` | 適用 |
| A PR1-03 | 補強または書き直し | `crates/minase/src/protocol/usi.rs`の`ruleset_changes_latch_until_the_next_game` | 適用 |
| A PR1-01 | 補強または書き直し | `crates/minase/src/protocol/usi.rs`の`invalid_positions_are_rejected_atomically`、`ponder_last_move_replacement_matches_replay_and_is_atomic`、`article_31_ponder_last_move_replacement_matches_replay_and_is_atomic` | 適用 |
| A PR1-02 | 補強または書き直し | `crates/minase/src/protocol/usi.rs`の`article_31_incremental_and_replaced_positions_match_full_replay`、`article_31_r1_incremental_and_full_replay_draw_at_the_fourth_occurrence` | 適用 |
| A PR1-04 | 補強または書き直し | `crates/minase/src/protocol/usi.rs`の`search_driver_ignores_stale_events_and_requires_the_matching_searcher` | 適用 |
| A PR1-07 | 補強または書き直し | `crates/minase/src/protocol/usi.rs`の`hash_rejects_invalid_sizes_and_resizes_without_changing_the_game` | 一部適用 |
| A PR1-09 | 補強または書き直し | `crates/minase/src/protocol/usi.rs`の`ponder_accepts_finite_limits_and_ignores_usi_ponder_option`、`ponder_accepts_finite_limits`、`usi_ponder_false_does_not_suppress_a_legal_prediction` | 適用 |
| A PR1-10 | 補強または書き直し | `crates/minase/src/protocol/usi.rs`の`ponder_channel_withholds_completed_result_until_hit`、`ponder_invalid_hits_and_discard_commands_preserve_lifecycle_contracts` | 適用 |
| A PR1-11 | 補強または書き直し | `crates/minase/src/protocol/usi.rs`の`ponder_held_results_release_once_or_are_discarded` | 適用 |
| A PR1-12 | 補強または書き直し | `crates/minase/src/protocol/usi.rs`の`go_depth_returns_a_deterministic_legal_bestmove_without_applying_it` | 適用 |
| A PR1-13 | 補強または書き直し | `crates/minase/src/protocol/usi.rs`の`handshake_declares_ruleset_before_variant_and_ends_with_usiok` | 適用 |
| A PR1-14、B PR1-08 | 補強または書き直し | `crates/minase/src/protocol/usi.rs`の`direct_evaluation_displays_both_terms_in_centipawns`、`diagnostic_evaluation_obeys_structure_order_and_integer_arithmetic` | 適用 |
| A PR1-15 | 補強または書き直し | `crates/minase/src/protocol/usi.rs`の`diagnostic_tt_formats_current_entry_fields` | 適用 |
| A PR1-19 | 補強または書き直し | `crates/minase/src/protocol/usi.rs`の`startpos_is_read_as_the_chu_shogi_initial_position`、`article_5_startpos_is_read_as_the_chu_shogi_initial_position`、`diagnostic_startpos_board_matches_rules`ほか3件 | 適用 |
| A PR1-20 | 補強または書き直し | `crates/minase/src/protocol/usi.rs`の`ponder_prediction_uses_adopted_pv_and_rejects_illegal_or_finishing_moves` | 適用 |
| A PR2-01／B PR2-07 | 補強または書き直し | `crates/minase/src/protocol/usi/tests/mcts_options.rs`の`mcts_handshake_declares_options_in_order_and_ignores_tuning_names` | 適用 |
| A PR2-02／B PR2-06 | 補強または書き直し | `crates/minase/src/protocol/usi/tests/mate.rs`の`stop_and_completion_race_still_reports_exactly_one_checkmate`、`script_drains_deferred_isready_after_reclaiming_unbounded_mate_at_eof`、`eof_during_unbounded_mate_reclaims_the_search_and_drains_deferred_isready` | 適用 |
| B PR2-01 | 削除 | `crates/minase/src/protocol/usi/local/tests.rs`の`search_poll_passes_the_maximum_ply_to_the_host_without_truncation` | 見送り |
| B PR2-09 | 統合 | `crates/minase/src/protocol/usi/tests/mcts_options.rs`の`verbose_movestats_completed_ponder_emits_before_release_once`、`completed_ponder_reports_its_clock_budget_once` | 見送り |
| A PR2-08 | 補強または書き直し | `crates/minase/src/protocol/usi/local/tests.rs`の`local_mate_checks_deadlines_before_search_and_before_accepting_a_short_result` | 残件 |
| A PR2-03 | 補強または書き直し | `crates/minase/src/protocol/usi/tests/mate.rs`の`channel_shortest_stop_preserves_the_mate_already_accepted`、`shortest_stopped_at_first_accepted_mate_returns_that_proof` | 適用 |
| A PR2-04 | 補強または書き直し | `crates/minase/src/protocol/usi/tests/mate.rs`の`shortest_reports_multi_ply_mate_and_preserves_the_line_at_the_visit_limit` | 適用 |
| A PR2-05 | 補強または書き直し | `crates/minase/src/protocol/usi/tests/mate.rs`の`articles_21_3_and_32_e1_rule_switch_changes_the_verified_sequence`、`article_12_4_mate_reports_the_lions_intermediate_capture_square`、`articles_12_4_and_21_5_mate_reports_the_lions_two_royal_captures` | 適用 |
| A PR2-06／B PR2-04 | 補強または書き直し | `crates/minase/src/protocol/usi/tests/mate.rs`の`mate_goal_accepts_advertised_choices_and_rejects_invalid_updates`、`mate_cook_options_accept_their_ranges_and_keep_settings_on_invalid_updates`、`cook_settings_do_not_change_a_shortest_or_any_goal` | 適用 |
| A PR2-07 | 補強または書き直し | `crates/minase/src/protocol/usi/tests/mate.rs`の`mate_cook_output_preserves_the_status_and_formats_the_divergence_from_the_branch_position` | 適用 |
| A PR2-09 | 補強または書き直し | `crates/minase/src/protocol/usi/local/tests.rs`の`local_go_after_mate_reallocates_the_table_without_another_isready` | 適用 |
| A PR2-10 | 補強または書き直し | `crates/minase/src/protocol/usi/local/tests.rs`の`local_mate_yields_from_a_deep_search_and_reports_stop_once` | 適用 |
| A PR2-11 | 補強または書き直し | `crates/minase/src/protocol/usi/tests/mate.rs`の`mate_table_creation_failure_has_only_the_allocation_error_key` | 適用 |
| A PR2-12 | 補強または書き直し | `crates/minase/src/protocol/usi/tests/mate.rs`の`finite_eof_reports_stable_stats_for_a_budget_that_cannot_verify_mate` | 適用 |
| A PR2-13／B PR2-02 | 補強または書き直し | `crates/minase/src/protocol/usi/tests/diagnostics.rs`の`invalid_diagnostic_arguments_leave_the_session_running` | 適用 |
| B PR2-03 | 補強または書き直し | `crates/minase/src/protocol/usi/tests/diagnostics.rs`の`parse_position_accepts_basic_and_extended_and_rejects_invalid_state` | 適用 |
| A PR2-14 | 補強または書き直し | `crates/minase/src/protocol/usi/tests/diagnostics.rs`の`diagnostics_preserve_game_settings_and_search_state` | 適用 |
| A PR2-15 | 補強または書き直し | `crates/minase/src/protocol/usi/tests/diagnostics.rs`の`bench_command_reports_only_requested_measured_runs`、`bench_search_stats_report_each_measured_run_and_aggregate_in_order` | 適用 |
| A PR2-16 | 補強または書き直し | `crates/minase/src/protocol/usi/tests/mcts_options.rs`の`running_mcts_ponderhit_notifies_the_search_handle` | 適用 |
| A PR2-17 | 補強または書き直し | `crates/minase/src/protocol/usi/tests/multipv.rs`の`multipv_changes_preserve_tables_and_take_effect_after_the_current_search` | 適用 |
| A PR2-18 | 補強または書き直し | `crates/minase/src/protocol/usi/tests/nn_diagnostics.rs`の`nn_eval_uses_prepared_inference_and_preserves_fixture_and_batch_order` | 適用 |
| A PR2-19 | 補強または書き直し | `crates/minase/src/protocol/usi/tests/diagnostics.rs`の`perft_uses_active_move_rules_until_the_next_game`、`article_30_perft_uses_active_move_rules_until_the_next_game`、`perft_counts_a_finished_game_without_adjudication`ほか1件、`crates/minase/src/protocol/usi/tests/mcts_options.rs`の`eval_reports_moves_present_and_absent_under_two_rules`、`article_30_p2_eval_reports_moves_present_and_absent_under_two_rules`、`hachu_default_rules_search_from_position_to_go`ほか1件 | 一部適用 |
| A PR2-20／B PR2-05 | 補強または書き直し | `crates/minase/src/protocol/usi/tests/mate.rs`の`go_mate_requires_adjacent_positive_limits_without_other_go_arguments`、`evalfile_reselection_requires_another_isready_even_with_the_same_path`、`go_mate_accepts_maximum_time_and_visit_limits_without_truncating`ほか1件 | 適用 |
| B PR2-08 | 補強または書き直し | `crates/minase/src/protocol/usi/tests/mcts_options.rs`の`model_option_is_mcts_only_and_requires_a_value` | 適用 |
| B PR2-10 | 削除 | `crates/minase/src/protocol/usi/tests/mcts_options.rs`の`mcts_real_search_returns_multiple_legal_ranked_lines` | 適用 |
| B PR2-11 | 補強または書き直し | `crates/minase/src/protocol/usi/tests/tuning.rs`の`tuning_usi_contract_in_isolated_process` | 適用 |
| A PR3-01 | 補強または書き直し | `crates/minase/src/protocol/cecp.rs`の`usermove_triggers_exactly_one_automatic_reply`、`force_applies_both_sides_without_replies`、`go_adopts_the_current_side_and_rejects_out_of_game_states` | 適用 |
| A PR3-02 | 補強または書き直し | `crates/minase/src/protocol/cecp.rs`の`stop_class_commands_discard_the_running_search`、`move_now_and_queued_commands_complete_in_order` | 適用 |
| A PR3-03 | 補強または書き直し | `crates/minase/src/protocol/cecp.rs`の`ruleset_rejections_keep_session_alive_except_new`、`variant_accepts_only_exact_chu`、`required_feature_rejections_terminate_the_session` | 適用 |
| A PR3-04 | 補強または書き直し | `crates/minase/src/protocol/cecp.rs`の`article_33_first_ruleset_applies_lishogi_to_the_first_new`、`crates/minase/src/bin/minase/usi_random.rs`の`ruleset_delegates_to_the_shared_usi_grammar`、`article_33_ruleset_rejects_mixed_presets_and_applies_lishogi` | 適用 |
| A PR3-05／B PR3-03 | 補強または書き直し | `crates/minase/src/protocol/cecp.rs`の`time_commands_are_accepted_and_normalized_to_milliseconds` | 適用 |
| A PR3-06／B PR3-01／B PR3-02 | 補強または書き直し、統合 | `crates/minase/src/protocol/cecp.rs`の`cores_accepts_boundaries_and_rejects_invalid_values`、`native_cecp_cores_256_reaches_the_searcher` | 適用 |
| A PR3-07／B PR3-04 | 補強または書き直し | `crates/minase/src/protocol/cecp.rs`の`oversized_memory_is_rejected_and_the_session_continues`、`memory_rejects_invalid_values_without_changing_capacity` | 一部適用 |
| A PR3-08 | 補強または書き直し | `crates/minase/src/bin/minase/usi_random.rs`の`handshake_declares_ruleset_and_seed_defaults` | 適用 |
| A PR3-09 | 補強または書き直し | `crates/minase/tests/io_log.rs`の`usi_session_records_handshake_search_and_exact_stdout`、`cecp_session_records_both_directions`、`logging_preserves_stdout_byte_for_byte` | 一部適用 |
| A PR3-10／B PR3-05 | 補強または書き直し | `crates/minase/tests/network_loading.rs`の`preparation_rejects_missing_unreadable_and_invalid_networks_with_typed_causes`、`usi_isready_reports_missing_eval_file_and_ends_session` | 適用 |
| A PR3-11 | 補強または書き直し | `crates/minase/tests/network_loading.rs`の`cecp_new_prepares_before_returning` | 適用 |
| A PR3-12 | 補強または書き直し | `crates/minase/src/protocol/cecp.rs`の`promotion_suffixes_are_interpreted_on_the_final_leg_only`、`article_9_18_26_promotion_suffixes_are_interpreted_on_the_final_leg_only` | 適用 |
| A PR3-13 | 補強または書き直し | `crates/minase/src/protocol/cecp.rs`の`setboard_takes_two_fields_ignores_extras_and_fails_atomically` | 適用 |
| A PR3-14 | 補強または書き直し | `crates/minase/src/protocol/cecp.rs`の`at_at_plays_a_canonical_jitto_or_is_rejected`、`illegal_moves_use_the_two_canonical_forms`、`an_engine_finishing_move_emits_move_then_result_once`ほか1件、`crates/minase/tests/debugging_tools.rs`の`perft_accepts_d_output_with_lion_and_deferred_promotion` | 適用 |

## テストがない振る舞い

次の表は、規範文書に定めがあるのに、対応するテストが見つからなかった振る舞いである。
両分析者がソースと規範文書を静的に突き合わせて挙げたものであり、今回の作業ではテストを追加していない。
同じ範囲で両分析者が同じ振る舞いを挙げた項目は1行にまとめ、指摘者を「A、B」とした。
「根拠の場所」の行番号は基準コミット`b13bf8f5`のものである。
「置く層」は、[minaseのテストの手引き](../../guides/testing-minase-rules.md)の「検証の層」の番号であり、分析者が示した場合だけ記した。

| 番号 | 範囲 | テストがない振る舞い | 根拠の場所 | 置く層 | 指摘者 |
|---|---|---|---|---|---|
| PR-G01 | PR1 | 通常の`go`の重複引数と矛盾する制限を拒否する。`depth`、`nodes`、時間引数、`ponder`、`infinite`の重複と、`infinite`と有限制限との併用を個別に拒否することを確かめる。 | `crates/minase/src/protocol/usi.rs:1703-1715`、`docs/guides/usi-extensions.md:158-160` | 層1 | A |
| PR-G02 | PR1 | 時計の負値、桁あふれ、値の欠落、手番側の時計値がすべて0の指定を拒否する。`movetime 0`、`nodes 0`、相手の残り時間だけが正の指定も拒否されることを確かめる。 | `crates/minase/src/protocol/usi.rs:1703-1715,1834-1849` | 層1 | A |
| PR-G03 | PR1 | 末尾置換で終局する場合の状態遷移を検査する。置換が初めて終局させた場合の`newly_finished`、終局後の再置換の拒否、局面と手数の保持を確かめる。 | `crates/minase/src/protocol/engine.rs:9-21,460-488` | 層1 | A |
| PR-G04 | PR1 | 末尾置換の基準局面を消す操作と保つ操作を検査する。空の延長後には再置換でき、`ApplyMove`後は`NoPreviousMove`となることを確かめる。 | `crates/minase/src/protocol/engine.rs:86-96,446-448,507` | 層1 | A |
| PR-G05 | PR1 | 検索中の公開ドライバの誤用を拒否し、返却後に復帰する。探索中の待機用入力、待機中の探索用入力、空の読み筋を持つ進捗と完了のそれぞれを拒否し、別の正しい要求の処理を妨げないことを確かめる。 | `crates/minase/src/protocol/usi.rs:400-411,625-633,676-681`、`crates/minase/src/protocol/usi.rs:376-386`、`:608-616`、`:649-667,691-693` | 層1 | A、B |
| PR-G06 | PR1 | `go infinite`の自然完了後の保留と破棄を検査する。`stop`前に完了イベントを受けても着手を出さず、`ponderhit`では解放せず、`gameover`、`quit`、入力切断では破棄することを確かめる。 | `crates/minase/src/protocol/usi.rs:68-79,756` | 層1 | A |
| PR-G07 | PR1 | 同期に失敗した後の診断対象を検査する。受理済みの局面がある状態で`position`が拒否され、`d`、`eval`、`tt`が旧局面を参照できる一方、`go`は拒否されることを確かめる。 | `crates/minase/src/protocol/usi.rs:1457-1468` | 層1 | A |
| PR-G08 | PR1 | 置換表の子局面の値と非破壊性を検査する。既知の子局面に詰み帯の項目を入れ、1手分を補正した子の手番視点の値、対象手の行、再照会後の項目保持を確かめる。 | `crates/minase/src/protocol/usi.rs:2361-2383`、`docs/guides/debugging.md:263-271` | 層1 | A |
| PR-G09 | PR1 | USIで表現できない裁定を拒否する。投了と合意引き分けを`state`の通常の勝敗語彙として出さないことを確かめる。現在のUSI入力だけではこの状態を構築できない。 | `docs/guides/usi-commands.md:59-65`、`crates/minase/src/protocol/usi.rs:2423,2432` | 層1 | A |
| PR-G10 | PR1 | 診断中の書き込み失敗とフラッシュ失敗を検査する。途中の行で`BrokenPipe`を返したときに成功の終端を追加せず、元のI/Oエラーを失わないことを確かめる。 | `crates/minase/src/protocol/usi.rs:400-405`、`crates/minase/src/protocol/usi/diagnostics.rs:195-212` | 層1 | A |
| PR-G11 | PR1 | 通常の`go`で、同じ引数の重複、`infinite`と`depth`・`nodes`・`movetime`・時計制限との併用、時間・ノード引数の欠落や負値や`0`（`nodes 0`、`movetime 0`、手番側の3つの時計がすべて`0`）を拒否する。誤って受理や上書きを許すと思考制限が消失する。 | `docs/guides/usi-extensions.md`「go」節、`crates/minase/src/protocol/usi.rs:1700-1716` | 層1 | B |
| PR-G12 | PR1 | `EngineCommand::ReplaceLastMove`が終局手を適用したときの`EngineLifecycle::Finished`遷移と`newly_finished`通知、および`EngineCommand::ApplyMove`実行後に保存スナップショットが消去され、後続の`ReplaceLastMove`が`NoPreviousMove`で拒否されることを検査する。 | `crates/minase/src/protocol/engine.rs:5-15`、`crates/minase/src/protocol/engine.rs:89-99` | 層1 | B |
| PR-G13 | PR1 | `position`拒否時の具体的なエラー文言契約を検査する。不合法手に対する入力USI表記つきの`illegal move '<表記>': <原因>`、`position startpos`の余分な欄、種別欠落や未知種別を区別することを確かめる。 | `crates/minase/src/protocol/usi.rs:1174-1190` | 層1 | B |
| PR-G14 | PR1 | 診断コマンド`random-play`が進行中の対局の`active`規則ではなく最後に受理した`RuleSet`（`pending`規則）を使うことを検査する。出力行`info string rules:`を照合する。 | `docs/guides/usi-commands.md`「random-play」節、`crates/minase/src/protocol/usi/diagnostics.rs:256,268`、`crates/minase/src/protocol/usi/tests/diagnostics.rs:241` | 層1 | B |
| PR-G15 | PR1 | 独自コマンド`tt`の子局面の置換表ヒット表示、子局面（根から1手）の詰み評価値補正、最善手が「じっと」の場合に合法性を検証したうえで表記を補完することを検査する。 | `docs/guides/usi-commands.md`「tt」節、`crates/minase/src/protocol/usi.rs:2337-2396` | 層1 | B |
| PR-G16 | PR1 | 後続の`position`が拒否されて未同期になった対局で、`d`・`eval`・`tt`が保持局面を照会できることを検査する。また`Simple`（HalfKP_vm）ネットで基準王駒が一意に定まらない局面の`eval`がエラー応答を返すことを確かめる。 | `crates/minase/src/protocol/usi.rs:1441-1455`、`docs/guides/usi-commands.md`「eval」節 | 層1 | B |
| PR-G17 | PR2 | 詰み探索の古いIDの通知で進行中の要求が壊れないことを検査する。古い進捗、完了、放棄を無視し、別IDの各操作後も正しいIDの結果だけを1回返すことを公開イベント入口で確かめる。 | `crates/minase/src/protocol/usi/mate.rs:232-245,275-305,330-335` | 層1 | A |
| PR-G18 | PR2 | 詰み探索を挟んでもMCTS探索木を保持する。同じ根で通常探索を2回行い、間に`go mate`を挟んだ場合と挟まない場合の`movestats root reused`を比較する。`mate.rs:654`は準備状態を検査するが木の保持は検査しない。`Searcher::release_transposition_table_for_mate`が誤って`engine.clear()`を呼ぶ退行も検出する。 | `docs/guides/usi-extensions.md:203-206`、`docs/guides/usi-extensions.md`「寿命と探索資源」（208行目）、履歴持ち越しのADR第60行、`docs/adr/carry-histories-within-a-game-allocate-them-when-the-native-searcher-is-prepared-and-release-the-transposition-table-for-usi-mate-requests.md`「決定」節、`crates/minase/src/protocol/usi.rs:58`、`crates/minase/src/search/searcher.rs:479`、`crates/minase/src/protocol/usi/mate.rs:654` | 層1 | A、B |
| PR-G19 | PR2 | 詰み探索へ反復履歴を完全に引き渡す。反復履歴を持つ対局の`MateRequest.game`と、同じ盤面だけを復元した対局を、第24条と第31条による合法手または裁定の差で区別する。 | `crates/minase/src/protocol/usi/mate.rs:35-37` | 層1 | A |
| PR-G20 | PR2 | 詰み探索中の設定変更を次の要求にだけ適用する。`MateGoal`と余詰の設定を探索中に変更し、現在の応答と次の要求の両方を検査する。 | `docs/guides/usi-extensions.md:213,219`、`docs/guides/usi-extensions.md`「オプション」「探索中のコマンド」、`crates/minase/src/protocol/usi/tests/mate.rs:1013` | 層1 | A、B |
| PR-G21 | PR2 | ローカルホストの未来の受信時刻（`ReceiptAfterClock`）と、`go`より前の`ponderhit`（`PonderHitBeforeGo`）を検査する。誤った着手を返さず、次の要求を受理できることも確かめる。 | `crates/minase/src/protocol/usi/local.rs:283-285,587-589,609-616` | 層1 | A |
| PR-G22 | PR2 | ローカルセッション構築時の容量と秒読み余裕の境界を拒否する。既定容量0、既定容量が上限超過、バイト換算の桁あふれ、余裕60,000と60,001を検査する。容量上限分の置換表は確保しない。 | `crates/minase/src/protocol/usi/local.rs:423-447`、`crates/minase/src/protocol/usi/local.rs:208-221, 442-466`、`crates/minase/src/protocol/usi/local/tests.rs:534` | 層1 | A、B |
| PR-G23 | PR2 | `mate-stage name=upper`の出力と上界の更新を検査する。上界を更新した進捗を公開の`handle_mate_progress`に渡し、工程名、手数、訪問数、通知順を比較する。 | `docs/guides/usi-extensions.md:238-249` | 層1 | A |
| PR-G24 | PR2 | 詰みの統計行で棄却理由を区別する。完了イベントで`approx_immediate_draw`、`approx_repetition`、`approx_max_ply`、`contradiction`を区別し、いずれも検証済みの不詰として返さないことを確かめる。 | `docs/guides/usi-extensions.md:283-299` | 層1 | A |
| PR-G25 | PR2 | MCTSの`PolicyTemperature`のUSI入力境界を検査する。10、1,000、9、1,001、非整数、欠落、拒否後の前値保持を確かめる。 | `docs/guides/usi-extensions.md:399`、`crates/minase/src/protocol/usi.rs:1017` | 層1 | A |
| PR-G26 | PR2 | `nn-eval`の書き込み失敗と原因の伝播を検査する。存在しない親ディレクトリを指定し、パス、`io::Error`、終端なし、後続コマンド未処理を実ファイルで確かめる。`nn-fixture`の書き込み失敗と`nn-eval`の推論失敗は別の分岐である。 | `docs/guides/usi-commands.md:181-185,272-289`、`crates/minase/src/diagnostics/nn_eval.rs:48-81` | 層1 | A |
| PR-G27 | PR2 | `LocalUsiSession`でホスト時刻の未来受信時刻（`ReceiptAfterClock`）・`go`以前の的中時刻（`PonderHitBeforeGo`）・負値および桁あふれミリ秒を拒否する。`local/tests.rs:419`は`NaN`と`ClockWentBackwards`しか検査していない。 | `crates/minase/src/protocol/usi/local.rs:286-297`、`crates/minase/src/protocol/usi/local.rs:554-600` | 層1 | B |
| PR-G28 | PR2 | `Protocol::run`（`UsiProtocol::run_script`）での`go mate`の実行、有限上限の完走、無制限要求の入力終端での破棄を検査する。既存テストがすべて`run_channel`を呼んでいるため未検証である（候補`PR2-06`）。 | `crates/minase/src/protocol/usi/channel.rs:460-467`、`docs/guides/usi-extensions.md`「上限つき要求と入力ストリーム終了」 | 層1 | B |
| PR-G29 | PR2 | `LocalUsiSession`で名前欠落の`setoption`がエラー応答となることと、ネイティブ専用の5つの診断コマンド（`perft`、`bench`、`nn-fixture`、`nn-eval`、`random-play`）が未知コマンドとして拒否されることを検査する。 | `crates/minase/src/protocol/usi.rs:24-30`、`crates/minase/src/protocol/usi.rs:435-437, 474-483`、`crates/minase/src/protocol/usi.rs:1085-1089` | 層1 | B |
| PR-G30 | PR3 | CECPで`new`を経ずに対局開始時の規則を確定する経路を検査する。異なる次局の規則を設定し、不正な`setboard`では未確定、最初に受理した`setboard`で確定、対局中の再設定では切り替わらないことをCECPのコマンド列で確かめる。 | `docs/adr/commit-pending-rules-on-first-position.md:17-19` | 層1 | A |
| PR-G31 | PR3 | CECPの時計不足を探索開始時に外部へ通知する経路を検査する。`time`だけを設定した`go`が該当する`tellusererror`を返し、着手を出さずに復帰することを確かめる。`start_search`が`Engine::ply()`を時計へ渡す配線も確かめる。 | `crates/minase/src/protocol/cecp.rs:956-963`、`crates/minase/src/search/error.rs:36-38,67-68`、`crates/minase/src/protocol/cecp.rs:94-101,293-302`、`crates/minase/src/protocol/engine.rs:284-292` | 層1 | A、B |
| PR-G32 | PR3 | CECPの対局間の表の初期化を検査する。表に番兵を書いた後に`new`、規則変更の受理、または同一容量の`memory`再指定を行うと番兵が消え、不正な指定では残ることを確かめる。既存のCECPテストは主に`cores`の変更を扱う。 | `docs/adr/carry-histories-within-a-game-allocate-them-when-the-native-searcher-is-prepared-and-release-the-transposition-table-for-usi-mate-requests.md:62-63` | 層1 | A |
| PR-G33 | PR3 | 終局後の`setboard`を拒否し、`result`後に復帰する。終局手の後は正しい盤面でも拒否し、外部の`result`後には同じ盤面を受理することを確かめる。 | `crates/minase/src/protocol/cecp.rs:696-698`、`crates/minase/src/protocol/engine.rs:8-11` | 層1 | A |
| PR-G34 | PR3 | CECPの`memory`の入力境界を検査する。0、欠落、非数、65,537、整数の桁あふれに対する拒否と状態不変、65,536の受理を確かめる。上限の受理は64 GiBを確保せずに検査できる解析境界が要る。 | `crates/minase/src/protocol/cecp.rs:843-854`、`docs/guides/testing-minase-rules.md:92,142-155` | 層1 | A |
| PR-G35 | PR3 | 自動応手を開始した後の入力エラーを検査する。探索中のチャネルまたは待機中の`run_channel`へ既知の`io::Error`を渡し、着手の出力がなく、探索を停止・合流させたうえで原因が呼び出し元へ返ることを確かめる。 | `crates/minase/src/protocol/cecp.rs:328-342,383-390,410-416`、`crates/minase/src/protocol/cecp.rs:333-334,351,377-380,404-407`、`docs/adr/record-protocol-io-with-a-launch-argument.md`「決定」節 | 層1 | A、B |
| PR-G36 | PR3 | CECPの`EvalFile`再指定による資源の初期化を検査する。同じパスの再指定を含め、評価ネットの未準備化、表の内容の初期化、次の準備での再読込を確かめる。`network_loading.rs:183`は別パスの読み取り失敗のみ扱う。 | 履歴管理ADRの`:52`、`crates/minase/tests/network_loading.rs:183` | 層1 | A |
| PR-G37 | PR3 | ランダムエンジンのシード再設定と不正入力後の状態保持を検査する。局内で乱数を消費した後の同じシードの再指定、値欠落、非整数、桁あふれ、拒否後の応答列、および拒否時に既存の乱数生成器を保つことを確かめる。 | `crates/minase/src/bin/minase/usi_random.rs:104-129`、`docs/plans/archived/match-harness.md:94-95`、`crates/minase/src/bin/minase/usi_random.rs:122-130` | 層1 | A、B |
| PR-G38 | PR3 | 出力ログのCRとバイト列の保存を検査する。CRLFの出力、非UTF-8の受理済みバイト列、書き込みをまたぐ改行をバイト単位で照合する。入力側のCRLF除去とは逆の契約である。 | `crates/minase/src/bin/minase/io_log.rs:20-22` | 層1 | A |
| PR-G39 | PR3 | ログ記録失敗が実行ファイルへ伝播することを検査する。セッション途中の失敗から終了コード1までの結合が未確認である。失敗する書き込み先を通常の入出力境界から与える層1のテストと、実行ファイルの終了処理を確かめる代表例のテストで分担する。 | `docs/adr/record-protocol-io-with-a-launch-argument.md:18-20`、`crates/minase/src/bin/minase/engine.rs:13-15` | 層1 | A |
| PR-G40 | PR3 | CECPで新規対局、規則変更、置換表の容量指定、`EvalFile`再設定を行うと履歴表と置換表が消去されることを検査する。2回目以降の`new`、受理された`option RuleSet=`、受理された`memory`（同値再指定を含む）、`option EvalFile=`では両表が消去され、拒否時は保持されることを確かめる。CECP側は`cores`しか検証していない。 | `docs/adr/carry-histories-within-a-game-allocate-them-when-the-native-searcher-is-prepared-and-release-the-transposition-table-for-usi-mate-requests.md`「決定」節、`crates/minase/src/protocol/cecp.rs:658-660,791-795,842`、`crates/minase/src/protocol/cecp.rs:1558,1574` | 層1 | B |
| PR-G41 | PR3 | CECPのエンジン着手送出で、2段階移動を`move <第1レグ>,`と`move <第2レグ>`の2行に分割して出力することを検査する。1手で王駒を2段階捕獲する強制局面を用いる。既存テストは1レグの指し手しか送出していない。 | `crates/minase/src/protocol/cecp.rs:578-598`、`docs/research/cecp.md`第5章「複数レグ指し手」、`crates/minase/src/protocol/cecp.rs:1824,1951` | 層1 | B |
| PR-G42 | PR3 | CECPの探索開始失敗（`StartError::UnsupportedRoot`等）で`failure.searcher`を`self.searcher`へ戻し、`tellusererror`を出すことを検査する。HalfKP_vmネットで王駒アンカーが一意でない局面を使う。回収が漏れると直後のコマンドでパニックする。 | `crates/minase/src/protocol/cecp.rs:314-322` | 層1 | B |
| PR-G43 | PR3 | CECPの内部裁定による終局後（`EngineLifecycle::Finished`）の`setboard`と`usermove`の拒否応答を検査する。`setboard`は`Error (command not legal now): setboard`、`usermove`は`Error (command not legal now): usermove <表記>`で拒否される。既存テストは`result`受信後の`usermove`と終局後の`go`しか検査していない。 | `crates/minase/src/protocol/cecp.rs:708,729-731`、`crates/minase/src/protocol/cecp.rs:740,780-784`、`crates/minase/src/protocol/cecp.rs:1966`、`crates/minase/src/protocol/cecp.rs:1951` | 層1 | B |
| PR-G44 | PR3 | CECPの未知の`option`名と、`=`を持たないボタン型`option`を、エラーや状態変更なしに無視することを検査する。対象は`RuleSet`と`EvalFile`以外の`option`である。 | `crates/minase/src/protocol/mod.rs:10-12`、`crates/minase/src/protocol/cecp.rs:789,799-815` | 層1 | B |
