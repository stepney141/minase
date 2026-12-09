# 式と閾値を数値例で固定するテストの仕分け

本書は、[テストの方針の強制に向けた点検](../test-policy-enforcement-2026-12-04.md)の5節の全一覧である。
仕分けの基準は、どの式と係数を選んでも成り立つべき性質（契約）の検査を残し、棋力測定で選び直す式と係数（方策）の計算結果を固定する部分を外すことである。
対象は2026年12月4日時点の`master`、コミット`c6b1305d`である。
パスは、`T/`が`crates/minase/src/search/alphabeta/tests/`、`A/`が`crates/minase/src/search/alphabeta/`、`S/`が`crates/minase/src/search/`を指す。
テスト名の後の数字は、関数の開始行である。
「監査AB08」のような記号は、[2026年12月2日のテスト監査](../test-audit-2026-12-02.md)の候補番号である。
仕分けは、テストの本体を読んで静的に行った。変異（実装へ一時的に入れる誤り）を入れてテストを実行する確認はしていない。

## 記号と用語

テストの名前と表の右の欄に出る語を、先に説明する。

- **数表**は、入力と期待値の組を並べた数値例の表を指す。
- **TT**は置換表（探索の結果を覚えておく表）である。TTの値には、真の値の上界か下界かを示す種別が付く。**PV**は最善応手列を指す。
- **探索の窓**は探索する評価値の範囲であり、幅1の窓をゼロ幅の窓、全範囲の窓を全幅の窓と書く。fail-highは値が窓の上端以上になること、fail-lowは下端以下になることである。
- **減深**は、探索の深さを減らすことを指す。**LMR**（late move reductions）は後のほうの手を浅く読む減深、**LMP**（late move pruning）は後のほうの静かな手を省く枝刈り、**IIR**（internal iterative reductions）はTTに手の記録がない局面での減深、**SEE**（static exchange evaluation）は駒の取り合いの損得の見積もりである。null moveは、手番を渡して探索し、それでも値が高ければ打ち切る枝刈りである。
- **専用帯**は、千日手のような反復の裁定を表すために取ってある評価値の範囲である。
- 履歴の表の更新は、値が上限へ近づくほど増分を小さくする。テストの名前は、この更新をgravity（重力）と呼ぶ。
- **番兵**は、前の手がない場合のように通常の添字がないときに使う表の特別な要素や定数、またはテストが変化を観測するために置く目印の値を指す。
- テストの名前の`f4`、`f5`、`s7`、および`m5`は、探索の式を定めた完了済みの設計書の項目番号である。F4はLMRの減深量の式、F5はゼロ幅の窓でのTTによる打ち切りの条件（[枝刈りの式の設計書](../../plans/archived/search-pruning-forms.md)）、S7はnull moveの枝刈り（[探索の式の設計書](../../plans/archived/search-forms.md)）、M5は根でのLMRと履歴の更新（[履歴の形の設計書](../../plans/archived/history-forms.md)）を指す。`r1`と`r2`は、[規則書](../../rules/chu-shogi.md)が定める反復の規則のコードである。

## 丸ごと廃止する候補

次の37件は、現在選んだ式、重み、または深さや手数の境界を再現することだけを確かめている。

| ファイル | テスト |
|---|---|
| `T/pruning.rs`、21件 | `seek_mate_null_move_reduction_subtracts_half_of_total`:88、`razoring_margin_matches_numeric_examples`:96、`lmr_reduction_before_pruning_and_depth_match_numeric_examples`:192、`lmr_stat_score_adjustment_matches_numeric_examples_and_precedes_all_node_scaling`:215、`lmr_correction_adjustment_matches_numeric_examples`:238、`lmr_correction_adjustment_precedes_all_node_scaling`:245、`lmr_correction_adjusts_pv_and_cut_node_examples`:280、`continuation_history_pruning_formulas_match_boundaries`:481、`futility_value_matches_numeric_examples`:497、`see_margin_matches_numeric_examples`:554、`qsearch_see_floor_matches_numeric_examples`:565、`quiet_see_margin_matches_numeric_examples`:572、`capture_futility_value_matches_numeric_examples`:583、`seek_mate_check_adjusts_positive_lmr_reduction_by_one_quarter`:735、`seek_mate_check_and_no_tt_move_increment_have_distinct_depth_boundaries`:773、`seek_mate_adjusts_first_child_depth_before_no_tt_move_increment`:804、`seek_mate_check_adjustment_follows_all_node_term`:861、`lmr_research_depth_matches_f4_examples`:1004、`capture_futility_excludes_lmr_depth_eight`:1643、`reverse_futility_value_matches_numeric_examples`:2666、`null_move_condition_matches_s7_numeric_examples`:3146。`:804` は実探索を通るが、区別するのは数項の算術順で深さが0か1かである。 |
| `T/root.rs`、4件 | `initial_aspiration_delta_adds_constant_and_absolute_score_terms`:506、`initial_aspiration_delta_truncates_each_term_before_adding`:540、`completed_fail_high_sets_recovery_from_the_failure_count`:597、`increase_depth_reduction_uses_three_quarters_of_the_next_count`:608。最後の1件が固定しているのは、候補にしない思考時間の予算の式ではなく、窓の減深量の数列である。 |
| `A/correction.rs`、3件 | `correction_amount_rounds_toward_zero`:655、`correction_update_bonus_matches_numeric_examples`:664、`correction_table_update_multipliers_match_numeric_example`:865。`:655` は補正の換算式の具体値を試すが、負の端数で床への丸めと0の方向への丸めを区別する事例ではない。このテストを消しても、符号と範囲の契約の検査は別のテストに残す。 |
| `T/history_forms.rs`、3件 | `fail_low_history_updates_match_numeric_examples`:441、`eval_difference_history_updates_match_clamp_examples`:497、`refutation_penalty_requires_previous_node_move_count`:816。最後は4組の手数とTTの有無のどれを罰するかという方策の境界であり、履歴表の有界性ではない。 |
| `T/history.rs`、2件 | `history_bonus_and_malus_match_numeric_examples`:750、`quiet_history_malus_decays_before_each_update`:776。 |
| 各1件 | `T/late_move.rs`の`late_move_limits_follow_quadratic_depth_rule`:80、`T/negamax.rs`の`iir_preserves_depth_below_three`:209、`T/quiesce.rs`の`qsearch_entry_cutoff_score_blends_toward_beta`:11、`T/quiet_ordering.rs`の`quiet_ordering_value_matches_fixed_history_and_coefficient_examples`:362。 |

`T/pruning.rs`の`lmr_correction_adjustment_matches_numeric_examples`と`T/root.rs`の`initial_aspiration_delta_adds_constant_and_absolute_score_terms`は、数表のほかに符号の扱いを確かめている。
前者は負の補正量が正の減深量になること、後者は評価値の項が正負で同じ幅になることである。
数表を消すときは、この2つの符号の検査を、残すテストへ独立の検査として移す。
`T/history_forms.rs`の`refutation_penalty_requires_previous_node_move_count`は数値例ではなく、罰を与える条件の表である。
方策の適用条件なので候補に入れたが、ほかの36件より確信は低い。

## 数値の観測だけを外す候補

次の72件は、数値の観測と契約の検査が同じ関数に入っている。
右の欄は、数表を外した後も検出し続けるべき誤りと、外す部分である。
数表を外すときに、等号の検査を`is_some()`や「合法手だった」のような弱い検査へ置き換えてはならない。
ファイル名を省いた行は、直前の行と同じファイルのテストである。

| ファイル：行とテスト | 残す理由、外す部分 |
|---|---|
| `T/pruning.rs:71` `seek_mate_threshold_matches_numeric_examples` | 前反復がなければ詰み探索の印を立てない。深さごとの閾値表は外す。 |
| `:103` `seek_mate_limits_reverse_futility_to_depth_five` | 打ち切った場合のTTの扱いを残す。深さ5と6の定数と、加重した返却値は外す。TTの保証を`:2692`に集約してもよい。 |
| `:319` `search_uses_adjusted_lmr_depth_for_root_and_internal_moves` | 根と内部の一方にだけ補正が届かない誤りを、同一入力で補正を分けた対照で検出する。絶対深さの2と3を固定しない。 |
| `:425` `lmr_targets_capture_killer_and_late_tt_moves_with_fixed_coefficients` | 先頭手の扱いと対象手種の識別を残す。減深量655等は外す。 |
| `:514` `futility_pruning_value_includes_equality_but_excludes_depth_twelve` | 見積りがαを超える手をこの条件で切らないことを残す。深さ11と12の境界と、見積りの数表は外す。 |
| `:606` `lmr_reduction_matches_f4_examples` | 末尾の延長の制御、反復深さ未設定時に無制限に延長しないことを残す。F4の係数別の算術表は外す。 |
| `:925` `non_lmr_depth_matches_f4_examples` | 深さ0付近で減算が巻き戻らないことを残す。511と512、536と537で切り替わる数表は外す。 |
| `:1025` `lmr_history_and_alpha_eval_respect_eligibility` | 捕獲や専用帯では不適格な履歴・α評価項を使わない。絶対値655等は外す。 |
| `:1068` `lmr_table_has_the_same_effect_past_the_last_column`、`:1085` `lmr_large_move_indices_clamp_only_table_column` | 表の列だけを末尾に制限し、元の手番号と取り違えない。対数表の値1152などの再現は不要である。現行の既定値`LmrMoveCount=0`では手番号の項が0倍されて効かないので、係数を0以外にした側の検査を消すと、列の上限の誤りが隠れる（`S/params.rs:119`、監査AB08）。 |
| `:2692` `reverse_futility_returns_weighted_value_at_margin_after_storing_static_eval` | 静的評価だけを保存することと、返却値が打ち切り方向にあることを残す。テストの補助`expected_reverse_futility_value`（`:66`）のような、本番の実装と同じ形の期待式は使わない。 |
| `:2720` `reverse_futility_exclusions_search_children` | 王駒への利き、PVの窓、専用帯を別々の正負対照で残す。深さ18と19の境界と、正確な加重値を外す。 |
| `:2837` `reverse_futility_validates_tt_move_and_excludes_tt_pv` | 不合法なTTの手とPVの印で分岐を誤らない。加重返却値の再計算を外す。 |
| `:2906` `reverse_futility_requires_eval_at_least_beta_with_negative_margin` | 負の余裕でもβ未満をfail-highにしない。前提は「負である」で足り、`−20` は不要。 |
| `:2949` `reverse_futility_preserves_tt_cutoff_priority` | 十分な深さのTT値をそのまま返す経路と、浅いTTを使う経路を区別する。後者の値363は不要。 |
| `:3115` `null_move_reduction_matches_s7_numeric_examples` | 評価差が負のときに絶対値を取って減深を増やさないこと、尺度0で評価差が効かないことを残す。S7の減深表は外す。 |
| `:3159` `correction_can_prevent_reverse_futility_and_razoring` | 同じ補正前の評価値と窓で、実際の補正表の値が両手法の判断を反転させることと、TTに補正前の値を保つことを残す。固定の換算値±1を結果仕様にしない。 |
| `:3259` `reverse_futility_uses_shallow_tt_lower_bound_but_not_upper_bound` | 上界と下界を逆用しない。枝刈りの返却値の重みを固定しない。 |
| `:3387` `zero_window_tt_cutoff_matches_f5_examples` | 上界と下界の向き、深さ不足、専用帯の禁止を残す。ノード種別を切り替える特定深さの方策は分離する。 |
| `T/root.rs:94` `subsequent_root_move_stats_update_caps_weights_and_rounds_down` | 手ごとのeffort累積と、和が表現可能な大きな入力での安全性を残す。平均の重みの数表は外す。 |
| `:121` `best_move_change_count_includes_each_aspiration_retry_and_is_taken_once` | 読み直しの変更も数え、取り出しでクリアすることを残す。特定の窓の広げ方で総数5になることから分離する。 |
| `:180` `iteration_sets_seek_mate_from_previous_score_before_window_research` | 窓の平均でなく前反復の確定値を使い、欠測では解除する。境界の4590と4591を外す。 |
| `:553` `initial_aspiration_delta_uses_i64_for_largest_valid_products` | 有効な大入力で幅が反転・縮退しないことを残す。現在の式の厳密値60214を仕様にしない。 |
| `:563` `aspiration_growth_increases_small_deltas` | 最小の正の幅でも拡大が進み、再探索が止まらなくなる誤りを防ぐ。倍率150の3組の答えは外す。 |
| `:577` `fail_high_reduction_decreases_each_retry_and_fail_low_resets_the_count`、`:588` `fail_high_recovery_decays_at_iteration_start_and_is_preserved_without_fail_high` | それぞれ失敗種別でのリセット、反復を越す回復状態を残す。減少の刻みと数列は固定しない。 |
| `:614` `window_depth_combines_fail_high_recovery_and_increase_depth_reductions` | どちらの制限も使い、検索可能な最小深さを割らない。減算項を足した具体値は外す。 |
| `:718` `iteration_uses_signed_square_average_to_set_initial_window_width` | 値の大きさの項を無効にしたときと有効にしたときの区別を残す。実行ノード数で窓の再試行回数まで固定しない。 |
| `:776` `aspiration_fail_low_moves_both_edges_from_the_failed_score`、`:792` `aspiration_fail_high_keeps_the_larger_original_alpha` | 失敗側に窓が開き、不正な向きに戻らない。成長後の幅が75や300になることまでは確かめない。 |
| `:812` `aspiration_alternating_edge_scores_eventually_fall_inside_the_window`、`:839` `aspiration_large_delta_reaches_full_window_within_three_failures` | 交互の窓外れからも進捗し、必要なら全幅の窓に達する。正確に2回や3回、特定の最終半幅とは定めない。 |
| `:906` `iteration_applies_decayed_recovery_to_the_first_window_depth`、`:938` `completed_fail_high_keeps_iteration_depth_and_sets_recovery`、`:975` `fail_low_only_keeps_the_decayed_recovery` | 順に、持ち越しの適用、完了したfail-highからの設定、fail-lowだけのときに回復値を足さないこと、および反復深さとTTの深さの区別を残す。回復値の1と3そのものは外す。 |
| `:1015` `aspiration_researches_scores_equal_to_either_edge` | 等号を窓内完了と誤認しないこと、完了記録と深いTT下界を壊さないことを残す。その窓幅から出た再試行の全ノード内訳は外す。 |
| `T/capture_history.rs:251` `capture_history_negamax_updates_only_searched_captures` | 勝者、既探索の手、未探索の手それぞれの符号・不変を残し、1427と−1489は外す。 |
| `:674` `capture_history_gravity_stays_bounded_at_limit_extremes`、`:712` `capture_history_updates_from_moves_and_records_share_only_the_logical_key` | 前者は上下限・零更新、後者は2つの入口が同じ論理鍵を更新し他の鍵を壊さないことを残す。中間の重力計算値を正解にしない。 |
| `T/correction.rs:184` `correction_update_applies_one_observation_to_all_five_tables`、`:306` `continuation_correction_updates_shared_sentinel_element_in_context_order` | 前者は特定の1表への配り忘れ、後者は同じ番兵を複数文脈が参照したときの更新欠落を識別する。表ごとの倍率の帰結を並べない。 |
| `:330` `continuation_correction_missing_previous_move_uses_constant_and_skips_update`、`:381` `position_correction_is_shared_between_worker_searchers` | 前者は前手なしで文脈を読まない・更新しないこと、後者は共有表とワーカー固有表の区別を残す。303、123、133そのものは目的ではない。 |
| `:420` `correction_negamax_update_conditions`、`:547` `correction_negamax_score_boundaries_tt_cutoffs_and_interruption` | 前者は上界と下界の種別、捕獲、利きと更新方向、後者は専用帯、TTによる打ち切り、中断したときに更新しないことを残す。IIRの後にちょうど深さ2、通常側の更新後が265という前提を分ける。 |
| `T/history.rs:786` `searched_move_boundary_requires_no_alpha_improvement`、`:799` `quiet_history_gravity_numeric_examples` | 前者はαを上げた手を減点せず、実際のリスト容量を越えないこと、後者は正負両方向の飽和と有界性を残す。手数32の選定や中間の重力値を固定しない（`A/negamax.rs:48-56`）。 |
| `T/history_forms.rs:186` `continuation_and_quiet_history_updates_match_numeric_examples`、`:355` `negamax_and_root_record_stat_score_before_searching_each_move` | 前者は表への配分と深いplyで別セルを壊さないこと、後者は根・内部双方で番兵が対象手の履歴に応じて変わることを残す。更新表や8796は外す。 |
| `:398` `history_form_limits_and_stat_score_numeric_examples`、`:724` `fail_low_updates_recorded_capture_history` | 前者は後半の3表の範囲、後者は経路の記録と実際の着手が同じ捕獲履歴に効くことを残す。191と692、892は外す。 |
| `T/lazy_accumulators.rs:39` `lazy_accumulator_skips_tt_static_eval_when_stand_pat_cuts_off` | 異なるTT値で子の評価の由来を区別し、不要な累算器更新が0で局面も戻ることを残す。−441/−882は固定しない。 |
| `T/multipv.rs:113` `multipv_secondary_search_preserves_root_records_and_change_count` | 主変化で実際に学習し、副変化が上書きしないことを残す。更新前の実表と比較し、補正の番兵303を基準にしない。 |
| `T/negamax.rs:9` `child_cut_node_follows_the_search_kind_and_parent`、`:230` `iir_reduces_depth_when_tt_entry_has_no_move` | 前者はnull moveの探索、全幅の窓、ゼロ幅の窓での親子の受け渡し、後者はTTに項目があることと、その項目に手の記録があることの区別を残す。後順位の深さ定数と、3から2への数値は切り離す。 |
| `:670` `early_killer_cutoff_skips_losing_capture_only_in_eligible_nodes`、`:868` `lmr_search_move_researches_at_adjusted_depth`、`:923` `iir_respects_node_type_and_follow_pv` | 順に、TTの手や窓の優先、再探索の最終値とTTの上界と下界の種別、PVをたどる探索（follow-PV）とノード種別の保護を残す。要求深さの4と5、子深さの8と6と7、保存深さの2と3の固定は外す。 |
| `T/null_move.rs:137` `null_move_requires_beta_floor_material_and_non_null_predecessor`、`:169` `null_move_runs_at_depths_one_and_two_and_respects_nmp_min_ply` | 裸玉、直前null、検証中の再帰抑止を残す。−961や、浅い特定深さで必ず成功するとの主張を分ける。 |
| `T/quiesce.rs:19` `qsearch_post_search_score_blends_only_strict_fail_highs`、`:519` `quiescence_tt_cutoff_requires_a_zero_window`、`:937` `quiescence_post_search_fail_high_blends_return_and_stored_value` | 順にfail-highでない値の保存、窓によるTT即時返却の区別、実際の返却値と保存下界・手の一致を残す。462、441、235へのブレンドは固定しない。 |
| `T/quiet_ordering.rs:274` `check_bonus_requires_a_check_whose_see_is_not_below_the_margin` | 安全な王手、明らかに損な王手、獅子の規則で交換不明な手の区別を残す。テストの中にある`pawn_value() * 75 / 208`の再計算を外す。 |
| `T/repetition_band.rs:455` `r1_repetition_band_normalizes_initial_and_moved_aspiration_edges`、`:480` `r1_repetition_band_scores_do_not_update_correction_history` | 専用帯に達した端の無限化と、専用帯では表を更新しないことを残す。反対側の端の具体値と、更新前のセルが26という確認は不要である。 |
| `T/time.rs:989` `auxiliary_worker_counts_only_the_iterations_it_starts` | 報告した反復と実際に読んだ窓の区別を残す。最後にTTの深さが3であるというassertは、ワーカーが深さを飛ばす周期と窓の減深の規則を合成した結果であり、時間予算の数値例ではない。 |
| `T/tt.rs:796` `zero_window_tt_cutoff_checks_child_from_depth_seven` | 子の方向不一致での棄却、専用帯の扱い、局面復元を残す。開始深さの6と7そのものと分ける。 |
| `T/tuning.rs:21` `tuning_parameters_in_isolated_process` | 「調整オプションを有効にしたビルドのシナリオ」節の表のとおり、係数表の検査と隔離を残し、式の数表だけを外す。 |
| `A/correction.rs:708` `correction_gravity_matches_numeric_examples_and_limits` | 飽和、両手番の分離、同じ下位鍵の読戻しを残す。途中の26、1007等を方策の正解にしない。 |
| `:788` `correction_weighted_sum_matches_numeric_example`、`:821` `continuation_correction_weighted_sum_matches_numeric_example` | 前者は黒・白のnon-pawn項を別々に落とす変異、後者は文脈ありと前手なしを混同する変異を引き続き検出する。全項を足した260624、26076、303の固定とは別である（監査AC18）。 |

## 判断が分かれる候補

次の3件は、廃止するか残すかで読み方が分かれる。

| ファイル：行とテスト | 論点 |
|---|---|
| `T/pruning.rs:2615` `reverse_futility_margin_matches_numeric_examples` | 末尾に、途中の積が`i32`を超える例がある。その例は歩兵の価値に1,000,000を与えているが、本番の呼び出しは歩兵の価値として固定の100を渡すので（`crates/minase/src/search/alphabeta/negamax.rs`、`crates/minase/src/eval/piece_values.rs`）、本番からは渡らない入力である。この例を理由に残す必要はなく、丸ごと廃止の候補に加えてよい。 |
| `T/root.rs:517` `initial_aspiration_delta_worker_term_repeats_every_eight_workers` | 探索の窓の初期の半幅のうち、ワーカーの番号で決まる項を確かめる。この項は調整しない固定の項だとADRが定めており（[aspiration windowのADR](../../adr/center-aspiration-windows-on-the-best-move-average-and-move-both-edges-on-failure.md)）、1スレッドのbenchでは観測できない。ADRが有効な間は残す側に置く。 |
| `T/team.rs:225` `auxiliary_depth_sequences_follow_the_worker_period_and_include_the_limit` | 補助のワーカーが読む反復深さの列を確かめる。特定の周期は探索を多様にするための方策だが、ワーカーごとの到達深さと上限を守る唯一の直接の検査になり得る（[深さを飛ばすADR](../../adr/diversify-lazy-smp-workers-by-skipping-depths.md)）。現行のまま残し、周期そのものを変える設計のときに、昇順、上限への到達、および異なる深さを読む性質の検査へ切り替える。 |

途中の積が`i32`を超える入力が本番の範囲にある式は、別にある。
late move pruning（後のほうの静かな手を省く枝刈り）の上限の式は、調整オプションの範囲の端（深さ64、`LmpSlope=3600`、非改善の倍率150）で、除算の前の積が2,211,840,000になる。
実装は積を64ビットの整数で計算している（`crates/minase/src/search/alphabeta/pruning.rs`の`late_move_limit`）。
丸ごと廃止の候補にある`late_move_limits_follow_quadratic_depth_rule`は別の係数を使っているので、積を32ビットで計算する変異を検出しない。
この式には、範囲の端の入力でも桁あふれせずに上限が正の値になることを確かめる検査を、契約の検査として足す必要がある。

## 調整オプションを有効にしたビルドのシナリオ

`T/tuning.rs`の`tuning_parameters_in_isolated_process`は、フィーチャ`tuning`のビルドで、子プロセスを起動して27個のシナリオを1つずつ走らせる。
シナリオは`#[test]`とは別の単位であり、1つのシナリオが複数の関数を呼ぶ場合も、2つのシナリオが同じ関数を呼ぶ場合もある。
`parameters`のシナリオは、104個の係数の読み出し、範囲の両端と範囲外、原状への復帰、および未知の名前の拒否を扱う。
表の`pruning::名前`のような表記は、`T/`の下の同じ名前のファイル（この例では`T/pruning.rs`）にある関数を指し、後の数字は関数の開始行である。

| シナリオ（同じ判断をするものは併記） | 残す内容と対象の関数 |
|---|---|
| `lmr table`、`lmr table with unit divisor` | 一部を残す。`T/tuning.rs:369-387` のセルの数表は外す。ただし `parameters` で `lmr_base` を直接呼んでも実際の表の初期化は検証できない。別プロセスで最初の除数を変えると、非ゼロセルに反映することを残す（監査AB09）。 |
| `lmr max reduction` | 一部を残す。対象は`pruning::lmr_max_reduction_parameter_sets_cap`:1112である。設定した上限は働き、延長と取り違えない。個々の減深値と二つの余裕値が相殺される数値例は外す。 |
| `m5 root history`、`m5 root lmr` | すべて残す。対象は`root::root_history_updates_best_and_only_searched_non_improving_quiets`:1236と`root_lmr_research_records_only_the_final_score`:1339である。更新先、未探索の手を更新しないこと、および途中の値を確定値として保存しないことを守る。 |
| `parameters` | 一部を残す。`Tune_`で始まる調整オプションの全件について、名前、範囲、反映、および復帰を残す。順序係数では手の順位、補正では独立に動かした表が効くことを観測し、重み×1024の再計算自体は外す。`capture_history::capture_decay_probe`:665 はこの観測の補助である（`T/tuning.rs:389-450,646-659,980-1123`）。 |
| `time instability integration` | すべて残す。対象は`time::instability_scaling_starts_an_iteration_that_the_base_soft_rejects`:549、`best_move_effort_scaling_ignores_shared_auxiliary_nodes`:806、および`single_root_move_scaling_stops_at_500_millis_boundary`:877である。時間の制限を与えたときに探索が止まる条件の契約を守る。 |
| `disabled capture history`、`carried history ordering`、`disabled history decay`、`disabled capture history decay` | すべて残す。対象は`captures::zero_capture_scale_preserves_reference_order`:273、`history::history_carry_orders_quiets_with_a_fresh_transposition_table`:336、`zero_decay_clears_history_between_searches`:433、および`capture_history::zero_decay_clears_capture_history_between_searches`:653である。尺度0、残存率0%、表を持ち越す相手の識別であり、既定係数の優劣ではない。 |
| `lmp base`、`lmp slope`、`lmp non improving` | 一部を残す。対象は`tuning::late_move_parameter_changes_search`:1210と`late_move::late_move_non_improving_parameter_scales_limit`:103である。設定した項が実際の上限に効くことは残す。1887と1888、136と137、および5、6、7ノードという数値を恒久仕様にしない。 |
| `lmp zero limit` | すべて残す。対象は`late_move::check_late_move_protected_moves`:326、`late_move_pruning_searches_safe_quiets_after_losing_tt_move`:443、および`T/tuning.rs:299-308`の「上限0でも最初の安全な手を読む」検査である。`quiet_board` と `search_quiet_board` は入力と観測の補助である。 |
| `r2 lmp zero limit`、`r2 lmp small limit`、`r2 lmp large limit`、`r2 forbidden lmr` | すべて残す。対象は`repetition_prohibition::articles_31_r2_and_23_forbidden_tt_killer_and_quiet_moves_do_not_consume_ranks_or_nodes`:437と`forbidden_move_does_not_reduce_the_first_allowed_search`:604である。異なる許容値でも、反復の規則で禁じられた手が順位と枠を消費しないことを守る。 |
| `reverse futility margin`、`razoring depth margin`、`null move eval scale`、`disabled null move eval scale` | `razoring depth margin`はすべて残し、ほかの3つは一部を残す。対象は`T/tuning.rs:1127,1161,1183,1197` の `reverse_futility_parameter_changes_search`、`razoring_parameter_changes_search`、`null_move_eval_scale_changes_reduction`、および`zero_null_move_eval_scale_matches_base_reduction`である。係数を実際に読んでいること、尺度0では評価差の極値にも依存しないことを残し、加重平均と減深表は外す。 |
| `fixed shallow pruning behavior` | 対象は`T/tuning.rs:325-345`である。すべて残すのは、`history::quiet_history_negamax_updates_only_searched_quiets`、`late_move::late_move_pruning_applies_at_depth_four_and_follow_pv_nodes`（所定の数表ではなく、全深さとPVへの適用を示す例として残す）、`late_move_pruning_does_not_apply_when_alpha_or_beta_is_in_reserved_band`、`late_move_pruning_does_not_apply_while_royal_is_attacked`、`late_move_pruning_preserves_protected_moves_and_quiet_allowance`、`late_move_pruning_searches_exactly_the_first_counted_quiets_up_to_limit`、`pruning::futility_protects_quiet_checks_before_late_move_limit`、`see_pruning_applies_without_depth_or_zero_window_limits`、`quiet_see_pruning_searches_follow_pv_move`、`see_pruning_searches_promoting_quiet_check`、`see_pruning_searches_rule_dependent_capture`、および`repetition_band::r1_repetition_band_windows_disable_see_pruning`である。一部を残すのは、`late_move::late_move_pruning_uses_improving_updated_after_null_move`（式を再計算した期待ノード数を除く）、`pruning::null_move_reduction_uses_corrected_static_eval_not_tt_value`（評価源の対照を残す）、および`null_move::verification_starts_at_depth_threshold_and_returns_original_null_score`（検証の返却、復元、および計数を残し、境界の15と16自体を外す）である。最後の1件は、フィーチャ`search-stats`も有効にして実行する必要がある。 |
| `fixed correction behavior` | 対象は`T/tuning.rs:347-360`である。すべて残すのは、`correction::quiescence_stand_pat_beta_cutoff_uses_corrected_static_eval`、`quiescence_stand_pat_clamps_at_evaluation_limit`、`quiescence_max_ply_returns_uncorrected_static_eval`、`quiescence_tt_stores_uncorrected_static_eval`、`correction_changes_futility_estimate`、`improving::improving_uses_corrected_evaluations`、`root_and_full_window_nodes_store_corrected_evaluation`、`negamax::negamax_uses_tt_static_evaluation_before_current_correction`、`negamax_evaluates_when_tt_static_evaluation_is_absent`、および`root::root_uses_tt_static_evaluation_before_current_correction`である。一部を残すのは `quiesce::quiescence_stand_pat_cutoff_blends_return_but_stores_unadjusted_static_eval`:723であり、`stand_pat−583` は外し、補正前の値だけがTTに保存されることは残す。 |
| `fixed history and capture pruning`、`quiet SEE recheck` | すべて残す。対象は`history_forms::fail_low_and_eval_difference_update_recorded_histories`:633、`pruning::see_pruning_searches_first_capture_without_false_mate`:1709、および`quiet_check_rechecks_see_when_the_second_threshold_is_higher`:2242である。更新される表、安全な最初の手、2回目の閾値の方が厳しい場合の再判定を守る。 |

## 時間管理の倍率の式

時間管理のテストのうち、思考時間を増減する倍率の式を数値例で固定しているものを次に挙げる。
倍率は、評価値の下落、最善手の安定性、最善手の変化回数、最善手のノード占有率、および相手との残り時間の差から求める。倍率の式の係数は、SPSA（自己対局による係数の自動調整）で調整している。
残り時間、加算、および秒読みから予算と上限を決める式のテスト（`S/budget/tests.rs`の`tuning_default_clock_budget_matches_numeric_examples`など）は、誤ると時間切れになるので、ここには挙げない。
この節の仕分けは、上の節とは別の機会に、点検をまとめたAIエージェントと、設計書をレビューした別のAIエージェントがテストの本体を読んで行った。
倍率の結果を呼び出し側で観測しているテストがほかにもあり得るので、[設計書](../../plans/archived/test-policy-enforcement.md)のフェーズ0（着手後の最初の測定）で、倍率の関数の呼び出し元をたどって一覧を確定する。
この節の9件は、上の37件と72件に含まれない。

| ファイル：行とテスト | 残す内容、外す部分 |
|---|---|
| `T/time.rs:207` `falling_eval_factor_uses_one_truncating_division_and_fixed_bounds` | `i32::MIN`と`i32::MAX`を与えても範囲に収まることを残す。1090、1728、576などの数値例は外す。 |
| `T/time.rs:243` `best_move_stability_factor_uses_fixed_bounds_and_floor_division` | 丸ごと廃止の候補である。629、700、1544、1655は、直線と範囲の選定値である。 |
| `T/time.rs:269` `best_move_instability_factor_divides_by_workers_and_rounds_down` | 丸ごと廃止の候補である。ワーカー数で割ることも倍率の式の形の一部であり、4420と3306の数値例でしか観測していない。 |
| `T/time.rs:282` `best_move_change_accumulator_decays_before_adding_completed_changes` | 丸ごと廃止の候補である。半減と加算の順序は方策であり、2500、2750、1875、1937で固定している。 |
| `T/time.rs:300` `best_move_effort_ratio_scales_nodes_and_uses_one_for_zero_total` | 全ノード数が0のときに0で割らないことを残す。37,500は外す。 |
| `T/time.rs:308` `best_move_effort_factor_uses_fixed_bounds_and_truncates_toward_zero` | 丸ごと廃止の候補である。固定の範囲と丸め方は、倍率の式の選定値である。 |
| `S/budget/tests.rs:254` `time_advantage_factor_uses_remaining_time_difference_and_floor_division` | 相手の残り時間が多くないときに倍率が変わらないことを残す。663と500は外す。 |
| `T/time.rs:482` `falling_eval_ring_uses_previous_score_then_the_value_from_four_iterations_ago` | 前の探索の評価値で始め、4反復前の値を再び参照する状態の遷移を残す。倍率の列`[1030, 1020, …, 960]`と、欠測のときの1728は外す。履歴だけが異なる入力の対で確かめる。 |
| `S/budget/tests.rs:187` `depth_and_node_limited_clocks_apply_time_advantage` | 深さやノード数の制限を併用しても、相手との残り時間の差による倍率が働き、予算と上限の関係を壊さないことを残す。相手の残り時間が多い場合の55 msと110 msは外す。相手の残り時間だけが異なる予算の対で確かめる。 |

次の4件は、倍率の積を時間へ換算する段にあり、契約を確かめているので残す。
`T/time.rs:359`の`scaled_soft_time_handles_multiple_and_saturating_factors`は、積があふれても上限に収まることを確かめている。
`T/time.rs:383`の`ponder_bonus_adds_one_quarter_with_floor_and_hard_cap`は、先読みの後の加算が上限を超えないことを確かめている。4分の1という加算の割合も含めて、テストをそのまま残す。
`T/time.rs:459`の`single_root_move_caps_scaled_soft_time_after_factor_product`が確かめる500 msは、根の候補が1手のときの思考時間の上限であり、ADRが定めている（[思考時間を探索の不安定さで増減するADR](../../adr/scale-the-soft-limit-by-search-instability-and-keep-the-stable-best-move-rule.md)）。
`T/time.rs:426`の`increase_depth_uses_half_of_unclamped_scaled_time_without_rounding`が確かめる50%は、反復の深さを増やすかどうかの判断の境界であり、同じくADRが定めている（[fail highの後の減深のADR](../../adr/reduce-aspiration-depth-after-fail-highs-and-late-iterations.md)）。
