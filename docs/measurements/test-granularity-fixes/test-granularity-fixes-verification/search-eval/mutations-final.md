# 探索、評価、局面の演算の変異の検証

対象のコミットは `6fc87956` である。
組Aは基点のテストが検出した変異、組Bは対象の判断や段の接続を検査するために定めた変異である。
組Bのうち、根の準備の外側で履歴を消す誤りと、表の末尾だけを初期化または消去し損ねる誤りを「追加の組B」として分ける。
先に無変異で指定のテストを実行し、変異を1件ずつ適用して同じテストを名指しした。
指定のテスト名が `FAILED` になった場合を検出とし、コンパイルの失敗と名前の不一致は検出に含めない。
同じ変異を2件のテストで検査する場合は、両方の失敗を条件とする。
各ケースの後はパッチを逆適用し、`git status --short` が空であることを確かめた。

## 実行のコマンド

作業ツリーの根で、無変異と変異の適用時に次のコマンドを使う。
`tests` は表の完全名の配列、`patch` は変異に対応するパッチである。

```bash
unset XDG_CACHE_HOME RUSTUP_TOOLCHAIN MINASE_TUNING_TEST_CHILD
export CARGO_BUILD_JOBS=3 RUST_TEST_THREADS=3
export CARGO_PROFILE_TEST_OPT_LEVEL=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_TEST_INCREMENTAL=true
export CARGO_ENCODED_RUSTFLAGS=$'-C\x1ftarget-cpu=native'

git apply --check "$patch"
git apply "$patch"
# 表のテストが属するパッケージだけを選ぶ。
nice -n 10 cargo test --locked -p minase --lib --features search-stats,tuning \
  -- --exact --test-threads=3 "${tests[@]}"
nice -n 10 cargo test --locked -p minase-core --lib \
  -- --exact --test-threads=3 "${tests[@]}"
git apply -R "$patch"
git status --short
```

無変異の確認では、パッケージごとに担当テストの完全名をまとめて指定し、パッチの適用と逆適用は行わない。
適用時は、テストの終了コードにかかわらずパッチを戻す。

## 組ごとの結果

| 組 | 検出 | 生存 | 差分のレビューで判定 | 適用不可 |
|---|---:|---:|---:|---:|
| A | 65 | 1 | 0 | 0 |
| B | 61 | 0 | 0 | 0 |
| 追加の組B | 9 | 0 | 0 | 0 |

掲載した136件のパッチはそのまま適用でき、作り直しは0件だった。

| 変異 | 組 | 置き換え | 担当テストの完全名 | 結果 |
|---|---|---|---|---|
| [`GC10-A1`](patches/GC10-A1.patch) | A | 角鷹と飛鷲のどちらでも空升の記録を認める代わりに、角鷹がある場合しか認めない。 | `predecessor::tests::input::lion_record_membership_checks_occupancy_and_lion_stock` | 検出 |
| [`GC10-A2`](patches/GC10-A2.patch) | A | 麒麟由来の成獅子の記録升を認める代わりに、獅子は成否を問わず除外する。 | `predecessor::tests::input::lion_record_membership_checks_occupancy_and_lion_stock` | 検出 |
| [`GC10-A3`](patches/GC10-A3.patch) | A | 手番側に獅子由来か麒麟由来の駒の欠損を要求する代わりに、在庫が完全でも記録を認める。 | `predecessor::tests::input::lion_record_membership_checks_occupancy_and_lion_stock` | 検出 |
| [`GC10-B1`](patches/GC10-B1.patch) | B | 入力領域の違反をその型で返す代わりに、不正な先獅子の記録を「候補なしの正常入力」として返す。 | `predecessor::tests::input::generator_rejects_invalid_lion_membership_before_enumeration` | 検出 |
| [`GC10-B2`](patches/GC10-B2.patch) | B | 合法な前局面がなければ空集合を返す代わりに、入力自身を手なしの前局面として返す。 | `predecessor::tests::input::admissible_position_without_a_last_mover_has_no_predecessors` | 検出 |
| [`GC14-A1`](patches/GC14-A1.patch) | A | 麒麟の成り先を獅子とする代わりに、奔王とする。 | `piece::tests::promotion_pairs_match_article_9_table_and_demotion_is_inverse` | 検出 |
| [`GC14-A2`](patches/GC14-A2.patch) | A | 敵陣を出る捕獲に成りを認める代わりに、移動先が敵陣の捕獲だけに認める。 | `movegen::tests::promotion::article_18_capture_promotion_depends_on_both_endpoints` | 検出 |
| [`GC14-A3`](patches/GC14-A3.patch) | A | P3が有効な場合だけ最奥段で香車の救済を認める代わりに、P3がない場合に認める。 | `movegen::tests::promotion::article_19_and_30_p3_lance_last_rank_promotion_depends_on_p3` | 検出 |
| [`GC14-A4`](patches/GC14-A4.patch) | A | P4で仲人を救済する代わりに、香車のP3を参照して仲人を救済する。 | `movegen::tests::promotion::article_30_p4_go_between_last_rank_promotion_depends_on_p4` | 検出 |
| [`GC14-A5`](patches/GC14-A5.patch) | A | P5では通常の最奥段救済を抑える代わりに、保留印がない歩兵にも救済を認める。 | `movegen::tests::promotion::article_30_p5_unmarked_pawn_has_no_quiet_last_rank_relief` | 検出 |
| [`GC14-A6`](patches/GC14-A6.patch) | A | P6で前進専用駒の最奥段成りを強制する代わりに、成りを選択にする。 | `movegen::tests::promotion::article_30_p6_forces_promotion_only_for_forward_only_pieces_on_the_last_rank` | 検出 |
| [`GC14-B1`](patches/GC14-B1.patch) | B | 任意の成りで成と不成を1つずつ生成する代わりに、成の手を二重に生成する。 | `movegen::tests::promotion::article_19_18_overlapping_promotion_chances_yield_two_moves` | 検出 |
| [`GC14-B2`](patches/GC14-B2.patch) | B | 候補手の実際の捕獲を成り判定へ渡す代わりに、すべて非捕獲として渡す。 | `movegen::tests::promotion::article_18_2a_generation_offers_promotion_for_a_capture_inside_the_zone` | 検出 |
| [`GC14-B3`](patches/GC14-B3.patch) | B | 移動元に付いた保留印を成り判定へ渡す代わりに、移動先の印を渡す。 | `movegen::tests::promotion::article_30_p1_promotion_right_recovers_after_one_wait_and_toggles` | 検出 |
| [`GC14-B4`](patches/GC14-B4.patch) | B | P2の入陣不成に保留印を付ける代わりに、P2では適用時に印を記録しない。 | `movegen::tests::promotion::article_30_p2_entry_defers_quiet_promotion_until_the_following_own_turn` | 検出 |
| [`GC14-B5`](patches/GC14-B5.patch) | B | 強制成りなら成る手だけ生成する代わりに、不成の手だけ生成する。 | `movegen::tests::promotion::article_30_p6_generation_and_application_require_promotion` | 検出 |
| [`GC15-A1`](patches/GC15-A1.patch) | A | 獅子を取った段階直後の盤で足を調べる代わりに、第2段階の移動後の盤を使う。 | `movegen::tests::lion_capture::article_13_4_the_capturers_second_stage_move_does_not_block_a_sliding_foot` | 検出 |
| [`GC15-A2`](patches/GC15-A2.patch) | A | L3がない時は取られた唯一の歩兵や仲人の利きも足とする代わりに、その利きをL3の有効時にだけ考慮する。 | `movegen::tests::lion_capture::articles_16_8_to_16_10_a_pawn_as_the_only_foot_does_not_vanish_mid_move` | 検出 |
| [`GC15-A3`](patches/GC15-A3.patch) | A | 隣接した獅子の捕獲を足の有無に関係なく認める代わりに、足がない場合だけ認める。 | `movegen::tests::lion_capture::article_14_1_an_adjacent_lion_can_be_captured_unconditionally` | 検出 |
| [`GC15-B1`](patches/GC15-B1.patch) | B | 通常の駒の直接判定でも先獅子の制限を検査する代わりに、その検査を全生成にだけ残す。 | `movegen::tests::legality::article_15_direct_legality_rejects_protected_sente_lion` | 検出 |
| [`GC15-B2`](patches/GC15-B2.patch) | B | 全生成で通常の駒にも獅子捕獲の制限を適用する代わりに、獅子力を持つ駒だけを検査する。 | `movegen::tests::lion_capture::article_15_full_generation_and_direct_legality_agree_on_non_lion_recapture` | 検出 |
| [`GP07-A1`](patches/GP07-A1.patch) | A | 締切ちょうどでは次の反復を始めない判定を、等号でも開始する判定にする。 | `search::alphabeta::tests::time::deadline_gate_is_strict_regardless_of_ponder_hit_or_stability` | 検出 |
| [`GP07-A2`](patches/GP07-A2.patch) | A | 先読み後のsoftへの25%加算を20%に下げる。 | `search::alphabeta::tests::time::ponder_bonus_adds_one_quarter_with_floor_and_hard_cap` | 検出 |
| [`GP07-B1`](patches/GP07-B1.patch) | B | 適格な探索の時間予算を補正する代わりに、補正前のsoftを実ワーカーへ渡す。 | `search::alphabeta::tests::time::ponder_then_normal_search_uses_the_carried_bonus` | 検出 |
| [`GP07-B2`](patches/GP07-B2.patch) | B | 前回の印がある時計だけに加算する代わりに、印がない時計にも加算する。 | `search::alphabeta::tests::time::effective_time_budget_checks_ponder_bonus_eligibility` | 検出 |
| [`GP07-B3`](patches/GP07-B3.patch) | B | 固定時間が付いた時計を先読み加算と伸縮の対象外にする代わりに、固定時間が付いていても対象にする。 | `search::alphabeta::tests::time::effective_time_budget_checks_ponder_bonus_eligibility` | 検出 |
| [`GS01-A1`](patches/GS01-A1.patch) | A | 人数が変わるたび履歴を作り直す代わりに、増員時だけ作り直す。 | `search::alphabeta::tests::history::prepare_root_rebuilds_history_when_worker_count_changes` | 検出 |
| [`GS01-B1`](patches/GS01-B1.patch) | B | 再構築を終えてから先読み印を立てる代わりに、古い表に先に印を立て、人数が変わると印を捨てる。 | `search::alphabeta::tests::history::prepare_root_marks_ponder_after_rebuilding_history` | 検出 |
| [`GS01-B2`](patches/GS01-B2.patch) | B | 通常探索か先読みかを見て印を立てる代わりに、通常探索にも先読み印を立てる。 | `search::alphabeta::tests::history::prepare_root_marks_only_ponder_searches` | 検出 |
| [`GS01-B3`](patches/GS01-B3.patch) | B | 人数を変えた時だけ表を再構築する代わりに、同じ人数の探索でも旧表を捨てる。 | `search::alphabeta::tests::history::prepare_root_reuses_history_when_worker_count_is_unchanged` | 検出 |
| [`GS02-A1`](patches/GS02-A1.patch) | A | 全ワーカーの捕獲履歴を消す代わりに先頭ワーカーだけを消す。 | `search::alphabeta::tests::capture_history::history_tables_reset_both_workers_and_shared_tables` | 検出 |
| [`GS02-A2`](patches/GS02-A2.patch) | A | 継続補正の表を人数分作る代わりに、1人分しか作らない。 | `search::alphabeta::tests::capture_history::history_tables_reset_both_workers_and_shared_tables` | 検出 |
| [`GS02-A3`](patches/GS02-A3.patch) | A | 共有のpawn履歴も消す代わりに、その共有表の旧値を残す。 | `search::alphabeta::tests::capture_history::history_tables_reset_both_workers_and_shared_tables` | 検出 |
| [`GS02-A4`](patches/GS02-A4.patch) | A | pawn履歴の基準のエントリ数を1024とする代わりに、512とする。 | `search::alphabeta::history::tests::history_entry_count_rounds_up_to_the_next_power_of_two` | 検出 |
| [`GS02-B1`](patches/GS02-B1.patch) | B | いずれの共有表も人数を切り上げた2のべきで容量を変える代わりに、どの人数でも1倍の容量を返す。 | `search::alphabeta::history::tests::history_entry_count_rounds_up_to_the_next_power_of_two` | 検出 |
| [`GS02-B2`](patches/GS02-B2.patch) | B | 補正履歴の容量だけ、上の2のべきまで切り上げる代わりにワーカー数をそのまま掛ける。 | `search::alphabeta::history::tests::position_correction_constructor_uses_rounded_entry_count` | 検出 |
| [`GS02-B3`](patches/GS02-B3.patch) | B | pawn履歴だけ上の2のべきまで切り上げる代わりに、ワーカー数をそのまま掛ける。 | `search::alphabeta::history::tests::pawn_history_constructor_uses_rounded_entry_count` | 検出 |
| [`GS02-B4`](patches/GS02-B4.patch) | 追加の組B | `PawnHistory::new` が末尾の値だけを既定値より1大きくする。 | `search::alphabeta::history::tests::pawn_history_initializes_and_clears_every_entry` | 検出 |
| [`GS02-B5`](patches/GS02-B5.patch) | 追加の組B | `PawnHistory::clear` が末尾の値を消去しない。 | `search::alphabeta::history::tests::pawn_history_initializes_and_clears_every_entry` | 検出 |
| [`GS02-B6`](patches/GS02-B6.patch) | 追加の組B | `ContinuationHistory::new` が末尾の値だけを既定値より1大きくする。 | `search::alphabeta::history::tests::continuation_history_initializes_and_clears_every_entry` | 検出 |
| [`GS02-B7`](patches/GS02-B7.patch) | 追加の組B | `ContinuationHistory::clear` が末尾の値を消去しない。 | `search::alphabeta::history::tests::continuation_history_initializes_and_clears_every_entry` | 検出 |
| [`GS02-B8`](patches/GS02-B8.patch) | 追加の組B | `CorrectionValues::new` が末尾の値だけを既定値より1大きくする。 | `search::alphabeta::history::tests::position_correction_history_initializes_and_clears_every_entry` | 検出 |
| [`GS02-B9`](patches/GS02-B9.patch) | 追加の組B | `CorrectionValues::clear` が末尾の値を消去しない。 | `search::alphabeta::history::tests::position_correction_history_initializes_and_clears_every_entry` | 検出 |
| [`GS02-B10`](patches/GS02-B10.patch) | 追加の組B | `CaptureHistory::new` が末尾の値だけを既定値より1大きくする。 | `search::alphabeta::history::tests::capture_history_initializes_and_clears_every_entry` | 検出 |
| [`GS02-B11`](patches/GS02-B11.patch) | 追加の組B | `CaptureHistory::clear` が末尾の値を消去しない。 | `search::alphabeta::history::tests::capture_history_initializes_and_clears_every_entry` | 検出 |
| [`GS03-A1`](patches/GS03-A1.patch) | A | hard中断になった時だけ途中結果を選ぶ代わりに、外部停止でも選ぶ。 | `search::alphabeta::tests::partial::partial_requires_previous_best_and_non_upper_maximum_in_the_current_window` | 検出 |
| [`GS03-A2`](patches/GS03-A2.patch) | A | 前回の最善手を既存の先頭手より優先する代わりに、直前の最善手を末尾へ移す。 | `search::alphabeta::tests::partial::partial_root_order_moves_only_previous_best_ahead_of_existing_order` | 検出 |
| [`GS03-A3`](patches/GS03-A3.patch) | A | 前回最善手の探索完了を採用条件とする代わりに、その手が未完了でも他の手の値を採る。 | `search::alphabeta::tests::partial::partial_requires_previous_best_and_non_upper_maximum_in_the_current_window` | 検出 |
| [`GS03-A4`](patches/GS03-A4.patch) | A | 同点の途中候補なら先に読み終えた手を保つ代わりに、後から読み終えた手で置き換える。 | `search::alphabeta::tests::partial::partial_requires_previous_best_and_non_upper_maximum_in_the_current_window` | 検出 |
| [`GS03-A5`](patches/GS03-A5.patch) | A | 読んだ窓のαと同じ値を上界として除く代わりに、途中結果の候補へ加える。 | `search::alphabeta::tests::partial::partial_requires_previous_best_and_non_upper_maximum_in_the_current_window` | 検出 |
| [`GS03-B1`](patches/GS03-B1.patch) | B | 採用可能な制限を主ワーカーへ伝える代わりに、全ての制限で途中結果を無効にする。 | `search::alphabeta::tests::partial::eligible_hard_interruption_preserves_public_pv_and_root_tt` | 検出 |
| [`GS03-B2`](patches/GS03-B2.patch) | B | 秒読みと固定時間の双方を採用可能とする代わりに、固定時間だけを採用可能とする。 | `search::alphabeta::tests::partial::partial_result_eligibility_matches_limit_matrix` | 検出 |
| [`GS03-B3`](patches/GS03-B3.patch) | B | 前回最善手を先頭へ安定移動する代わりに、先頭と単純に交換して他の手の順序を崩す。 | `search::alphabeta::tests::partial::partial_root_order_moves_only_previous_best_ahead_of_existing_order` | 検出 |
| [`GS04-A1`](patches/GS04-A1.patch) | A | 保留手を確定済みにする代わりに、再読時も差分更新を実行する。 | `search::alphabeta::tests::lazy_accumulators::pending_move_updates_accumulator_only_once` | 検出 |
| [`GS04-A2`](patches/GS04-A2.patch) | A | ヌルムーブで失効した先獅子の特徴を差分へ渡す代わりに、先獅子がなかったものとして更新する。 | `search::alphabeta::tests::lazy_accumulators::lazy_accumulator_skips_null_tt_cutoff_and_applies_lion_expiry_on_read` | 検出 |
| [`GS04-A3`](patches/GS04-A3.patch) | A | 追加と除去に従ってPSQTを加減する代わりに、着手の差分の符号を逆にする。 | `eval::search::tests::move_shape_accumulator_updates_match_full_evaluation_across_rules` | 検出 |
| [`GS04-B1`](patches/GS04-B1.patch) | B | 親の累算値を着手適用前に確定する代わりに、親を保留のまま子を探索する。 | `search::alphabeta::tests::lazy_accumulators::lazy_accumulator_computes_tt_static_eval_parent_before_descending` | 検出 |
| [`GS04-B2`](patches/GS04-B2.patch) | B | 未評価の子を未計算のまま戻す代わりに、戻す直前に必ず評価の累算値を確定する。 | `search::alphabeta::tests::lazy_accumulators::lazy_accumulator_skips_normal_and_qsearch_tt_cutoffs` | 検出 |
| [`GS06-A1`](patches/GS06-A1.patch) | A | 補助ワーカーのパニックを全員の回収後に伝播する代わりに、正常な主ワーカーの結果を返す。 | `search::alphabeta::tests::team::panicking_worker_stops_and_joins_the_remaining_team_before_propagation` | 検出 |
| [`GS06-A2`](patches/GS06-A2.patch) | A | 補助ワーカーへ対応する番号を渡す代わりに、補助の並びの逆順の番号を渡す。 | `search::alphabeta::tests::history::worker_team_updates_each_workers_own_value_pair` | 検出 |
| [`GS06-B1`](patches/GS06-B1.patch) | B | 同じ番号の捕獲履歴を各ワーカーに束ねる代わりに、捕獲履歴だけ逆順のワーカーから渡す。 | `search::alphabeta::tests::team::threaded_search_routes_each_history_to_its_worker` | 検出 |
| [`GS06-B2`](patches/GS06-B2.patch) | B | 同じ番号の継続補正を各ワーカーに渡す代わりに、継続補正だけ逆順のワーカーから渡す。 | `search::alphabeta::tests::team::threaded_search_routes_each_history_to_its_worker` | 検出 |
| [`GS06-B3`](patches/GS06-B3.patch) | B | 同じ番号の通常履歴を各ワーカーに渡す代わりに、通常履歴だけ逆順のワーカーから渡す。 | `search::alphabeta::tests::team::threaded_search_routes_each_history_to_its_worker` | 検出 |
| [`GS07-A1`](patches/GS07-A1.patch) | A | 負の積を0へ丸める代わりに、負の無限大へ丸める。 | `search::alphabeta::tests::capture_history::capture_history_decay_preserves_large_values_and_truncates_toward_zero` | 検出 |
| [`GS07-A2`](patches/GS07-A2.patch) | A | 通常履歴を設定した割合で減衰する代わりに、設定値0だけを100%へ置き換えて履歴を保持する。 | `search::alphabeta::history::tests::quiet_history_decay_clears_at_zero` | 検出 |
| [`GS07-A3`](patches/GS07-A3.patch) | A | 通常履歴の負の減衰値を0方向に丸める代わりに、負の無限大へ丸める。 | `search::alphabeta::history::tests::quiet_history_decay_truncates_negative_values_toward_zero` | 検出 |
| [`GS07-B1`](patches/GS07-B1.patch) | B | 全ワーカーの捕獲履歴を根の開始時に1回処理する代わりに、主ワーカーだけを処理する。 | `search::alphabeta::tests::history::prepare_root_decays_every_worker_once` | 検出 |
| [`GS07-B2`](patches/GS07-B2.patch) | B | 共有のpawn履歴を持ち越す代わりに、根の開始時にその表を初期化する。 | `search::alphabeta::tests::history::prepare_root_preserves_shared_history_sentinels`、`search::alphabeta::tests::history::history_carry_survives_handle_round_trips_and_ages_once_per_go` | 検出 |
| [`GS07-B3`](patches/GS07-B3.patch) | 追加の組B | `prepare_root` の呼出しの後、置換表の世代を進める前に、共有pawn履歴を消去する。 | `search::alphabeta::tests::history::history_carry_survives_handle_round_trips_and_ages_once_per_go` | 検出 |
| [`GS09-A1`](patches/GS09-A1.patch) | A | 3番目の手を専用欄で数える代わりに、4番目以降の欄へ足す。 | `search::stats::tests::best_move_rank_zero_through_five_use_the_expected_buckets` | 検出 |
| [`GS09-A2`](patches/GS09-A2.patch) | A | αが上がらなかった場合の順位0を集計外にする代わりに、順位1として足す。 | `search::stats::tests::best_move_rank_zero_through_five_use_the_expected_buckets` | 検出 |
| [`GS09-B1`](patches/GS09-B1.patch) | B | 最善手を実際に探索した手の1始まりの順位で計上する代わりに、0始まりで伝える。 | `search::alphabeta::tests::stats::alpha_improvement_records_the_late_searched_move_rank` | 検出 |
| [`GS09-B2`](patches/GS09-B2.patch) | B | 全手走査した場合だけ最善手順位を計上する代わりに、β打ち切りも計上する。 | `search::alphabeta::tests::stats::beta_cutoff_does_not_record_a_best_move_rank` | 検出 |
| [`GS09-B3`](patches/GS09-B3.patch) | B | 後の手が零窓でαを超えβに届かなければ全窓で読み直す代わりに、深さ1では読み直さない。 | `search::alphabeta::tests::stats::alpha_improvement_records_the_late_searched_move_rank` | 検出 |
| [`GS10-A1`](patches/GS10-A1.patch) | A | 外部停止を記録する代わりに、外部停止をノード上限と分類する。 | `search::alphabeta::tests::team::external_stop_takes_priority_in_both_orders` | 検出 |
| [`GS10-A2`](patches/GS10-A2.patch) | A | 上限到達後の予約を拒否する代わりに、ちょうど上限ならさらに1ノードを予約する。 | `search::alphabeta::tests::team::external_stop_takes_priority_in_both_orders` | 検出 |
| [`GS10-B1`](patches/GS10-B1.patch) | B | 既存理由と新しい理由の高い方を保存する代わりに、最後に来た理由で上書きする。 | `search::alphabeta::tests::team::external_stop_takes_priority_in_both_orders` | 検出 |
| [`GS11-A1`](patches/GS11-A1.patch) | A | 履歴の最後の出現を返す代わりに、履歴の最初の出現を返す。 | `search::alphabeta::tests::repetition_tree::repetition_matches_linear_scan_on_fixed_key_sequences` | 検出 |
| [`GS11-A2`](patches/GS11-A2.patch) | A | フィルタを通った履歴のキーを全64ビットで照合する代わりに、下位15ビットだけ照合する。 | `search::alphabeta::tests::repetition_tree::repetition_matches_linear_scan_on_fixed_key_sequences` | 検出 |
| [`GS11-B1`](patches/GS11-B1.patch) | B | ヌルムーブ直後の位置を含めて照合する代わりに、その次の位置から照合する。 | `search::alphabeta::tests::repetition_tree::repetition_matches_linear_scan_on_fixed_key_sequences` | 検出 |
| [`GS11-B2`](patches/GS11-B2.patch) | B | R2/R3の局面同一性に専用の反復キーを使う代わりに、置換表用のキーを渡す。 | `search::alphabeta::tests::repetition_prohibition::articles_31_r2_r3_and_23_p2_live_paths_use_repetition_keys_and_tt_keeps_rights` | 検出 |
| [`GS11-B3`](patches/GS11-B3.patch) | B | 経路の一致を優先する代わりに、対局履歴にあれば経路の一致を無視する。 | `search::alphabeta::tests::repetition_tree::repetition_matches_linear_scan_on_fixed_key_sequences` | 検出 |
| [`GS12-A1`](patches/GS12-A1.patch) | A | 2手前より大きい場合だけ良化とみなす代わりに、評価値が等しい場合も良化とみなす。 | `search::alphabeta::tests::improving::improving_requires_a_strictly_greater_evaluation` | 検出 |
| [`GS12-B1`](patches/GS12-B1.patch) | B | 同じ手番の2手前を読む代わりに、相手手番の1手前を読む。 | `search::alphabeta::tests::improving::improving_reads_exactly_the_two_plies_earlier_slot` | 検出 |
| [`GS12-B2`](patches/GS12-B2.patch) | B | ヌルムーブ後にも現在の補正付き評価を保存する代わりに、その部分木の評価を保存しない。 | `search::alphabeta::tests::improving::static_evaluation_is_saved_on_the_null_move_path` | 検出 |
| [`GS16-A1`](patches/GS16-A1.patch) | A | 前回の短縮率を反復の時間計算へ使う代わりに、短縮率を常に中立値1000に戻す。 | `search::alphabeta::tests::time::effective_time_budget_carries_previous_time_reduction` | 検出 |
| [`GS16-B1`](patches/GS16-B1.patch) | B | 先読みとして開始した探索を加算の対象外にする代わりに、既に先読み印があれば現在も先読みである探索へ加算する。 | `search::alphabeta::tests::time::effective_time_budget_checks_ponder_bonus_eligibility` | 検出 |
| [`GS16-B2`](patches/GS16-B2.patch) | B | 締切予算を実際の反復継続へ使う代わりに、締切方式の反復を常に開始可能とする。 | `search::alphabeta::tests::time::deadline_worker_does_not_begin_an_iteration_past_its_budget` | 検出 |
| [`GS16-B3`](patches/GS16-B3.patch) | B | 秒読みが0の時計だけを加算と伸縮の対象にする代わりに、持ち時間が残った正の秒読み付き時計も対象にする。 | `search::alphabeta::tests::time::effective_time_budget_checks_ponder_bonus_eligibility` | 検出 |
| [`GS17-A1`](patches/GS17-A1.patch) | A | 最初の先読み通知だけを採用する代わりに、通常探索を除いて2回目以降の通知も上書きする。 | `search::alphabeta::tests::ponder::spawned_ponder_handle_records_only_the_first_notification` | 検出 |
| [`GS17-A2`](patches/GS17-A2.patch) | A | Dropで停止を要求してスレッドをjoinする代わりに、停止だけを要求して待たない。 | `search::alphabeta::tests::handle::dropping_search_handle_requests_stop_and_joins_the_thread` | 生存（`6fc87956`）。テスト変更後は20回中20回失敗。 |
| [`GS17-B1`](patches/GS17-B1.patch) | B | 先読みだけ未的中で起動する代わりに、先読みも通常探索と同じ的中済み時刻0で起動する。 | `search::alphabeta::tests::ponder::spawned_handles_begin_with_the_correct_hit_state` | 検出 |
| [`GS17-B2`](patches/GS17-B2.patch) | B | ハンドルとワーカーに同じ先読み時刻を持たせる代わりに、起動時に値を複製して以後の通知をワーカーへ伝えない。 | `search::alphabeta::tests::ponder::spawned_worker_observes_the_handle_hit_notification` | 検出 |
| [`GS18-A1`](patches/GS18-A1.patch) | A | 王なしで太子2枚を検出した場合に複数太子と分類する代わりに、王駒欠落と分類する。 | `eval::nnue::input::tests::article_20_anchor_errors_and_root_candidate_checks` | 検出 |
| [`GS18-A2`](patches/GS18-A2.patch) | A | 太子と未成酔象の合計で将来の候補を数える代わりに、既に盤上にいる太子だけを数える。 | `eval::nnue::input::tests::article_20_anchor_errors_and_root_candidate_checks` | 検出 |
| [`GS18-A3`](patches/GS18-A3.patch) | A | 王が2枚なら拒否する代わりに、王が3枚になるまで受理する。 | `eval::nnue::input::tests::article_20_anchor_errors_and_root_candidate_checks` | 検出 |
| [`GS18-B1`](patches/GS18-B1.patch) | B | 同期入口で根エラーを返す代わりに、検査結果を捨てて探索へ進む。 | `search::alphabeta::tests::network::synchronous_search_propagates_an_unsupported_root` | 検出 |
| [`GS18-B2`](patches/GS18-B2.patch) | B | 現在スレッドの入口で根エラーを返す代わりに、検査結果を捨てて探索へ進む。 | `search::alphabeta::tests::network::current_thread_search_propagates_an_unsupported_root` | 検出 |
| [`GS18-B3`](patches/GS18-B3.patch) | B | 非同期入口の根エラーをUnsupportedRootとして返す代わりに、未準備と分類する。 | `search::alphabeta::tests::network::background_search_propagates_an_unsupported_root` | 検出 |
| [`GS18-B4`](patches/GS18-B4.patch) | B | 王駒の一意性をSimpleだけに要求する代わりに、A型のLayerStackにも要求する。 | `search::alphabeta::tests::network::layer_stack_accepts_a_root_without_unique_half_kp_anchors` | 検出 |
| [`GS18-B5`](patches/GS18-B5.patch) | B | Simpleの評価入口で王駒エラーの型を保持する代わりに、全てを欠落と分類する。 | `eval::nnue::network::tests::simple_evaluation_propagates_a_typed_anchor_error` | 検出 |
| [`GS20-A1`](patches/GS20-A1.patch) | A | 長さ16,385のアーキテクチャをサイズエラーで拒否する代わりに、ヘッダ本体の解釈へ進む。 | `eval::nnue::network::tests::format::header_only_rejections_distinguish_all_causes` | 検出 |
| [`GS20-A2`](patches/GS20-A2.patch) | A | ネットの識別ハッシュが異なればHashエラーを返す代わりに、その欄を検査しない。 | `eval::nnue::network::tests::format::header_only_rejections_distinguish_all_causes` | 検出 |
| [`GS20-A3`](patches/GS20-A3.patch) | A | i16の範囲外をLebRangeで拒否する代わりに、下位16ビットへ切り詰めて受理する。 | `eval::nnue::network::tests::format::leb128_short_blocks_check_ranges_and_counts` | 検出 |
| [`GS20-A4`](patches/GS20-A4.patch) | A | 整数を必要個数読めなければLebCountを返す代わりに、途中切れと分類する。 | `eval::nnue::network::tests::format::leb128_short_blocks_check_ranges_and_counts` | 検出 |
| [`GS20-A5`](patches/GS20-A5.patch) | A | 10バイト目の符号拡張が不正な値をLebOverflowで拒否する代わりに、LebRangeと誤分類する。 | `eval::nnue::network::tests::format::leb128_short_blocks_check_tenth_byte` | 検出 |
| [`GS20-A6`](patches/GS20-A6.patch) | A | 不正なUTF-8のアーキテクチャをUTF-8エラーにする代わりに、長さエラーと分類する。 | `eval::nnue::network::tests::format::header_only_rejections_distinguish_all_causes` | 検出 |
| [`GS20-A7`](patches/GS20-A7.patch) | A | 復号後に短いブロックに余ったバイトも拒否する代わりに、余りを無視する。 | `eval::nnue::network::tests::format::leb128_short_blocks_check_ranges_and_counts` | 検出 |
| [`GS20-A8`](patches/GS20-A8.patch) | A | 圧縮バイト数が個数の3倍を超えれば拒否する代わりに、3倍より1バイト多くても読もうとする。 | `eval::nnue::network::tests::format::leb128_short_blocks_check_ranges_and_counts` | 検出 |
| [`GS20-B1`](patches/GS20-B1.patch) | B | 本体の末尾に余分なバイトがあれば拒否する代わりに、LayerStackの本体の後ろを無視する。 | `eval::nnue::network::tests::format::full_body_rejects_three_trailing_bytes` | 検出 |
| [`GS20-B2`](patches/GS20-B2.patch) | B | FT重みのLEBエラーを重みの区画名で返す代わりに、バイアスの区画名で返す。 | `eval::nnue::network::tests::format::full_decode_preserves_ft_section_error_identity` | 検出 |
| [`GS20-B3`](patches/GS20-B3.patch) | B | 復号したFTバイアスをそのまま検証する代わりに、後半を前半で上書きしてミラー違反を隠す。 | `eval::nnue::network::tests::format::full_decode_rejects_mirror_mismatch` | 検出 |
| [`GS20-B4`](patches/GS20-B4.patch) | B | 32768を超過として拒否する代わりに、その値まで受理する。 | `eval::nnue::network::tests::format::full_decode_rejects_accumulator_bound_violation` | 検出 |
| [`GS21-A1`](patches/GS21-A1.patch) | A | 偶数幅1024を受理する代わりに、1024を上限外とする。 | `eval::nnue::network::tests::format::width_and_scale_accept_their_scalar_boundaries` | 検出 |
| [`GS21-A2`](patches/GS21-A2.patch) | A | 範囲内でも奇数幅は拒否する代わりに、範囲だけを検査する。 | `eval::nnue::network::tests::format::width_and_scale_accept_their_scalar_boundaries` | 検出 |
| [`GS21-B1`](patches/GS21-B1.patch) | B | 最小の正の除数1を受理する代わりに、除数1も非正数と同じく拒否する。 | `eval::nnue::network::tests::format::width_and_scale_accept_their_scalar_boundaries` | 検出 |
| [`GS21-B2`](patches/GS21-B2.patch) | B | 除数を先に検査する代わりに、後続の配列の形と範囲を検査してから除数を拒否する。 | `eval::nnue::network::tests::format::constructors_reject_invalid_scalars_before_reading_arrays` | 検出 |
| [`GS21-B3`](patches/GS21-B3.patch) | B | SimpleのL1の入力寸法を両視点分で検査する代わりに、片側分の幅で検査する。 | `eval::nnue::network::tests::format::small_valid_network_checks_dense_array_dimensions` | 検出 |
| [`GS22-A1`](patches/GS22-A1.patch) | A | 指数30まで許す代わりに、31も許す。 | `eval::pst::fm::tests::fm_header_distinguishes_exponent_and_sign_errors` | 検出 |
| [`GS22-A2`](patches/GS22-A2.patch) | A | 符号は−1と1だけ許す代わりに、0も許す。 | `eval::pst::fm::tests::fm_header_distinguishes_exponent_and_sign_errors` | 検出 |
| [`GS22-A3`](patches/GS22-A3.patch) | A | 盤上に現れる非王駒の価値0を拒否する代わりに、0も許す。 | `eval::pst::format::tests::piece_value_array_distinguishes_range_nonpositive_and_royal_errors` | 検出 |
| [`GS22-A4`](patches/GS22-A4.patch) | A | どちらの王駒も最高の非王駒価値と歩兵価値の和に等しいことを要求する代わりに、歩兵価値を足さない。 | `eval::pst::format::tests::piece_value_array_distinguishes_range_nonpositive_and_royal_errors` | 検出 |
| [`GS22-A5`](patches/GS22-A5.patch) | A | 駒価値の明示上限を超える欄は拒否する代わりに、上限を1超えた値まで許す。 | `eval::pst::format::tests::piece_value_array_distinguishes_range_nonpositive_and_royal_errors` | 検出 |
| [`GS22-A6`](patches/GS22-A6.patch) | A | 外側でFMのランクを先に拒否する代わりに、不正な小さいランクをサイズ判定に回す。 | `eval::pst::tests::fm_tests::decode_rejects_invalid_fm_rank_before_reading_the_body` | 検出 |
| [`GS22-B1`](patches/GS22-B1.patch) | B | 外側の検査和を照合する代わりに、不一致でも読み進める。 | `eval::pst::tests::checksum_covers_both_endpoints_and_piece_values` | 検出 |
| [`GS22-B2`](patches/GS22-B2.patch) | B | 格納された駒価値を正しい状態番号で復号する代わりに、全欄を1つずらして別の駒の値を渡す。 | `eval::pst::tests::full_decode_reports_invalid_values_for_the_correct_piece_state` | 検出 |
| [`GS22-B3`](patches/GS22-B3.patch) | B | チェックサムが正しいだけでは駒価値表を受理しない契約を変え、表の検証を呼ばずに受理する。 | `eval::pst::tests::full_decode_reports_invalid_values_for_the_correct_piece_state` | 検出 |
| [`GS23-A1`](patches/GS23-A1.patch) | A | 負の商の端数を0へ丸める代わりに、負の無限大へ丸める。 | `eval::pst::fm::tests::fixed_accumulator_correction_truncates_signed_fractions_toward_zero` | 検出 |
| [`GS23-A2`](patches/GS23-A2.patch) | A | 指数が1増すと分母を4倍にする代わりに、分母を2倍にする。 | `eval::pst::fm::tests::fixed_accumulator_correction_obeys_all_exponents` | 検出 |
| [`GS23-A3`](patches/GS23-A3.patch) | A | 自己相互作用の和を引く代わりに、自己項を2駒間の補正へ混ぜる。 | `eval::pst::fm::tests::fixed_accumulator_correction_subtracts_self_terms` | 検出 |
| [`GS23-B1`](patches/GS23-B1.patch) | B | 次元ごとに符号を使う代わりに、すべての次元で先頭の符号を使う。 | `eval::pst::fm::tests::fixed_accumulator_correction_applies_each_dimension_sign` | 検出 |
| [`GS23-B2`](patches/GS23-B2.patch) | B | 埋め込みをファイル上の次元順に復号する代わりに、各行の次元の順序を反転させる。 | `eval::pst::fm::tests::section_round_trip_preserves_every_embedding_and_signed_self_term` | 検出 |
| [`GS25-A1`](patches/GS25-A1.patch) | A | 律速のバッチ上限に従う代わりに、呼び出しごとに全問い合わせを1バッチへ渡す。 | `search::mcts::engine::tests::inference_boundary_batches_queries_and_preserves_raw_logits_and_query_order` | 検出 |
| [`GS25-A2`](patches/GS25-A2.patch) | A | 投入順で各バッチを評価する代わりに、バッチの順序を反転する。 | `search::mcts::engine::tests::inference_boundary_batches_queries_and_preserves_raw_logits_and_query_order` | 検出 |
| [`GS25-B1`](patches/GS25-B1.patch) | B | αβ探索器では非対応と分類する代わりに、未準備と分類する。 | `search::searcher::tests::alpha_beta_inference_is_unsupported_even_for_empty_queries` | 検出 |
| [`GS25-B2`](patches/GS25-B2.patch) | B | 空の問い合わせも探索方式を検査する代わりに、方式の振り分け前に成功として返す。 | `search::searcher::tests::alpha_beta_inference_is_unsupported_even_for_empty_queries` | 検出 |

## フェーズ2の判定との比較

- `GS17-A2`: フェーズ2では検出したが、このコミットでは生存。

履歴表を探索の準備まで確保しないため、ワーカーが停止を見た後の `Searcher::alpha_beta()` の構築は軽く、所有側が印を読む前にワーカーが終了し得る。
テストでは探索器を先に構築し、停止後から終了の印を立てるまでに `thread::yield_now()` を1万回呼ぶ。
仕事量や実時間は合否の条件ではなく、joinがあればワーカーの終了を待ってから印を読む。

テスト変更後の無変異の実行は10回中10回通った。
この追加検査の結果は、`6fc87956` を対象とする組ごとの集計には含めていない。
