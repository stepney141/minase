# 規則の組どうしの関係を検査するテストの変異測定

対象はコミット `4c7320887764812dfab9ddb047cbdf58f2717fb9` の `minase-core` である。
最初に変異なしで関係のテストを実行し、24件すべて通過した。
各変異は同じコミットを `git archive` で展開した先に1つずつ当てた。
実行後は `git apply -R` で戻し、変更したファイルが元とバイト単位で等しいことを検査した。

```console
$ PYTHONDONTWRITEBYTECODE=1 python3 docs/measurements/rule-code-relation-tests/rule-code-relation-tests-phase4/run_relations.py
```

スクリプトは `CARGO_BUILD_JOBS=3` と `RUST_TEST_THREADS=3` を設定した。
無変異および変異ごとの全体実行は `nice -n 10 cargo test -p minase-core --lib movegen::tests::relations -- --test-threads=3` で絞った。
担当のテストは同コマンドでフィルタを表中の完全名に替え、`--exact` を追加して単独で実行した。
変異ごとの結果は `results.jsonl` にある。スクリプトは個別のコマンドと出力を `logs/` に書くが、本記録には含めていない。

## 実行環境

```console
$ uname -srm
Linux 6.18.65-1-lts x86_64
$ LC_ALL=C lscpu | grep -E "^(CPU\(s\)|Model name|Thread\(s\) per core|Core\(s\) per socket|Socket\(s\)):"
CPU(s):                                  20
Model name:                              Intel(R) Core(TM) Ultra 7 265KF
Thread(s) per core:                      1
Core(s) per socket:                      20
Socket(s):                               1
$ rustc --version
rustc 1.100.0 (0ef1bc386 2026-11-09)
$ nice -n 10 cargo --version
cargo 1.100.0 (3acc79c0c 2026-11-05)
```

## 件数

| 群 | 検出 | 生存 | 未実行 | 適用不可 |
| --- | --- | --- | --- | --- |
| 組合せの14個（担当のテストだけ） | 14 | 0 | 0 | 0 |
| 組合せの14個（関係のテスト全体） | 14 | 0 | 0 | 0 |
| 陰性対照（関係のテスト全体） | 0 | 1 | 0 | 0 |
| 元の66個（関係のテスト全体） | 30 | 0 | 32 | 4 |

担当のテストが検出しなかった変異：なし。
フェーズ0で既存のテストが検出しなかった13個のうち、新しいテストは13個を検出した。
「到達」と分類した変異は30個で、生存した変異はなし。

## 組合せの変異と陰性対照

| 変異 | 担当のテスト（`--exact`） | 担当の結果 | 関係のテスト全体 | 全体実行で失敗したテスト |
| --- | --- | --- | --- | --- |
| `M01` | `movegen::tests::relations::promotion::article_18_30_p6_removes_only_eligible_unpromoted_versions` | 検出 | 検出 | `movegen::tests::relations::promotion::article_18_30_p6_removes_only_eligible_unpromoted_versions`、`movegen::tests::relations::promotion::article_19_30_last_rank_relief_reaches_both_colors` |
| `M02` | `movegen::tests::relations::promotion::article_19_30_p3_p4_grant_last_rank_relief_without_forcing_go_between` | 検出 | 検出 | `movegen::tests::relations::promotion::article_19_30_last_rank_relief_reaches_both_colors`、`movegen::tests::relations::promotion::article_19_30_p3_p4_grant_last_rank_relief_without_forcing_go_between` |
| `M03` | `movegen::tests::relations::promotion::article_19_30_p3_p4_grant_last_rank_relief_without_forcing_go_between` | 検出 | 検出 | `movegen::tests::relations::promotion::article_18_30_forced_promotion_requires_a_last_rank_pawn_or_lance`、`movegen::tests::relations::promotion::article_18_30_p6_removes_only_eligible_unpromoted_versions`、`movegen::tests::relations::promotion::article_19_30_last_rank_relief_reaches_both_colors`、`movegen::tests::relations::promotion::article_19_30_p3_p4_grant_last_rank_relief_without_forcing_go_between`、`movegen::tests::relations::trajectories::article_18_30_p1_p2_waiting_expires_and_p1_restarts` |
| `M04` | `movegen::tests::relations::promotion::article_30_p5_changes_only_pawns_and_limits_deferred_promotion_to_last_rank` | 検出 | 検出 | `movegen::tests::relations::promotion::article_18_30_forced_promotion_requires_a_last_rank_pawn_or_lance`、`movegen::tests::relations::promotion::article_19_30_last_rank_relief_reaches_both_colors`、`movegen::tests::relations::promotion::article_19_30_p3_p4_grant_last_rank_relief_without_forcing_go_between`、`movegen::tests::relations::promotion::article_30_p5_changes_only_pawns_and_limits_deferred_promotion_to_last_rank`、`movegen::tests::relations::promotion::article_30_p5_preserves_waiting_non_pawn_and_limits_marked_pawn_moves`、`movegen::tests::relations::trajectories::article_18_30_p1_p2_waiting_expires_and_p1_restarts` |
| `M05` | `movegen::tests::relations::promotion::article_30_p1_p2_extend_quiet_promotion_to_their_zones` | 検出 | 検出 | `movegen::tests::relations::promotion::article_30_p1_p2_extend_quiet_promotion_to_their_zones`、`movegen::tests::relations::promotion::article_30_recovered_p2_allows_quiet_zone_exit` |
| `M06` | `movegen::tests::relations::lion::article_14_15_29_l2_exempts_only_the_new_lion_from_senjishi` | 検出 | 検出 | `movegen::tests::relations::lion::article_14_15_29_l2_exempts_only_the_new_lion_from_senjishi` |
| `M07` | `movegen::tests::relations::lion::article_14_15_29_l2_exempts_only_the_new_lion_from_senjishi` | 検出 | 検出 | `movegen::tests::relations::lion::article_14_15_29_l2_exempts_only_the_new_lion_from_senjishi`、`movegen::tests::relations::lion::article_15_senjishi_only_removes_lion_captures`、`movegen::tests::relations::lion::article_29_l1_filters_all_non_lion_recaptures` |
| `M08` | `movegen::tests::relations::lion::article_13_16_29_l3_matches_jump_after_removing_the_intermediate_piece` | 検出 | 検出 | `movegen::tests::relations::lion::article_13_16_29_l3_matches_jump_after_removing_the_intermediate_piece`、`movegen::tests::relations::lion::article_14_15_lion_recaptures_added_by_senjishi_rules_are_adjacent` |
| `M09` | `movegen::tests::relations::lion::article_13_16_29_l3_matches_jump_after_removing_the_intermediate_piece` | 検出 | 検出 | `movegen::tests::relations::lion::article_13_16_29_l3_matches_jump_after_removing_the_intermediate_piece` |
| `M10` | `movegen::tests::relations::frames::article_14_15_29_senjishi_rules_are_inert_without_record` | 検出 | 検出 | `movegen::tests::relations::frames::article_14_15_29_senjishi_rules_are_inert_without_record`、`movegen::tests::relations::lion::article_13_16_29_l3_matches_jump_after_removing_the_intermediate_piece`、`movegen::tests::relations::lion::article_14_15_29_l2_exempts_only_the_new_lion_from_senjishi`、`movegen::tests::relations::lion::article_14_15_lion_recaptures_added_by_senjishi_rules_are_adjacent`、`movegen::tests::relations::lion::article_15_29_l4_combines_l0_non_lion_and_l1_lion_moves`、`movegen::tests::relations::lion::article_16_tsukegui_overrides_protection_and_senjishi` |
| `M11` | `movegen::tests::relations::lion::article_29_l1_filters_all_non_lion_recaptures` | 検出 | 検出 | `movegen::tests::relations::lion::article_29_l1_filters_all_non_lion_recaptures` |
| `M12` | `movegen::tests::relations::promotion::article_19_30_last_rank_relief_reaches_both_colors` | 検出 | 検出 | `movegen::tests::relations::promotion::article_19_30_last_rank_relief_reaches_both_colors`、`movegen::tests::relations::promotion::article_19_30_p3_p4_grant_last_rank_relief_without_forcing_go_between` |
| `M13` | `movegen::tests::relations::frames::article_18_30_promotion_preserves_move_shapes` | 検出 | 検出 | `movegen::tests::relations::frames::article_18_30_promotion_preserves_move_shapes`、`movegen::tests::relations::promotion::article_18_30_p6_removes_only_eligible_unpromoted_versions` |
| `M14` | `movegen::tests::relations::trajectories::article_18_30_p1_p2_waiting_expires_and_p1_restarts` | 検出 | 検出 | `movegen::tests::relations::trajectories::article_18_30_p1_p2_waiting_expires_and_p1_restarts` |
| `N01` | なし | 対象外 | 生存 | 失敗なし |

担当テストの最初の失敗の抜粋は `fixed-diagnostics.log` にある。
フェーズ0の変異表に記された入力とは異なる入力で先に失敗した場合も、上の表では担当テストの終了結果を記録した。
N01が除くのは取らない跳びで、比べる規則の組から同じ着手が消える。
名指しの跳びは捕獲なので、この陰性対照では失われない。

## 元の66個の変異

経路と未実行の根拠はフェーズ0の `baseline-results.md` から転記した。
置き換えが適用できない4個も実行していない。

| 変異 | 規則コード | 関係の経路 | 結果 | 失敗したテスト名または到達しない根拠 |
| --- | --- | --- | --- | --- |
| `L2-off` | L2 | 元の置き換えは適用不可 | 適用不可 | 先獅子の記録を捕獲升だけにした後、代入の書式と述語が変わり、元の正規表現が一致しない。 |
| `L2-any-square` | L2 | 元の置き換えは適用不可 | 適用不可 | 先獅子の記録の型は捕獲升だけになり、比較対象に trigger.square がない。 |
| `L2-unpromoted` | L2 | 元の置き換えは適用不可 | 適用不可 | 成否の判定は専用の述語内へ移り、元のファイルに is_some_and(PieceCode::is_promoted) がない。D2では記録升に獅子が残るなら直前に成った麒麟なので、同じ意味の変異は合法手を変えない。 |
| `kirin-flag` | L2 | 元の置き換えは適用不可 | 適用不可 | 麒麟が成ったことを別に記録する状態がなくなり、その代入をする式がない。 |
| `L1-lion-too` | L1 | 到達 | 検出 | `movegen::tests::relations::lion::article_13_16_29_l3_matches_jump_after_removing_the_intermediate_piece`、`movegen::tests::relations::lion::article_15_29_l4_combines_l0_non_lion_and_l1_lion_moves`、`movegen::tests::relations::lion::article_29_l1_filters_all_non_lion_recaptures` |
| `L1-foot` | L1 | 到達 | 検出 | `movegen::tests::relations::lion::article_29_l1_filters_all_non_lion_recaptures` |
| `L4-off` | L4 | 到達 | 検出 | `movegen::tests::relations::lion::article_15_29_l4_combines_l0_non_lion_and_l1_lion_moves` |
| `L0-nofoot` | L0 | 到達 | 検出 | `movegen::tests::relations::lion::article_13_16_29_l3_matches_jump_after_removing_the_intermediate_piece`、`movegen::tests::relations::lion::article_14_15_lion_recaptures_added_by_senjishi_rules_are_adjacent`、`movegen::tests::relations::lion::article_29_l1_filters_all_non_lion_recaptures` |
| `L0-never` | L0 | 到達 | 検出 | `movegen::tests::relations::lion::article_14_15_29_l2_exempts_only_the_new_lion_from_senjishi`、`movegen::tests::relations::lion::article_15_29_l4_combines_l0_non_lion_and_l1_lion_moves` |
| `L3-off` | L3 | 到達 | 検出 | `movegen::tests::relations::lion::article_13_16_29_l3_matches_jump_after_removing_the_intermediate_piece` |
| `L3-always` | L3 | 到達 | 検出 | `movegen::tests::relations::lion::article_13_16_29_l3_matches_jump_after_removing_the_intermediate_piece` |
| `tsukegui-prio` | L0 | 到達 | 検出 | `movegen::tests::relations::lion::article_14_15_lion_recaptures_added_by_senjishi_rules_are_adjacent`、`movegen::tests::relations::lion::article_16_tsukegui_overrides_protection_and_senjishi` |
| `P3-off` | P3 | 到達 | 検出 | `movegen::tests::relations::promotion::article_19_30_last_rank_relief_reaches_both_colors`、`movegen::tests::relations::promotion::article_19_30_p3_p4_grant_last_rank_relief_without_forcing_go_between` |
| `P3-always` | P3 | 到達 | 検出 | `movegen::tests::relations::promotion::article_19_30_last_rank_relief_reaches_both_colors` |
| `P4-off` | P4 | 到達 | 検出 | `movegen::tests::relations::promotion::article_19_30_last_rank_relief_reaches_both_colors`、`movegen::tests::relations::promotion::article_19_30_p3_p4_grant_last_rank_relief_without_forcing_go_between` |
| `P4-always` | P4 | 到達 | 検出 | `movegen::tests::relations::promotion::article_19_30_last_rank_relief_reaches_both_colors` |
| `P6-off` | P6 | 到達 | 検出 | `movegen::tests::relations::frames::article_18_30_promotion_preserves_move_shapes`、`movegen::tests::relations::promotion::article_18_30_p6_removes_only_eligible_unpromoted_versions`、`movegen::tests::relations::promotion::article_19_30_last_rank_relief_reaches_both_colors` |
| `P6-all-kinds` | P6 | 到達 | 検出 | `movegen::tests::relations::promotion::article_18_30_forced_promotion_requires_a_last_rank_pawn_or_lance`、`movegen::tests::relations::promotion::article_18_30_p6_removes_only_eligible_unpromoted_versions`、`movegen::tests::relations::promotion::article_19_30_last_rank_relief_reaches_both_colors`、`movegen::tests::relations::promotion::article_19_30_p3_p4_grant_last_rank_relief_without_forcing_go_between`、`movegen::tests::relations::trajectories::article_18_30_p1_p2_waiting_expires_and_p1_restarts` |
| `P5-relief-kept` | P5 | 到達 | 検出 | `movegen::tests::relations::promotion::article_18_30_p6_removes_only_eligible_unpromoted_versions` |
| `P5-optional` | P5 | 到達 | 検出 | `movegen::tests::relations::promotion::article_30_p5_changes_only_pawns_and_limits_deferred_promotion_to_last_rank`、`movegen::tests::relations::promotion::article_30_p5_preserves_waiting_non_pawn_and_limits_marked_pawn_moves` |
| `P5-P2-quiet` | P5 | 到達 | 検出 | `movegen::tests::relations::promotion::article_30_p5_changes_only_pawns_and_limits_deferred_promotion_to_last_rank`、`movegen::tests::relations::promotion::article_30_p5_preserves_waiting_non_pawn_and_limits_marked_pawn_moves` |
| `P5-any-rank` | P5 | 到達 | 検出 | `movegen::tests::relations::promotion::article_18_30_forced_promotion_requires_a_last_rank_pawn_or_lance`、`movegen::tests::relations::promotion::article_30_p5_changes_only_pawns_and_limits_deferred_promotion_to_last_rank`、`movegen::tests::relations::promotion::article_30_p5_preserves_waiting_non_pawn_and_limits_marked_pawn_moves`、`movegen::tests::relations::trajectories::article_18_30_p5_deferral_survives_moves_and_p2_expiration` |
| `P5-block-off` | P5 | 到達 | 検出 | `movegen::tests::relations::promotion::article_30_p5_changes_only_pawns_and_limits_deferred_promotion_to_last_rank`、`movegen::tests::relations::promotion::article_30_p5_preserves_waiting_non_pawn_and_limits_marked_pawn_moves`、`movegen::tests::relations::trajectories::article_18_30_p5_deferral_survives_moves_and_p2_expiration` |
| `P5-no-persist` | P5 | 到達 | 検出 | `movegen::tests::relations::promotion::article_30_p5_preserves_waiting_non_pawn_and_limits_marked_pawn_moves`、`movegen::tests::relations::trajectories::article_18_30_p5_deferral_survives_moves_and_p2_expiration` |
| `P5-P2-expire` | P5 | 到達 | 検出 | `movegen::tests::relations::promotion::article_30_p5_preserves_waiting_non_pawn_and_limits_marked_pawn_moves`、`movegen::tests::relations::trajectories::article_18_30_p5_deferral_survives_moves_and_p2_expiration` |
| `P5-untracked` | P5 | 到達 | 検出 | `movegen::tests::relations::promotion::article_30_p5_preserves_waiting_non_pawn_and_limits_marked_pawn_moves`、`movegen::tests::relations::trajectories::article_15_24_30_shared_moves_preserve_board_and_update_rule_state`、`movegen::tests::relations::trajectories::article_18_30_p5_deferral_survives_moves_and_p2_expiration` |
| `P5-sfen` | P5 | なし（拡張SFENの保留欄） | 未実行 | `拡張SFEN`は、保留の印を持つD1は`PositionBuilder`で作り、D2は記録も印も着手列で作るため、変異がある拡張SFENの保留欄の分岐を使わない。 |
| `P2-no-wait` | P2 | 到達 | 検出 | `movegen::tests::relations::trajectories::article_18_30_p1_p2_waiting_expires_and_p1_restarts` |
| `P2-no-exit` | P2 | 到達 | 検出 | `movegen::tests::relations::promotion::article_30_p1_p2_extend_quiet_promotion_to_their_zones`、`movegen::tests::relations::promotion::article_30_recovered_p2_allows_quiet_zone_exit` |
| `P2-no-expire` | P2 | 到達 | 検出 | `movegen::tests::relations::trajectories::article_18_30_p1_p2_waiting_expires_and_p1_restarts` |
| `P2-defer-in-zone` | P2 | 到達 | 検出 | `movegen::tests::relations::promotion::article_19_30_last_rank_relief_reaches_both_colors`、`movegen::tests::relations::trajectories::article_18_30_p1_p2_waiting_expires_and_p1_restarts` |
| `P1-no-wait` | P1 | 到達 | 検出 | `movegen::tests::relations::promotion::article_19_30_last_rank_relief_reaches_both_colors`、`movegen::tests::relations::trajectories::article_18_30_p1_p2_waiting_expires_and_p1_restarts` |
| `P1-outside-zone` | P1 | 到達 | 検出 | `movegen::tests::relations::promotion::article_17_18_30_promotion_requires_an_eligible_piece_and_zone`、`movegen::tests::relations::promotion::article_17_18_two_stage_moves_never_promote`、`movegen::tests::relations::promotion::article_30_p1_p2_extend_quiet_promotion_to_their_zones`、`movegen::tests::relations::promotion::article_30_recovered_p2_allows_quiet_zone_exit` |
| `P1-never-defer` | P1 | 到達 | 検出 | `movegen::tests::relations::promotion::article_19_30_last_rank_relief_reaches_both_colors`、`movegen::tests::relations::trajectories::article_15_24_30_shared_moves_preserve_board_and_update_rule_state`、`movegen::tests::relations::trajectories::article_18_30_p1_p2_waiting_expires_and_p1_restarts` |
| `pred-P5-P0` | P5 | なし（`PredecessorGenerator`） | 未実行 | `PredecessorGenerator`に分類した2個は局面から直前局面へ戻る生成器の処理であり、前向きに`Position::try_make_move`を使う手順からは呼ばれない。 |
| `pred-P5-P2` | P5 | なし（`PredecessorGenerator`） | 未実行 | `PredecessorGenerator`に分類した2個は局面から直前局面へ戻る生成器の処理であり、前向きに`Position::try_make_move`を使う手順からは呼ばれない。 |
| `R1-key-norights` | R1 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `R2R3-key-rights` | R2 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `R1-5th` | R1 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `R1-3rd` | R1 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `R1-min13` | R1 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `R1-min11` | R1 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `R1-cand-off1` | R1 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `R1-lance-rev` | R1 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `R1-cap-rev` | R1 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `R1-interval` | R1 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `R1-winner` | R1 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `R1-att-royal` | R1 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `R1-att-piece` | R1 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `R1-att-anypiece` | R1 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `R2-off` | R2 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `R3-3rd` | R3 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `R3-5th` | R3 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `E3-off` | E3 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `E2-off` | E2 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `E1-off` | E1 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `E3a-1` | E3 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `E3b-off` | E3 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `E3c-4` | E3 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `E3c-adj` | E3 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `E3-dead` | E3 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `E3-draw` | E3 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `E0-grace` | E0 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `E0-pawn` | E0 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `root-rep` | R1 | なし（`Game`） | 未実行 | `Game`に分類した29個は`Rules`の反復や駒枯れの値を読む処理であり、`MoveRules`を使う合法手生成、成りの判定、および局面適用からは呼ばれない。 |
| `P1-exit-zone` | P1 | 到達 | 検出 | `movegen::tests::relations::promotion::article_30_p1_p2_extend_quiet_promotion_to_their_zones`、`movegen::tests::relations::promotion::article_30_recovered_p2_allows_quiet_zone_exit` |

## 1スレッドの追加実行時間

無変異の最初の `cargo test` を測定から除き、その実行と同じテストバイナリ `minase_core-0886a5160c78f194` を直接起動した。
`RUST_TEST_THREADS=1` と `nice -n 10` を指定し、各回で `__relation_phase4_no_such_test__`（0件）、続いて `movegen::tests::relations`（24件）を実行した。
単調時計で起動から終了までを測り、実行0件の時間を引いた。

| 回 | 関係のテスト（秒） | 0件（秒） | 差（秒） |
| --- | --- | --- | --- |
| 1 | 0.635106 | 0.001374 | 0.633733 |
| 2 | 0.640646 | 0.001565 | 0.639081 |
| 3 | 0.695578 | 0.001977 | 0.693601 |
| 4 | 0.576428 | 0.001738 | 0.574690 |
| 5 | 0.649567 | 0.001705 | 0.647862 |

差の中央値は **0.639081秒**、最大は **0.693601秒**。
5回とも設計書の上限である5秒以内だった。

```text
測定前の uptime: 11:01:29 up 6 days,  2:58,  3 users,  load average: 19.57, 19.96, 19.05
測定後の uptime: 11:01:32 up 6 days,  2:58,  3 users,  load average: 19.52, 19.94, 19.05
```

## 表示件数の比較

`nice -n 10 cargo test -p minase-core --lib movegen::tests::relations -- --show-output --test-threads=3` を2回実行した。
関係ごとの表示は空でなく、数を表示する36行が並べ替え後に一致した。
抽出して並べ替えた行は `counts-1.txt` にある。

```text
F1: positions=166 pairs=1728 changed_moves=43968
F2: positions=174 pairs=960 changed_moves=33792
F3: positions=164 pairs=864 changed_moves=0
L-A: positions=176 triples=192 changed_moves=23424
L-B: positions=16 sets=192 changed_moves=16320
L-C: positions=24 triples=192 changed_moves=20736
L-D: positions=182 sets=576 changed_moves=33216
L-E: positions=16 pairs=288 changed_moves=576
L-F: positions=22 pairs=288 changed_moves=1728
L-G: positions=12 position_move_rows=26 sets=576 changed_moves=1728
L-H: position_move_rows=16 sets=576 changed_moves=0
P-A (decision): inputs=15560 checks=717408
P-A (legal moves): positions=172 sets=576 promoted_moves=118848 changed_moves=0
P-B (decision): inputs=15560 checks=717408
P-B (legal moves): positions=186 pairs=288 changed_moves=4608
P-C P3 (legal moves): positions=20 comparisons=5568 changed_moves=864
P-C P3: inputs=7240 comparisons=158976
P-C P4 (legal moves): positions=20 comparisons=5760 changed_moves=576
P-C P4: inputs=7240 comparisons=159024
P-D P1 (legal moves): position_move_rows=8 comparisons=1344 changed_moves=576
P-D P1: inputs=4996 comparisons=79936
P-D P2 (legal moves): position_move_rows=8 comparisons=1344 changed_moves=960
P-D P2: inputs=4996 comparisons=79936
P-E deferred pawn (legal moves): positions=12 checks=3264 changed_moves=0
P-E deferred pawn: inputs=12 checks=272
P-E non-pawn (legal moves): positions=2 pairs=288 changed_moves=0
P-E non-pawn: inputs=15504 comparisons=357440
Promotion table: inputs=15560 calls=717408
T-A: rules=576 colors=2 positions=6 changed_moves=0
T-B TB1: pairs=96 colors=2 positions=2 changed_moves=192
T-B TB2: pairs=96 colors=2 positions=2 changed_moves=192
T-B TB3: pairs=96 colors=2 positions=2 changed_moves=192
T-C TC1: pairs=192 colors=2 positions=2 changed_moves=0
T-C TC2: pairs=192 colors=2 positions=2 changed_moves=384
T-C TC3: pairs=192 colors=2 positions=4 changed_moves=384
T-C TC4: pairs=96 colors=2 positions=4 changed_moves=0
```

## `grep` の結果

新しい関係モジュールでは、禁止した3関数に一致する行がなく、`promotion_choice_for` は `relations/promotion.rs` にだけあった。
全crateに範囲を広げると、`minase` の既存のインラインテスト（`see.rs` の `#[cfg(test)]` 以下）にも呼び出しがあった。
この2箇所は新しい関係モジュールの検査対象外である。

```console
$ grep -RnE '--include=*.rs' 'special_move_is_legal|lion_capturer_promoted_to_lion|attackers_to_by' crates/minase-core/src/movegen/tests/relations
[終了値 1]
$ grep -RnE '--include=*.rs' promotion_choice_for crates
crates/minase/src/search/alphabeta/see.rs:11://! 取り返す駒の成りは[`MoveRules::promotion_choice_for`]で判定し、成り規則を複製しない。
crates/minase/src/search/alphabeta/see.rs:100:        let promotion_choice = rules.promotion_choice_for(
crates/minase/src/search/alphabeta/see.rs:163:            rules.promotion_choice_for(
crates/minase/src/search/alphabeta/see.rs:282:            let promotion_choice = rules.promotion_choice_for(
crates/minase/src/search/alphabeta/see.rs:614:            rules.promotion_choice_for(
crates/minase-core/src/movegen/mod.rs:290:        match self.rules.promotion_choice_for(
crates/minase-core/src/movegen/tests/relations/promotion.rs:310:                    rules.promotion_choice_for(
crates/minase-core/src/movegen/generate.rs:162:            .promotion_choice_for(color, kind, false, from, base.to, false, deferred)
crates/minase-core/src/movegen/search_captures.rs:338:            self.rules().promotion_choice_for(
crates/minase-core/src/promotion.rs:71:        self.promotion_choice_for(
crates/minase-core/src/promotion.rs:98:    pub fn promotion_choice_for(
crates/minase-core/src/position/make_move.rs:172:            && rules.promotion_choice_for(
[終了値 0]
```
```console
$ git grep -nE '#\[cfg\(test\)\]|promotion_choice_for' 4c732088 -- crates/minase/src/search/alphabeta/see.rs
4c732088:crates/minase/src/search/alphabeta/see.rs:11://! 取り返す駒の成りは[`MoveRules::promotion_choice_for`]で判定し、成り規則を複製しない。
4c732088:crates/minase/src/search/alphabeta/see.rs:100:        let promotion_choice = rules.promotion_choice_for(
4c732088:crates/minase/src/search/alphabeta/see.rs:163:            rules.promotion_choice_for(
4c732088:crates/minase/src/search/alphabeta/see.rs:208:#[cfg(test)]
4c732088:crates/minase/src/search/alphabeta/see.rs:282:            let promotion_choice = rules.promotion_choice_for(
4c732088:crates/minase/src/search/alphabeta/see.rs:614:            rules.promotion_choice_for(
[終了値 0]
```

## 作業ツリー

```console
$ git status --short
```

出力は空で、追跡ファイルに変更はない。
