# 詰み探索の候補と欠落（テストの棚卸し監査、2026年12月24日）

[テストの棚卸し監査（2026年12月24日）](../test-audit-2026-12-24.md)のうち、詰み探索の範囲について、候補ごとの処置と、テストがない振る舞いの一覧を収める。
監査はこの範囲を次の2つに分けて行った。
テスト数は、Rustではソース上の`#[test]`の数、Pythonでは`def test_`の数であり、「前」は基準コミット`b13bf8f5`、「後」は適用後の値である。

| 記号 | 範囲 | テスト数（前→後） |
|---|---|---:|
| MT1 | 詰み探索（search/mate/）のうち、verifierとdfpnを除く部分（全体のテスト、規則別のテスト、参照実装、再利用、下界表、置換表） | 165→161 |
| MT2 | 詰み探索（search/mate/）のうち、検証器verifierと探索核dfpn | 166→163 |

## 候補と処置

次の表は、両分析者が挙げた候補と、反証と裁定を経て実際に行った処置である。
「候補」の列のAとBは分析者Aと分析者Bを表し、番号は各分析者の報告の番号である。
両分析者が同じテストを挙げた候補は1行にまとめた。
分析者Bの報告が遅れて届いた範囲では処置を2回に分けて適用したため、同じテストが複数の行に現れることがある。
「分析者の区分」は報告の時点の区分であり、「処置」が最終の結果である。
処置の「適用」は候補の全体を適用したこと、「一部適用」はテストのコードだけで完結する部分を適用して残りを残件または見送りとしたこと、「見送り」は前提が成り立たないか両分析者の間で合意に至らなかったために適用しなかったこと、「残件」は本番コードまたは担当外のファイルの変更が要るために適用しなかったことを表す。
`SPEC_UNCLEAR`は、規範文書から期待値を確定できないので元のテストを残したことを表す。
「対象」の列のテスト名は、基準コミットでの名前か、適用後の名前である。
適用後の差分のレビューで行った修正は、この表には含めていない。

| 候補 | 分析者の区分 | 対象 | 処置 |
|---|---|---|---|
| A MT1-01／B MT1-03 | 補強または書き直し | `crates/minase/src/search/mate/tests.rs`の`ply_limit_is_checked_before_game_status`、`root_preconditions_are_checked_in_order_before_a_stopped_search`、`article_20_root_requires_one_or_two_defending_royals`ほか1件 | 適用 |
| B MT1-01 | 削除 | `crates/minase/src/search/mate/reuse.rs`の`budget_for_1024_mib_transposition_table_covers_1006632_records` | 適用 |
| A MT1-02／B MT1-02 | 補強または書き直し、統合 | `crates/minase/src/search/mate/tests.rs`の`one_mib_solver_respects_table_budget_shares_and_total`、`one_mib_solver_reuse_table_keeps_983_records_and_refuses_more`、`one_mib_solver_lower_bound_table_retains_two_faces_of_546_records` | 適用 |
| A MT1-03 | 補強または書き直し | `crates/minase/src/search/mate/lower_bound/tests.rs`の`registration_only_raises_the_guarantee_in_either_generation` | 適用 |
| A MT1-04 | 補強または書き直し | `crates/minase/src/search/mate/tt/tests.rs`の`a_bound_uses_empty_then_stale_then_first_work_slot` | 適用 |
| A MT1-05 | 補強または書き直し | `crates/minase/src/search/mate/reference.rs`の`articles_8_1_and_8_7_separate_attacks_on_two_royals_are_not_check` | 適用 |
| A MT1-06 | 補強または書き直し | `crates/minase/src/search/mate/reference.rs`の`line_remaining_plies_rejects_illegal_move`、`line_remaining_plies_rejects_nonchecking_mate`、`articles_8_1_and_21_3_line_remaining_plies_rejects_nonchecking_mate`ほか1件 | 適用 |
| A MT1-07 | 補強または書き直し | `crates/minase/src/search/mate/tests.rs`の`articles_21_and_32_internal_query_returns_only_the_existential_root_move`、`article_21_1_attacker_without_a_royal_mates_through_a_defender_reply` | 適用 |
| A MT1-08 | 補強または書き直し | `crates/minase/src/search/mate/tests.rs`の`article_31_shortest_discards_bounds_from_another_ruleset_but_any_does_not` | 適用 |
| A MT1-09 | 補強または書き直し | `crates/minase/src/search/mate/tests.rs`の`article_31_a_verified_bound_can_be_reused_when_restoring_another_prefix`、`article_31_a_verified_bound_can_be_reused_when_checking_an_alternative` | 適用 |
| B MT1-04 | 削除 | `crates/minase/src/search/mate/tests.rs`の`restore_cook_suffix_uses_the_line_recorded_from_its_first_defending_turn` | 適用 |
| B MT1-09 | 統合 | `crates/minase/src/search/mate/tests/rules.rs`の`article_8_1_and_21_3_reference_excludes_nonchecking_mate`、`article_8_1_and_21_3_solver_excludes_nonchecking_mate`、`article_8_1_and_21_3_excludes_nonchecking_mate` | 適用 |
| B MT1-05 | 削除 | `crates/minase/src/search/mate/tests.rs`の`article_31_r1_shortest_mate_can_be_found_despite_a_checking_detour` | 見送り |
| B MT1-06 | 削除 | `crates/minase/src/search/mate/tests/rules.rs`の`article_8_4_and_21_1_unanswered_check_is_captured_under_e1` | 見送り |
| A MT1-10 | 補強または書き直し | `crates/minase/src/search/mate/tests.rs`の`conclusion_poll_rejects_only_the_conclusion_it_stops` | 適用 |
| A MT1-11 | 補強または書き直し | `crates/minase/src/search/mate/tests.rs`の`cooks_unstarted_reports_the_stage_that_stopped_and_never_claims_an_unaccepted_mate` | 適用 |
| A MT1-12 | 補強または書き直し | `crates/minase/src/search/mate/tests/rules/core.rs`の`same_key_and_threshold_reentry_is_observed_across_searches` | 適用 |
| A MT1-13 | 補強または書き直し | `crates/minase/src/search/mate/tests/rules.rs`の`a_poll_stop_does_not_start_another_candidate_and_progress_uses_shared_visits`、`crates/minase/src/search/mate/tests/rules/core.rs`の`core_poll_observes_stop_and_the_solver_can_be_reused` | 適用 |
| A MT1-14 | 補強または書き直し | `crates/minase/src/search/mate/tests/rules/corpus.rs`の`recorded_endgame_conclusions_agree_with_the_reference_under_table_collisions` | 適用 |
| A MT1-15 | 補強または書き直し | `crates/minase/src/search/mate/tests.rs`の`article_22_main_line_avoids_the_first_proofs_detour` | 適用 |
| A MT1-16 | 補強または書き直し | `crates/minase/src/search/mate/packed/tests.rs`の`full_identity_distinguishes_board_and_state_without_relying_on_the_key`、`article_24_1_full_identity_distinguishes_board_and_state_without_relying_on_the_key`、`crates/minase/src/search/mate/reuse.rs`の`each_snapshot_component_can_independently_disqualify_a_key_match`、`article_24_1_each_snapshot_component_can_independently_disqualify_a_key_match`、`crates/minase/src/search/mate/reference.rs`の`ongoing_defender_without_legal_moves_vacuously_satisfies_positive_bound`、`article_23_1_ongoing_defender_without_legal_moves_vacuously_satisfies_positive_bound` | 適用 |
| A MT1-17 | 補強または書き直し | `crates/minase/src/search/mate/tests.rs`の`pre_stopped_search_keeps_zero_visits_and_measures_the_solve_interval`、`pre_stopped_search_keeps_zero_visits`、`solve_duration_includes_time_spent_accepting_a_conclusion` | 適用 |
| B MT1-07 | 補強または書き直し | `crates/minase/src/search/mate/tests/rules.rs`の`article_12_4_and_12_8_lion_can_check_and_capture_on_either_stage` | 適用 |
| B MT1-08 | 補強または書き直し | `crates/minase/src/search/mate/tests/rules.rs`の`articles_21_1_and_21_5_reference_accepts_captures_of_all_remaining_royals`、`articles_21_1_and_21_5_accepts_captures_of_all_remaining_royals`、`articles_8_1_and_8_7_reference_excludes_separate_attacks_on_two_royals`ほか1件 | 適用 |
| A MT2-01 | 補強または書き直し | `crates/minase/src/search/mate/verifier/tests.rs`の`article_31_r2_and_r3_replay_converging_proof_branches`、`article_31_fixed_history_allows_two_occurrences_but_not_three` | 適用 |
| A MT2-02 | 補強または書き直し | `crates/minase/src/search/mate/verifier/tests.rs`の`a_parent_that_passed_using_a_record_is_itself_reusable` | 適用 |
| A MT2-03 | 補強または書き直し | `crates/minase/src/search/mate/verifier/tests.rs`の`article_31_a_checking_prefix_keeps_an_internal_cycle_eligible` | 適用 |
| A MT2-04 | 補強または書き直し | `crates/minase/src/search/mate/verifier/tests.rs`の`article_31_a_repeat_at_the_cutoff_does_not_register_its_parent_or_cycle_start` | 適用 |
| A MT2-05 | 補強または書き直し | `crates/minase/src/search/mate/verifier/tests.rs`の`article_31_distinct_prefix_allows_closed_cycle_records_and_reuse`、`article_21_31_fourth_hypothetical_reply_excludes_the_prefix_from_reuse`、`article_31_r2_r3_and_prior_history_neither_close_nor_access_bounded_records` | 適用 |
| A MT2-06 | 補強または書き直し | `crates/minase/src/search/mate/verifier/tests.rs`の`article_31_attacking_frame_keeps_the_shallowest_return_independent_of_the_minimum_guarantee`、`article_31_every_check_used_to_pass_contributes_its_return_depth` | 適用 |
| A MT2-07 | 補強または書き直し | `crates/minase/src/search/mate/verifier/tests.rs`の`article_31_recording_a_disproof_path_does_not_reuse_a_bound` | 適用 |
| A MT2-08 | 補強または書き直し | `crates/minase/src/search/mate/verifier/tests.rs`の`bounded_verification_looks_up_each_child_with_its_remaining_plies`、`bounded_proof_uses_advised_checks_at_their_remaining_plies` | 適用 |
| A MT2-09 | 補強または書き直し | `crates/minase/src/search/mate/verifier/tests.rs`の`budget_exhaustion_keeps_the_key_of_the_deep_unverified_position` | 適用 |
| A MT2-10 | 補強または書き直し | `crates/minase/src/search/mate/verifier/tests.rs`の`research_tries_a_new_reply_after_a_known_reply_fails` | 適用 |
| A MT2-11 | 補強または書き直し | `crates/minase/src/search/mate/verifier/tests.rs`の`disproof_line_keeps_only_the_selected_root_check_among_replayed_siblings`、`disproof_line_uses_the_shallowest_proof_in_generation_order_only_above_two_plies` | 適用 |
| A MT2-12 | 補強または書き直し | `crates/minase/src/search/mate/dfpn/tests.rs`の`the_summed_child_threshold_subtracts_siblings_but_not_the_chosen_child`、`minimized_threshold_leaves_room_without_exceeding_the_parent_or_infinity` | 適用 |
| A MT2-13 | 補強または書き直し | `crates/minase/src/search/mate/dfpn/tests.rs`の`article_31_r1_r3_only_a_fixed_history_escape_is_shareable`、`article_31_only_r1_expands_attackers_path_returns_in_bounded_search` | 適用 |
| A MT2-14 | 補強または書き直し | `crates/minase/src/search/mate/dfpn/tests.rs`の`articles_8_and_21_capture_probe_matches_referee_replay_along_seeded_games` | 適用 |
| A MT2-15 | 補強または書き直し | `crates/minase/src/search/mate/dfpn/tests.rs`の`articles_8_7_and_20_2_bounded_search_recognizes_one_ply_dual_royal_mates`、`articles_8_7_and_20_2_unbounded_search_replays_replies_before_a_dual_capture` | 適用 |
| A MT2-16 | 補強または書き直し | `crates/minase/src/search/mate/dfpn/tests.rs`の`terminal_positions_record_the_number_of_moves_needed`、`articles_21_and_23_captures_and_no_move_positions_record_the_number_of_moves_needed` | 適用 |
| A MT2-17 | 補強または書き直し | `crates/minase/src/search/mate/dfpn/tests.rs`の`expanding_the_root_excludes_a_cached_proof_that_repeats_the_inherited_path` | 適用 |
| B MT2-01 | 補強または書き直し | `crates/minase/src/search/mate/dfpn/defense/tests.rs`の`articles_12_and_14_a_lion_cannot_take_separated_royals_or_a_protected_distant_checker`、`no_opposing_royal_skips_the_capture_probe_even_with_a_capture_available`、`no_opposing_royal_returns_all_legal_replies_even_with_a_capture_available` | 適用 |
| A MT2-12／B MT2-02 | 補強または書き直し | `crates/minase/src/search/mate/dfpn/tests.rs`の`minimized_threshold_leaves_room_without_exceeding_the_parent_or_infinity` | 適用 |
| B MT2-03 | 統合 | `crates/minase/src/search/mate/dfpn/tests.rs`の`articles_7_and_8_interposition_blocks_diagonal_checks_in_both_directions`、`articles_7_and_8_interposition_blocks_horizontal_checks`、`articles_7_and_8_ignoring_a_sliding_check_differs_from_blocking_or_moving_the_royal` | 適用 |
| B MT2-04 | 削除 | `crates/minase/src/search/mate/dfpn/tests.rs`の`article_14_a_distant_lion_cannot_remove_the_protected_checker` | 見送り |
| B MT2-05 | 削除 | `crates/minase/src/search/mate/dfpn/tests.rs`の`defender_frame_returns_the_non_capture_disproof_witness`、`solved_heights_use_the_shortest_witness_or_the_longest_required_child` | 適用 |
| B MT2-07 | 補強または書き直し | `crates/minase/src/search/mate/verifier/tests.rs`の`an_unasserted_terminal_rejection_does_not_outrank_a_known_approximation`、`article_31_a_known_repetition_loss_outranks_unasserted_cutoff_rejections` | 適用 |
| A MT2-01／B MT2-08・MT2-09 | 補強または書き直し | `crates/minase/src/search/mate/verifier/tests.rs`の`article_31_r2_and_r3_replay_converging_proof_branches`、`article_31_fixed_history_allows_two_occurrences_but_not_three` | 適用済み |
| B MT2-10 | 統合 | `crates/minase/src/search/mate/verifier/tests.rs`の`one_ply_mate_without_capture_is_recorded`、`articles_8_and_21_equal_height_escape_outranks_immediate_capture`、`articles_8_21_and_22_upper_bound_prefers_the_first_escape_over_capture` | 一部適用 |
| B MT2-11 | 削除 | `crates/minase/src/search/mate/verifier/tests.rs`の`article_31_r1_reused_attacking_children_distinguish_mate_from_capture`、`article_31_r1_two_reused_escapes_outrank_a_replayed_capture` | 一部適用 |
| B MT2-13 | 統合 | `crates/minase/src/search/mate/verifier/tests.rs`の`bounded_disproof_reuses_a_bound_only_if_it_covers_the_remaining_plies`、`bounded_lower_bound_must_cover_the_requested_child_horizon` | 適用 |
| B MT2-14 | 削除 | `crates/minase/src/search/mate/verifier/tests.rs`の`article_31_a_return_above_the_frame_is_not_a_disproof_from_another_path` | 見送り |

## テストがない振る舞い

次の表は、規範文書に定めがあるのに、対応するテストが見つからなかった振る舞いである。
両分析者がソースコードと規範文書を静的に突き合わせて挙げたものであり、今回の作業ではテストを追加していない。
同じ範囲で両分析者が同じ振る舞いを挙げた項目は1行にまとめ、指摘者を「A、B」とした。
「根拠の場所」の行番号は基準コミット`b13bf8f5`のものである。
「置く層」は、[minaseのテストの手引き](../../guides/testing-minase-rules.md)の「検証の層」の番号であり、分析者が示した場合だけ記した。

| 番号 | 範囲 | テストがない振る舞い | 根拠の場所 | 置く層 | 指摘者 |
| --- | --- | --- | --- | --- | --- |
| MT-G01 | MT1 | 停止済みや予算0の条件を含む入力検査の全順序（手数超過、終局、受け方王駒枚数、攻め方合法手なしの順）である。終局と王駒枚数不正が重なる入力、王駒枚数不正と合法手なしが重なる入力、`GameOver`と`InvalidDefenderRoyals`の順序、`stop == true`での検査によって優先順位を確かめる。 | `crates/minase/src/search/mate/mod.rs:757-760`、`crates/minase/src/search/mate/mod.rs:766-770` | 層1 | A、B |
| MT-G02 | MT1 | 上界手順と未復元の余詰手順の全攻め手が王手限定であることを確かめる。`crates/minase/src/search/mate/tests.rs:1181-1198`の上界再生は合法性と勝者の確認のみで、途中の攻め手が候補手であることを確認しておらず、`assert_oracle_cook`も未復元の接尾辞について同じ確認が必要である。 | `crates/minase/src/search/mate/mod.rs:3-7`、`docs/plans/archived/mate-search-shortest-and-cooks.md:666` | 層1 | A |
| MT-G03 | MT1 | 記録表と上界手順が異なる有効な攻め手を持つときの優先順位である。復元の段で同じ局面に異なる有効な手を用意し、記録表、上界手順、再照会の順に優先されることを確かめる。 | `docs/adr/archive/restore-principal-mate-lines-from-recorded-defending-replies-and-attacking-moves-of-the-latest-proof-verification.md:29-31` | 層1 | A |
| MT-G04 | MT1 | 復元時にR2、R3で攻め手記録を使わないことである。同ADRは記録表の使用をR1に限っているため、R2、R3で同じ盤面の識別用記録が残っている場合にそれを使わず拒否することを直接確かめる。 | `docs/adr/archive/restore-principal-mate-lines-from-recorded-defending-replies-and-attacking-moves-of-the-latest-proof-verification.md`、`crates/minase/src/search/mate/tests.rs:887` | 層1 | A |
| MT-G05 | MT1 | 余詰なしの結論を受理する直前の停止である。停止なら`None`を確定せず、直前までの本手順を保持することを確認する。 | `crates/minase/src/search/mate/mod.rs:747-751,1383-1391`、`docs/plans/archived/mate-search-shortest-and-cooks.md:674`、`crates/minase/src/search/mate/tests.rs:2381` | 層1 | A |
| MT-G06 | MT1 | 余詰の上界が一度短縮された後の停止である。最初の余詰を受理した直後から完全復元が終わるまでの間で停止し、最後に受理した短い上界とその手順を保持することを確認する。 | `crates/minase/src/search/mate/mod.rs:1395-1455`、`docs/plans/archived/mate-search-shortest-and-cooks.md:459,674` | 層1 | A |
| MT-G07 | MT1 | 不明と判定された異なる理由が複数の余詰候補に現れる場合の優先順位である。矛盾、近似、根拠なしを区別し、候補の順序を入れ替えても最も優先される理由が失われないことを余詰判定の段で検査する。 | `crates/minase/src/search/mate/mod.rs:1325-1336,1383-1391`、`crates/minase/src/search/mate/verifier.rs:240-249` | 層1 | A |
| MT-G08 | MT1 | 小容量の置換表で、組番号に入らないビット14から21だけが異なるキーを区別することである。実際の`Table::store`と`lookup`が折り畳んだタグを使うことを小容量表で確かめる。 | `docs/adr/archive/keep-mate-upper-and-lower-bounds-in-one-solved-slot-per-position-and-work-estimates-by-remaining-plies-in-a-four-way-16-byte-table.md:41-46`、`crates/minase/src/search/mate/tt/tests.rs:314` | 層1 | A |
| MT-G09 | MT1 | 下界表の両面が同じキーで異なる局面を持つ場合の更新と世代交代である。古い面の記録の更新だけでは新しい面の容量を消費せず、次の新規登録で古い面だけが消えることを確認する。 | `docs/adr/archive/close-back-edges-in-r1-root-only-disproof-verification-and-reuse-verified-lower-bounds-in-bounded-verification.md:80-82` | 層1 | A |
| MT-G10 | MT1 | 進捗通知が段階通知と周期通知の両方を含む場合の扱いである。周期通知の`stage() == None`と結論受理の`Some(...)`が同じ共有訪問数を使い、片方が他方を消さないことを、訪問数を境界直前に置いた`Work`で確かめる。 | `crates/minase/src/search/mate/mod.rs:747-752` | 層1 | A |
| MT-G11 | MT1 | `R1`で解いた後に同じ`MateSolver`を`R2`または`R3`で再利用した際、本手順と余詰の復元で`ReuseTable`の旧記録が誤って使われるのを防ぐことである。`R2`、`R3`の検証は`ReuseTable`を消去せず、`RepetitionRule::R1`に限定するガードによって旧記録を読まない契約を、手順が異なる2つの規則の間で検査する。 | `crates/minase/src/search/mate/verifier.rs:1224-1229`、`crates/minase/src/search/mate/mod.rs:1107`、`docs/adr/archive/restore-principal-mate-lines-from-recorded-defending-replies-and-attacking-moves-of-the-latest-proof-verification.md`、`crates/minase/src/search/mate/mod.rs:651` | 層1 | B |
| MT-G12 | MT1 | 3手以上の最短手数を確定する際と、余詰の短縮や復元を行う際における、結論受理前の`on_poll`停止時の契約である。上限つき不詰の検証を通過した直後に`MateStage::Shortest`の受理前で停止したときの挙動と、`complete_cook`内で上界短縮・最短確定・手順復元の各完了直後に停止したときの保持状態を検査する。 | `crates/minase/src/search/mate/mod.rs:754-757`、`crates/minase/src/search/mate/mod.rs:1058`、`crates/minase/src/search/mate/mod.rs:1417-1448`、`docs/guides/usi-extensions.md` | 層1 | B |
| MT-G13 | MT1 | `MateStats::core_duration`の計測と複数工程にわたる累積である。再探索を除く探索核の所要時間を記録すると定めているが、時刻を手動で進められる時計を用いて非ゼロの`core_duration`を検証するテストがなく、常に0を返しても全テストが通る。 | `crates/minase/src/search/mate/mod.rs:574-589`、`crates/minase/src/search/mate/mod.rs:828`、`crates/minase/src/search/mate/mod.rs:1525`、`docs/guides/usi-extensions.md`、`crates/minase/src/search/mate/tests.rs` | 層1 | B |
| MT-G14 | MT1 | 記録表と下界表の索引が`u32`の上限を超過したときに`MateSolverError::SizeOverflow`を返すことである。`u32::try_from`の分岐を実メモリ確保なしで検査する。 | `crates/minase/src/search/mate/mod.rs:687`、`crates/minase/src/search/mate/reuse.rs:86`、`crates/minase/src/search/mate/lower_bound.rs:122-123` | 層1 | B |
| MT-G15 | MT2 | 複数候補の一括照会で、応手ごとに捕獲の根拠を正しく使い分けることである。王手放置、合駒、逆捕獲、王駒移動を1回の照会に混在させ、各高さと照会後の元局面を確認する。 | `crates/minase/src/search/mate/dfpn/tests.rs:734-756`、`docs/adr/reuse-the-royal-capture-witness-in-the-mate-core-and-in-verifier-advice-undo-moves-and-keep-reuse-records-uncompressed.md:25-35` | 層1 | A |
| MT-G16 | MT2 | 王手放置の照会省略が、不詰を期待する受け方の節点に限定されることである。同じ応手と表を用い、証明を期待する照会では確定値を取得する対照ケースを置いて、`Advice`の実装を直接検証する。 | `crates/minase/src/search/mate/dfpn.rs:831-855`、`docs/adr/reuse-the-royal-capture-witness-in-the-mate-core-and-in-verifier-advice-undo-moves-and-keep-reuse-records-uncompressed.md` | 層1 | A |
| MT-G17 | MT2 | 上限つき不詰で、応手列を記録する枝だけが下界表の再利用対象から外れることである。同じ検証中の別枝では下界を再利用できることと対比するため、異なる2枝の記録と再利用数を確認する。 | `crates/minase/src/search/mate/verifier/tests.rs:4371`、`docs/adr/archive/close-back-edges-in-distinct-history-r1-bounded-disproof-verification-and-share-verified-lower-bounds-across-shortest-restoration-and-cook-stages.md:28-33` | 層1 | A |
| MT-G18 | MT2 | 上限つきの探索核で、経路にも同じキーがある場合は固定履歴の再現が優先されることである。実際の`Research`による履歴分割と、探索後に得られる根拠の記録および表への保存を合わせて検査する（MT2-13で補う）。 | `docs/plans/archived/mate-search-shortest-and-cooks.md:270-273` | 層1 | A |
| MT-G19 | MT2 | 上限つき不詰の集計で複数の戻り先の最小値を独立に伝播することである（MT2-06で補う）。 | `docs/adr/archive/close-back-edges-in-r1-root-only-disproof-verification-and-reuse-verified-lower-bounds-in-bounded-verification.md:47-57` | 層1 | A |
| MT-G20 | MT2 | 検証中の探索キーに成り権の保留を含めることである。保留だけが異なる失敗局面を用い、失敗キーが区別されることを検証器で確かめる（MT2-09と合わせて補える）。 | `crates/minase/src/search/mate/mod.rs:635-638` | 層1 | A |
| MT-G21 | MT2 | 一括照会中に停止・予算切れとなった場合、未処理候補を確定済みにしないことである。候補照会の途中で`stop`が立ったとき、残りの置換表照会を省いて直ちに`Verification::Incomplete`（`MateReason::Stopped`）へ移行することを、複数候補を使った境界検査で確かめる。 | `crates/minase/src/search/mate/dfpn.rs:836-855`、`crates/minase/src/search/mate/verifier.rs:150-166`、`crates/minase/src/search/mate/mod.rs:742-753`、`crates/minase/src/search/mate/dfpn.rs:839`、`crates/minase/src/search/mate/verifier.rs:158`、`crates/minase/src/search/mate/mod.rs:733-736` | 層1 | A、B |
| MT-G22 | MT2 | 上界手順の末尾補完と再生検算（`UpperBound::checked_line`）が失敗したとき、`verify`が矛盾として棄却することである。`None`を受けて`contradictions`を1増やし`Verification::Rejected`に変換する経路を検査し、偽の詰み手順を返さないことを確かめる。 | `docs/adr/archive/verify-mate-trees-in-height-order-and-collect-escaping-preferred-upper-bound-lines-with-r1-subtree-reuse.md:38`、`docs/adr/archive/verify-mate-trees-in-height-order-with-one-move-immediate-capture-frames-and-three-sixteenths-r1-subtree-reuse-that-skips-immediate-captures.md:21`、`crates/minase/src/search/mate/verifier.rs:1534-1540` | 層1 | B |
| MT-G23 | MT2 | `E1`なしの`WinReason::Mate`に対する`Tree::inspect_mate_replies`の反復近似の分類である。(a) `R2`または`R3`の4回目禁止で唯一の回避応手が封じられた場合と、(b) `R1`または`R3`で王手を放置しつつ既出局面へ戻る応手を探索核が反復による逃れと近似した場合について、`ApproxRepetition`に分類して`contradictions`に加えないことを確かめる。 | `crates/minase/src/search/mate/verifier.rs:1123-1139`、`docs/guides/usi-extensions.md:346,366`、`docs/adr/archive/solve-check-only-mates-up-to-two-defending-royals-by-df-pn-with-threshold-margins.md:23` | 層1 | B |
| MT-G24 | MT2 | 規則コード`E3`（Lishogi式裸玉即時裁定）の下で、受け方の応手が`DrawReason::BareKing`（詰み主張を`ApproxImmediateDraw`で棄却）または受け方の`WinReason::BareKing`になる局面の検査である。 | `docs/rules/chu-shogi.md`、`crates/minase/src/search/mate/tests/rules.rs:288` | 層1 | B |
| MT-G25 | MT2 | `Dfpn::enter_bounded_with_verified`の種まきにおける`store_failures`計上である。第1工程から第2工程へ移る際に同一組へ5件以上の検証済み上界が衝突したときの計上と先着保護を確かめる。 | `crates/minase/src/search/mate/dfpn.rs:647-661`、`crates/minase/src/search/mate/mod.rs:344-346`、`docs/guides/usi-extensions.md:364` | 層1 | B |
| MT-G26 | MT2 | `RoyalThreat::new`の負方向の射線および桂馬跳び位置の単体テストである。`royal.file() < capturer.file()`の射線と、`file != 0 && rank != 0 && file.abs() != rank.abs()`（獅子の桂馬跳び位置からの王手で中間の升を`blocking_or_capture`に入れない分岐）を検査する。 | `crates/minase/src/search/mate/dfpn.rs:359-368` | 層1 | B |
