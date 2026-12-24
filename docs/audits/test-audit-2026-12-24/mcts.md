# モンテカルロ木探索（MCTS）とニューラルネットワークの推論の候補と欠落（テストの棚卸し監査、2026年12月24日）

[テストの棚卸し監査（2026年12月24日）](../test-audit-2026-12-24.md)のうち、モンテカルロ木探索（MCTS）とニューラルネットワークの推論の範囲について、候補ごとの処置と、テストがない振る舞いの一覧を収める。
監査はこの範囲を次の2つに分けて行った。
テスト数は、Rustではソース上の`#[test]`の数、Pythonでは`def test_`の数であり、「前」は基準コミット`b13bf8f5`、「後」は適用後の値である。

| 記号 | 範囲 | テスト数（前→後） |
|---|---|---:|
| MC1 | モンテカルロ木探索（MCTS）のdriverとengine | 111→113 |
| MC2 | MCTSの残り（全体のテスト、木、手の統計、プロファイル）と、ニューラルネットワークの推論（crates/minase/src/nn/） | 127→129 |

## 候補と処置

次の表は、両分析者が挙げた候補と、反証と裁定を経て実際に行った処置である。
「候補」の列のAとBは分析者Aと分析者Bを表し、番号は各分析者の報告の番号である。
両分析者が同じテストを挙げた候補は1行にまとめた。
分析者Bの報告が遅れて届いた範囲では2回に分けて適用したので、同じテストが複数の行に現れることがある。
「分析者の区分」は報告の時点の区分であり、「処置」が最終の結果である。
処置の「適用」は候補全体を適用したこと、「一部適用」はテストのコードだけで完結する部分を適用して残りを残件または見送りとしたこと、「見送り」は前提が成り立たないか両分析者の間で合意に至らなかったために適用しなかったこと、「残件」は本番コードまたは担当外のファイルの変更が要るために適用しなかったことを表す。
`SPEC_UNCLEAR`は、規範文書から期待値を確定できないので元のテストを残したことを表す。
「対象」の列のテスト名は、基準コミットでの名前か、適用後の名前である。
適用後の差分のレビューで行った修正は、この表には含めていない。

| 候補 | 分析者の区分 | 対象 | 処置 |
|---|---|---|---|
| A MC1-01 | 補強または書き直し | `crates/minase/src/search/mcts/driver/tests.rs`の`article_22_grace_precedes_mate_and_its_consumption_precedes_capture_search` | 適用 |
| A MC1-02 | 補強または書き直し | `crates/minase/src/search/mcts/driver/tests.rs`の`article_23_31_all_forbidden_replies_are_an_exact_stalemate_in_the_mate_band`、`article_32_e1_e2_alter_only_their_own_endgame_adjudication`、`article_21_1_5_royal_capture_handles_the_prince_and_both_steps_of_a_lion_move`ほか5件 | 適用 |
| A MC1-03 | 補強または書き直し | `crates/minase/src/search/mcts/driver/tests.rs`の`article_31_exact_r1_wins_losses_and_draws_precede_the_cycle_approximation`、`article_21_3_exact_repetition_can_rescue_mate_but_a_fresh_position_cannot`、`article_21_3_31_exact_repetition_can_rescue_mate_but_a_fresh_position_cannot`ほか2件 | 適用 |
| A MC1-04／B MC1-01 | 補強または書き直し | `crates/minase/src/search/mcts/driver/tests.rs`の`royal_capture_in_one_precedes_a_repetition_loss`、`r1_uses_the_nearest_occurrence_in_history`、`repetition_loss_at_the_root_uses_its_own_score_band_only_when_exact`、`crates/minase/src/search/mcts/engine/tests.rs`の`ambiguous_lion_reuse_matches_a_fresh_repetition_win` | 適用 |
| A MC1-05 | 補強または書き直し | `crates/minase/src/search/mcts/driver/tests.rs`の`score_uses_best_q_root_value_and_probability_clamps` | 適用 |
| A MC1-06 | 補強または書き直し | `crates/minase/src/search/mcts/engine/tests.rs`の`node_limit_completes_full_budget_when_all_branches_hit_approximate_repetition` | 適用 |
| A MC1-07（バックエンド） | 補強または書き直し | `crates/minase/src/search/mcts/engine/tests.rs`の`backend_option_maps_to_the_selected_execution_provider` | 適用 |
| A MC1-08 | 補強または書き直し | `crates/minase/src/search/mcts/engine/tests.rs`の`changed_inference_options_require_preparation_again_but_identical_values_do_not` | 適用 |
| A MC1-09／B MC1-03 | 補強または書き直し | `crates/minase/src/search/mcts/engine/tests.rs`の`cache_default_uses_only_nonempty_xdg_cache_home` | 残件 |
| A MC1-10 | 補強または書き直し | `crates/minase/src/search/mcts/engine/tests.rs`の`sent_collection_counts_only_time_caps_beyond_the_node_limit` | 適用 |
| B MC1-02 | 補強または書き直し | `crates/minase/src/search/mcts/driver/tests.rs`の`probability_to_score_clamps_extreme_scales_within_normal_evaluation_band`、`score_clamps_extreme_scales_within_normal_evaluation_band` | 適用 |
| B MC1-04 | 補強または書き直し | `crates/minase/src/search/mcts/engine/tests.rs`の`mcts_options_are_bounded_and_prepare_does_not_allocate_a_transposition_table` | 適用 |
| A MC1-07（方策温度）／B MC1-05 | 補強または書き直し、統合 | `crates/minase/src/search/mcts/engine/tests.rs`の`policy_temperature_bounds_and_rejection_preserve_configuration`、`configured_policy_temperature_controls_fixed_logit_ratios` | 適用 |
| B MC2-01／A MC2-13 | 削除、統合 | `crates/minase/src/nn/hash_evaluator/tests.rs`の`initial_value_and_logits_follow_independent_fnv_calculation` | 適用 |
| A MC2-01 | 補強または書き直し | `crates/minase/src/search/mcts/tree/tests/multipv.rs`の`multipv_ranks_approximate_repetition_edges_as_unproven_and_clamps_scores` | 適用 |
| A MC2-02 | 補強または書き直し | `crates/minase/src/search/mcts/tests.rs`の`puct_uses_root_init_and_base` | 適用 |
| B MC2-02／A MC2-03 | 補強または書き直し | `crates/minase/src/search/mcts/tests.rs`の`puct_and_best_move_keep_approximate_repetition_children_in_unproven_competition` | 適用 |
| B MC2-03／A MC2-14 | 統合 | `crates/minase/src/search/mcts/tests.rs`の`an_approximate_reply_keeps_parent_unproven_even_when_all_other_replies_lose`、`crates/minase/src/search/mcts/tree/tests.rs`の`approximate_child_prevents_proving_parent_loss_and_allows_sibling_exact_win` | 適用 |
| B MC2-04 | 補強または書き直し | `crates/minase/src/search/mcts/tree/tests.rs`の`rejects_condition10_proof_distance` | 適用 |
| A MC2-04 | 補強または書き直し | `crates/minase/src/search/mcts/tests.rs`の`gumbel_action_temperature_only_changes_the_final_choice`、`completed_q_uses_policy_weighted_mix_and_single_precision_scale` | 適用 |
| A MC2-05 | 補強または書き直し | `crates/minase/src/search/mcts/tests.rs`の`invalid_configuration_and_child_requests_do_not_mutate_the_tree` | 適用 |
| A MC2-06 | 補強または書き直し | `crates/minase/src/search/mcts/tree/tests.rs`の`rejects_condition6_invalid_endpoint`、`rejects_condition6_duplicate_paths`、`rejects_condition6_mixed_selection_rules` | 残件 |
| A MC2-07 | 補強または書き直し | `crates/minase/src/search/mcts/move_stats/tests.rs`の`ranked_edges_follow_proofs_visits_q_logits_and_stable_ties` | 適用 |
| A MC2-08 | 補強または書き直し | `crates/minase/src/nn/evaluator.rs`の`default_evaluate_encoded_rejects_wrong_lengths_and_accepts_complete_rows`、`default_evaluate_encoded_rejects_wrong_lengths_and_keeps_query_and_move_order` | 適用 |
| A MC2-09 | 補強または書き直し | `crates/minase/src/nn/onnx.rs`の`model_signature_requires_uint8_input_fp16_policy_fp32_value_and_dynamic_batches` | 適用 |
| A MC2-10 | 補強または書き直し | `crates/minase/src/nn/onnx.rs`の`batch_duplicates_share_one_row_and_preserve_request_order`、`distinct_inputs_get_separate_rows_despite_batch_duplicates` | 適用 |
| A MC2-11 | 補強または書き直し | `crates/minase/src/nn/policy.rs`の`softmax_normalizes_and_is_invariant_under_constant_shifts` | 適用 |
| A MC2-12 | 補強または書き直し | `crates/minase/src/nn/encoding.rs`の`white_inputs_match_rotation_with_colors_swapped_in_random_games`、`crates/minase/src/nn/policy.rs`の`labels_round_trip_and_are_rotation_invariant_in_random_games` | 見送り |

## テストがない振る舞い

次の表は、規範文書に定めがあるのに、対応するテストが見つからなかった振る舞いである。
両分析者がソースと規範文書を静的に突き合わせて挙げたものであり、今回の作業ではテストを追加していない。
同じ範囲で両分析者が同じ振る舞いを挙げた項目は1行にまとめ、指摘者を「A、B」とした。
「根拠の場所」の行番号は基準コミット`b13bf8f5`のものである。
「置く層」は、[minaseのテストの手引き](../../guides/testing-minase-rules.md)の「検証の層」の番号であり、分析者が示した場合だけ記した。

| 番号 | 範囲 | テストがない振る舞い | 根拠の場所 | 置く層 | 指摘者 |
| --- | --- | --- | --- | --- | --- |
| MC-G01 | MC1 | 取り消した依頼と同じ経路を再選択した後の、古い依頼による評価・取消しの拒否。新しい依頼の待機状態、仮想損失、訪問数を壊さないことを`Driver`で検査する。 | `driver.rs:56-60,220-228,256-262` | 層1 | A |
| MC-G02 | MC1 | 時間の再見積もりで送信幅を縮めるとき、残した行（`row < size`）と削った行（`row >= size`）に対応するバッチ内の重複経路を分け、残した側は反映し削った側だけ取り消すこと。通常の幅縮小と重複の検査はあるが（`engine/tests.rs:1161`は重複のない4葉のみ）、両者が同時に起きた場合の反映と取消しの振り分けを検査していない。 | `engine/batch.rs:295-323`、`docs/plans/archived/mcts-search-gpu-speedup.md:111-113,143`、`crates/minase/src/search/mcts/engine/batch.rs:300-326`、`docs/adr/search-mcts-games-by-puct-with-a-collection-side-nn-cache-and-overlapped-inference.md` | 層1 | A、B |
| MC-G03 | MC1 | 同じ候補数で候補集合だけが異なる場合の部分木の再利用拒否。`engine/tests.rs:975`の候補変更は`pop()`による件数変更なので、集合照合を省いても通る。候補数は同じで中身が異なる候補集合を用い、持ち越しが0になることを確認する。 | `driver.rs:386-393`、`docs/plans/archived/alphazero-mcts.md:270` | 層1 | A |
| MC-G04 | MC1 | 再利用した部分木の下に残る深さ上限の葉を再分類しないこと。`Unexpanded`の葉を含む部分木を付け替え、根に近づいてもニューラルネットワーク（NN）への再問い合わせや王駒捕獲の再分類をしないことを確認する。 | `driver.rs:335-340`、`docs/plans/archived/mcts-repetition-approximation.md:139-141` | 層1 | A |
| MC-G05 | MC1 | 診断用の推論のバッチ内で、複数の異なる行を正しい子へ逆伝播すること。`Searcher::evaluate`の行順は検査済みだが、`Batch::backup`について、異なる勝率と方策を持つ複数行と重複行が混在する例がない。そのような混在例を用いて、各辺のQと子の方策を照合する。 | `engine/batch.rs:354-379`、`docs/plans/archived/mcts-search-gpu-speedup.md:113` | 層1 | A |
| MC-G06 | MC1 | 温度適用による有限値の桁あふれを部分反映前に拒否すること。温度0.1で除算して初めて非有限になるlogitをバッチ後半に置き、型付きエラーが返ること、先行行が反映されないこと、および未完了の選択が解消されることを確認する。また、方策温度`T < 1.0`（USIオプション`PolicyTemperature`が`10〜99`）のときに有限の生logitが`logit / temperature`の除算による桁あふれで非有限になった場合の拒否と経路取消しについて、新規推論反映時（`batch.rs:342-349`）とNN出力キャッシュ命中時（`batch.rs:191-198`）の双方を含む。 | `engine/batch.rs:341-350`、`docs/guides/testing-minase-rules.md`「方策の式と係数を数値例で固定しない」、`engine.rs:20-22`、`batch.rs:195-198,342-349`、`docs/adr/divide-mcts-policy-logits-by-a-temperature-of-1-4.md` | 層1 | A、B |
| MC-G07 | MC1 | `Driver::score`における未評価の根と不正な尺度に対するエラー判定。`TreeError::NotEvaluated`と`Error::InvalidScale`を区別する。`Engine::start`の尺度検査では、公開された`Driver::score`の検査漏れを検出できない。 | `driver.rs:312-327` | 層1 | A |
| MC-G08 | MC1 | `Driver::new`への不正な対局用尺度の入力拒否。非正値・非有限値の拒否を、`Engine`の事前検査を通さず確認する。 | `driver.rs:36-51,106-121` | 層1 | A |
| MC-G09 | MC1 | 誤った推論結果を渡した後、同じ未完了の子の依頼を有効な結果で再試行できること。`driver/tests.rs:1218`は根の不正評価後の取消しと子の取消しを検証しているが、不正評価後の子の再試行は検証していない。 | `driver.rs:220-228`、`tree.rs:635-645` | 層1 | A |
| MC-G10 | MC1 | 有限制限（`nodes`や持ち時間つきの先読み）の探索が木容量の上限（`SearchEnd::Capacity`）に達し、送信済みバッチの回収完了までに外部停止（`stop`）も要求されたときに`StopReason::NodeLimit`ではなく`StopReason::ExternalStop`を返す分岐。 | `crates/minase/src/search/mcts/engine.rs:765` | 層1 | B |
| MC-G11 | MC1 | 公開型`Driver`の`Driver::new`、`Driver::score`、および`Driver::reuse`に非正または非有限の`cp_per_logit`を渡したときに`Err(Error::InvalidScale)`を返すこと、未評価または評価待ちの根に対する`Driver::score`が`Err(Error::Tree(TreeError::NotEvaluated))`を返すこと、および`root_pending == true`のときに`Driver::reuse`が`Ok(false)`を返す挙動。`engine/tests.rs:2003`は`Engine::prepare_driver`冒頭の検査で止まるため`Driver`自身の検査を通らない。 | `crates/minase/src/search/mcts/driver.rs:101-106,297-318,326-340` | 層1 | B |
| MC-G12 | MC1 | 推論入力バッファの容量不足（`NnError::EncodedInputLength`）が`SearchLoop`の収集時の符号化で起きたとき、送信済みバッチと未送信バッチの双方を取り消して`assert_finished`を満たしつつエラーを返す経路。 | `crates/minase/src/search/mcts/engine.rs:20-22,967-972`、`crates/minase/src/search/mcts/engine/batch.rs:265-285` | 層1 | B |
| MC-G13 | MC1 | 公開エラー型`mcts::Error::Tree`の`std::error::Error::source`が内包する`TreeError`を返すエラー連鎖。現状`driver/tests.rs:2006`は`Error::Replay`の`source`のみを検証している。 | `crates/minase/src/search/mcts/error.rs:64-70`、`docs/lessons/typed-errors-over-strings.md` | 層1 | B |
| MC-G14 | MC2 | 利用中の根を誤って再評価しないこと。`crates/minase/src/search/mcts/tree.rs:631-644,658`は再評価を未完了の選択がない展開済みの根に限る。根の直下および孫に未完了の選択を作り、異なるlogitによる再評価が拒否され、選択を元の結果で完了できることを確かめる。 | `crates/minase/src/search/mcts/tree.rs:631-644,658` | 層1 | A |
| MC-G15 | MC2 | PUCTの全係数の入力検査。`crates/minase/src/search/mcts/tests.rs:1135-1142`は根のbaseが0の例だけ。根と内部それぞれのbaseの非正値、initとFPUの負値、および各係数の非有限値を、他の係数が正常な状態で検査する。`PuctConfig`の全6係数の境界と非有限値に対する`TreeError::InvalidPuctConfig`検査であり、`c_init`、`c_init_root`、`c_fpu`、`c_fpu_root`の負値や非有限値、および内部節点の`c_base <= 0.0`に対する検査漏れを含む。 | `crates/minase/src/search/mcts/puct.rs:41-52`、`crates/minase/src/search/mcts/tree.rs:510-515`、`crates/minase/src/search/mcts/tests.rs:1135-1142`、`crates/minase/src/search/mcts/tests.rs:1165-1172`、`crates/minase/src/search/mcts/tree.rs:510-513` | 層1 | A、B |
| MC-G16 | MC2 | 証明距離を足した深さの許容境界。深さが正で、深さと距離の和がちょうど`MAX_PLY`になるときの受理と、1超過するときの拒否を同じ小さな木で確かめる。現行のテストにある根での距離超過と深さ上限の葉での超過だけでは、和の境界の検証が不足している。 | `crates/minase/src/search/mcts/tree.rs:604-605`、`crates/minase/src/search/mcts/tree/validate.rs:179-190,275-278` | 層1 | A |
| MC-G17 | MC2 | 推論結果の実行時の出力名と形状の違反（`MissingOutput`・`OutputShape`）。事前に`PackedOutputs`を作るテストはこの判定を通らない。実行時の形状の判定は層1、ORTからの取得経路は環境を明示した結合検査に置く。 | `crates/minase/src/nn/onnx.rs:447-462,568-578`、`crates/minase/src/nn/error.rs`の`MissingOutput`と`OutputShape` | 層1、結合検査 | A |
| MC-G18 | MC2 | ONNXのバッチ上限と事前符号化の併用禁止。上限ちょうど、上限超過、および空の依頼の各場合と、出力キャッシュ有効時の`EncodedInputWithOutputCache`を、ランタイムから切り離せる入力判定で検証する。 | `crates/minase/src/nn/onnx.rs:164-171,342-357,533-549` | 層1 | A |
| MC-G19 | MC2 | Gumbelの未評価・辺なし・雑音数不一致の公開エラー。`action`、`completed_qvalues`、`policy_target`、`mixed_value`が未評価状態（`TreeError::NotEvaluated`）と候補なし（`TreeError::NoSelectableEdge`）を区別し、`action`での候補数不一致に対し`TreeError::InvalidGumbelConfig`を返すことを確かめる。`action`の競合するエラー条件については入力で後述とされる。 | `crates/minase/src/search/mcts/gumbel.rs:73-82,105-109,140-144,262-269,287-294`、`crates/minase/src/search/mcts/gumbel.rs:70-75,102-105,134-137,259-262` | 層1 | A、B |
| MC-G20 | MC2 | 同一バッチの出力検査失敗がキャッシュへ途中結果を残さないこと。`crates/minase/src/nn/onnx.rs:747-789`は全結果を検査してから追加する。`:1262`のエラー例の直後に、先頭の正常だった依頼を再送して再推論が必要であることを確かめる。`CachedEvaluation::collect`で後続の依頼に`MissingPolicyLabel`、`NonFiniteOutput`、`ValueOutOfRange`が起きたとき、キャッシュを外れた先行の正常な依頼の出力をキャッシュへ登録しない。 | `crates/minase/src/nn/onnx.rs:747-789`、`docs/adr/reuse-network-outputs-per-thread-in-zero-self-play.md`「決定」節、`crates/minase/src/nn/onnx.rs:768-782` | 層1 | A、B |
| MC-G21 | MC2 | 同一プロセスでのONNX推論器の作り直し。初期化済み環境でセッションの作成に失敗した後や、推論器を破棄した後に、別の正常な推論器を作成して評価できることをORTの結合検査で確かめる。既存の実機確認記録はある。 | `docs/adr/hold-the-onnx-runtime-environment-until-process-exit-through-ort-rc15.md`「決定」、`crates/minase/src/nn/onnx.rs:120-151` |  | A |
| MC-G22 | MC2 | 推論キャッシュの統計。初回、同一バッチ内の重複、既存キャッシュヒットが混在したときの依頼数・ヒット数・重複数・推論行数と破棄時の要約を検証する。計数は層1、標準エラーへの出力は境界の代表例に限る。 | `docs/adr/reuse-network-outputs-per-thread-in-zero-self-play.md`「結果」、`crates/minase/src/nn/onnx.rs:380-393,680-741` | 層1 | A |
| MC-G23 | MC2 | 符号化バッファの長さ違反。公開関数へ必要長の前後を与え、パニック契約を検証する。バッチの符号化済み入力長の検査とは別の契約である。`nn::encode`と`nn::control::encode_control`が誤った長さのバッファで黙って部分書き込みせずパニックする契約を含む。 | `crates/minase/src/nn/encoding.rs:115-119,140-141`、`crates/minase/src/nn/control.rs:23-26`、`crates/minase/src/nn/encoding.rs:134-136`、`crates/minase/src/nn/control.rs:23-24` | 層1 | A、B |
| MC-G24 | MC2 | `OnnxEvaluator`の実ランタイム推論経路、`IoBinding`の出力再束縛、出力テンソルの欠落と形状不一致（`MissingOutput`・`OutputShape`）、`BatchTooLarge`、出力キャッシュ併用時の`EncodedInputWithOutputCache`。セッションが不要な`BatchTooLarge`と`EncodedInputWithOutputCache`の判定は層1に切り出し、実ONNX RuntimeとGPUを要する結合検査は実行条件を手引きに明記した`#[ignore]`統合テストに置く。 | `docs/adr/exchange-zero-inference-tensors-as-uint8-inputs-and-packed-fp16-policies-in-pinned-memory.md`「決定」節第1項〜第4項、`crates/minase/src/nn/onnx.rs:161-172,200-222,348-353,543-545,571-579`、`crates/minase/src/nn/evaluator.rs:78-100` | 層1、層2 | B |
| MC-G25 | MC2 | `Tree::validate`における辺単位の評価値異常・証明更新漏れ・辺統計範囲外の負例。条件8において壊れた辺の経路と`Some(edge)`を返す分岐、条件9において子から勝敗が確定しているのに親が`NodeState::Expanded`のまま残る分岐、条件1における勝率範囲外と未評価の子の非ゼロの訪問数を検査する。 | `docs/adr/validate-the-pv-mcts-tree-under-the-invariants-feature-at-the-end-of-each-search.md`「決定」節、`crates/minase/src/search/mcts/tree/validate.rs:163-182`、`crates/minase/src/search/mcts/tree/validate.rs:306-316`、`:389`、`:350-353` | 層1 | B |
