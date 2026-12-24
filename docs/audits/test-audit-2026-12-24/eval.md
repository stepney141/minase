# 評価関数、統計の式、診断の候補と欠落（テストの棚卸し監査、2026年12月24日）

[テストの棚卸し監査（2026年12月24日）](../test-audit-2026-12-24.md)のうち、評価関数、統計の式、診断の範囲について、候補ごとの処置と、テストがない振る舞いの一覧を収める。
監査はこの範囲を1つの単位として扱った。
テスト数は、Rustではソース上の`#[test]`の数、Pythonでは`def test_`の数であり、「前」は基準コミット`b13bf8f5`、「後」は適用後の値である。

| 記号 | 範囲 | テスト数（前→後） |
|---|---|---:|
| EV | 評価関数（eval/）、統計の式（stats.rs）、診断（diagnostics/）、テスト支援（test_util.rs） | 138→143 |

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
| A EV-01 | 補強または書き直し | `crates/minase/src/eval/nnue/network/tests/format.rs`の`roundtrips_and_dispatch_for_both_structures` | 適用 |
| B EV-02 | 削除 | `crates/minase/src/eval/nnue/file.rs`の`decode_network_file_identifies_the_entire_fixture`、`crates/minase/src/eval/nnue/network/tests/format.rs`の`roundtrips_and_dispatch_for_both_structures` | 適用 |
| A EV-02 | 補強または書き直し | `crates/minase/src/eval/nnue/network/tests/direct.rs`の`interpolates_all_piece_counts_and_saturates_both_endpoints` | 適用 |
| A EV-03 | 補強または書き直し | `crates/minase/src/eval/nnue/network/tests/direct.rs`の`rounds_ties_towards_positive_infinity_and_clamps_only_the_sum` | 適用 |
| A EV-04 | 補強または書き直し | `crates/minase/src/eval/nnue/network/tests/direct.rs`の`quiet_order_uses_unrounded_own_delta_and_promotion` | 適用 |
| A EV-05 | 補強または書き直し | `crates/minase/src/eval/nnue/network/tests/direct.rs`の`direct_checks_header_lengths_mirrors_and_arithmetic_bounds`、`direct_rejects_invalid_headers_without_a_body`、`direct_reports_the_section_of_length_and_marker_errors`ほか2件 | 適用 |
| A EV-06 | 補強または書き直し | `crates/minase/src/eval/nnue/network/tests/correction.rs`の`direct_adds_only_to_the_midgame_column` | 適用 |
| A EV-07 | 補強または書き直し | `crates/minase/src/eval/nnue/network/tests/correction.rs`の`direct_midgame_delta_is_interpolated_for_each_perspective`、`layer_stack_adds_in_stored_units_on_both_views` | 適用 |
| A EV-08 | 補強または書き直し | `crates/minase/src/eval/search.rs`の`move_shape_accumulator_updates_match_full_evaluation_across_rules`、`move_shape_accumulator_updates_match_full_evaluation_including_article_15_lion_capture` | 適用 |
| A EV-09 | 補強または書き直し | `crates/minase/src/eval/search.rs`の`random_games_and_null_moves_match_full_evaluation`、`crates/minase/src/eval/nnue/network/tests.rs`の`layer_stack_matches_i64_reference_incrementally_and_under_symmetries`、`simple_matches_i64_reference_incrementally_and_under_symmetries`、`crates/minase/src/eval/nnue/transformer/tests.rs`の`a_updates_match_refresh_for_move_shapes_and_four_random_games`、`half_kp_vm_updates_match_refresh_for_move_shapes_and_four_random_games` | 適用 |
| A EV-10 | 補強または書き直し | `crates/minase/src/eval/pst/format/tests.rs`の`piece_value_array_distinguishes_range_nonpositive_and_royal_errors`、`crates/minase/src/eval/pst/tests.rs`の`stored_piece_values_are_validated_independently_of_weights` | 適用 |
| A EV-11／B EV-01 | 補強または書き直し | `crates/minase/src/diagnostics/bench.rs`の`bench_report_uses_distinct_measured_values_for_medians`、`bench_report_totals_search_stats_across_measured_runs` | 適用 |
| A EV-12 | 補強または書き直し | `crates/minase/src/diagnostics/nn_fixture.rs`の`generated_jsonl_matches_checked_in_fixture` | 適用 |
| A EV-13 | 補強または書き直し | `crates/minase/src/eval/pst/fm.rs`の`tuning_correction_uses_current_scale` | 適用 |
| A EV-14 | 補強または書き直し | `crates/minase/src/test_util.rs`の`receive_panics_at_deadline_with_sender_still_connected` | 適用 |
| A EV-15 | 補強または書き直し | `crates/minase/src/eval/nnue/network/tests.rs`の`quiet_delta_and_breakdowns_obey_perspective_and_promotion`、`simple_breakdown_reports_unscaled_output_and_missing_royal` | 適用 |

## テストがない振る舞い

次の表は、規範文書に定めがあるのに、対応するテストが見つからなかった振る舞いである。
両分析者がソースと規範文書を静的に突き合わせて挙げたものであり、今回の作業ではテストを追加していない。
同じ範囲で両分析者が同じ振る舞いを挙げた項目は1行にまとめ、指摘者を「A、B」とした。
「根拠の場所」の行番号は基準コミット`b13bf8f5`のものである。
「置く層」は、[minaseのテストの手引き](../../guides/testing-minase-rules.md)の「検証の層」の番号であり、分析者が示した場合だけ記した。

| 番号 | 範囲 | テストがない振る舞い | 根拠の場所 | 置く層 | 指摘者 |
| --- | --- | --- | --- | --- | --- |
| EV-G01 | EV | Directの実用幅での出力行の対応と半幅境界。幅4以上で前半に異なる2成分、後半にその対応成分を置いた手計算例で確かめる（現状の合成データは`crates/minase/src/eval/nnue/network/test_util.rs:132-169`の幅2だけで、成分の取り違えを識別できない）。 | `crates/minase/src/eval/nnue/network/direct.rs:15-23,225-236`、`crates/minase/src/eval/nnue/network/test_util.rs:132-169` | 層1 | A |
| EV-G02 | EV | Directの探索根の無条件受理。王駒なし・王複数・太子候補複数の入力をDirectの`Network::check_search_root`が受理することを確かめる。 | `crates/minase/src/eval/nnue/network/mod.rs:360-371`、`crates/minase/src/eval/search.rs:413-425` | 層1 | A |
| EV-G03 | EV | 非劣性仮説（H0＝−10、H1＝0）のLLR。`stats::gsprt_llr_with_hypotheses`の`(-10.0, 0.0)`のfishtest参照値と、度数反転`[n4, n3, n2, n1, n0]`での既定仮説`(0, 10)`のLLRと符号だけが逆になる反対称性を、度数に0を含む非対称な参照例で確かめる。 | `docs/guides/sprt.md:166-173,352-353`、`docs/adr/set-gsprt-h1-to-10-elo-and-judge-non-improving-changes-by-noninferiority.md:36-38,50-55`、`crates/minase/src/stats.rs:197-243`、`crates/minase/src/bin/minase/match_runner/summary.rs:146,193` | 層1 | A、B |
| EV-G04 | EV | 固定局数Eloの0ペア拒否と区間片端だけの無限大。点推定が有限で区間だけが0または1を越える標本（例`[1,0,0,0,1]`は平均0.5で両端だけが無限大）と、0ペア時のパニックを確かめる。 | `crates/minase/src/stats.rs:161-168` | 層1 | A |
| EV-G05 | EV | ネットを切り替えたときの未回収の累算器統計の所属先。同じスレッドでネットAへ記録した後、回収前にネットBへ接続し、AとBを逆順に回収して、別ネットへの混入と二重回収がないことを確かめる。 | `crates/minase/src/eval/nnue/stats.rs:54-73,83-95`、`crates/minase/src/eval/nnue/network/mod.rs:393-396` | 層1 | A |
| EV-G06 | EV | 反復benchの`search-stats`合計。反復ごとに異なる既知の件数を与え、ウォームアップを除く全計測反復の合計と`scope=all_measured_runs`、および比が各回の平均ではなく合計から求まることを確かめる（現在の合成`BenchRun`は全統計が0）。 | `crates/minase/src/diagnostics/bench.rs:544-553`、`crates/minase/src/diagnostics/bench.rs:710-718` | 層1 | A |
| EV-G07 | EV | MNPTの規則名の有効・無効境界。32バイトちょうど、33バイト、途中にNULバイトを含む入力、不正UTF-8、空文字列、文字数とバイト数が異なる入力を、構築時と復号時の両方で確かめる。 | `crates/minase/src/eval/pst/format.rs:4-6,40-57,145-151` | 層1 | A |
| EV-G08 | EV | MNPT構築時の特徴数とFM行数の不一致。`Pst::from_weights`と`from_weights_with_fm`に正しい長さの前後を与え、実際の件数付き`UnexpectedFeatureCount`を要求する（ヘッダの特徴数の破損とは別の入力境界）。 | `crates/minase/src/eval/pst/format.rs:40-55`、`crates/minase/src/eval/pst/fm.rs:20-36` |  | A |
| EV-G09 | EV | PSTの特徴列による評価。`evaluate_pst_features`について、盤上の明示的な特徴列、鏡映後の番号、先獅子を含む列、特徴番号13,680の拒否を確かめる（呼出し側が特徴列と駒数を別々に与える）。 | `crates/minase/src/eval/pst/mod.rs:244-262` | 層1 | A |
| EV-G10 | EV | 診断ファイルの書込み・報告失敗の区別。実際の一時領域と失敗を起こす出力先を使い、書込み失敗でパスを含む`Error::Write`、書込み後の報告失敗で`Error::Output`が返ることと、後者ではファイルが完成していることを確かめる。 | `crates/minase/src/diagnostics/nn_fixture.rs:234-247` | 層1 | A |
| EV-G11 | EV | `stats::gsprt_decision`の上下境界等値での停止判定（測定の結果に影響）。`llr >= ln((1 - β) / α)`と`llr <= ln(β / (1 - α))`の両端を含めて仮説採用とする境界等値を確かめる（既存テストは`±1e-9`の外側・内側だけで、`>=`を`>`に変えても通る）。`docs/guides/sprt.md`に境界等値の扱いを明記した上で置く。 | `crates/minase/src/stats.rs:135-145`、`crates/minase/src/stats.rs:248-271`、`docs/guides/sprt.md` | 層1 | B |
| EV-G12 | EV | `decode_network_file`の`DSA1`（`Network::Direct`）分配と、`DSA1`各区画の切断・LEB128区画名エラー（対局の結果および測定の結果に影響）。`"FT biases"`, `"FT weights"`, `"linear weights"`, `"output weights"`の区画別`FormatError::Truncated { section }`と`FormatError::LebMagic { section }`を確かめる（既存は`LayerStack`と`Simple`の2構造と末尾1バイト欠落だけ）。 | `docs/guides/usi-extensions.md:141-173`、`docs/guides/file-formats.md`、`crates/minase/src/eval/nnue/network/direct.rs:12-23,81-96`、`crates/minase/src/eval/nnue/network/tests/format.rs:36`、`crates/minase/src/eval/nnue/network/tests/direct.rs:26` | 層1 | B |
| EV-G13 | EV | `diagnostics::bench::Arguments::new`のスレッド数上限256と範囲外エラー`ArgumentError::Threads`（測定の結果に影響）。`threads = 256`の受理と`257`での`Err(ArgumentError::Threads)`（`"threads must be from 1 to 256"`）を確かめる。 | `crates/minase/src/diagnostics/bench.rs:39-66`、`crates/minase/src/diagnostics/bench.rs:586`、`crates/minase/src/protocol/usi/tests/diagnostics.rs:110` | 層1 | B |
| EV-G14 | EV | `diagnostics::random_play::Summary`の勝敗・引き分け理由別集計と手数統計（層4診断の結果に影響）。勝者別・勝利理由7種・引き分け理由4種・打ち切り数の集計、最短・最長・平均手数、および0局のときに`Error::NoGames`が返ることを、固定の`CompletedGame`列で確かめる（USI経由の既存テストは同一手数の`Cutoff`だけ）。 | `crates/minase/src/diagnostics/random_play/summary.rs:33-118`、`crates/minase/src/protocol/usi/tests/nn_diagnostics.rs:299,361` | 層1 | B |
