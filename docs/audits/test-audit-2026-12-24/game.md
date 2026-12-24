# 対局進行、審判、直前局面（`minase-core`）の候補と欠落（テストの棚卸し監査、2026年12月24日）

[テストの棚卸し監査（2026年12月24日）](../test-audit-2026-12-24.md)のうち、対局進行、審判、直前局面（`minase-core`）の範囲について、候補ごとの処置と、テストがない振る舞いの一覧を収める。
監査はこの範囲を1つの単位として扱った。
テスト数は、Rustではソース上の`#[test]`の数、Pythonでは`def test_`の数であり、「前」は基準コミット`b13bf8f5`、「後」は適用後の値である。

| 記号 | 範囲 | テスト数（前→後） |
|---|---|---:|
| GM | minase-coreの対局進行、審判と裁定、直前局面の生成器、および統合テスト（保存棋譜の再生ほか） | 156→155 |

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
| A GM-01 | 補強または書き直し | `crates/minase-core/src/game/tests/undo.rs`の`article_22_5_to_7_undo_restores_state_on_both_sides_of_grace` | 適用 |
| A GM-02 | 補強または書き直し | `crates/minase-core/src/game/tests/undo.rs`の`article_31_r1_undo_allows_diverging_then_replaying_the_fourth_occurrence`、`article_31_r2_undo_preserves_second_occurrence_prohibition`、`article_31_r3_undo_preserves_fourth_occurrence_prohibition` | 適用 |
| A GM-03 | 補強または書き直し | `crates/minase-core/src/game/tests/undo.rs`の`out_of_order_undo_panics_on_ply_mismatch`、`wrong_game_undo_panics_on_key_mismatch_at_the_same_ply` | 適用 |
| A GM-04 | 補強または書き直し | `crates/minase-core/src/game/tests/undo.rs`の`undo_restores_each_state_in_seeded_legal_games`、`undo_restores_each_state_on_a_long_nonrepeating_path` | 適用 |
| A GM-05 | 補強または書き直し | `crates/minase-core/src/predecessor/tests/input.rs`の`article_9_promoted_material_has_its_own_origin`、`deferred_state_must_match_promotion_rules`、`article_30_deferred_state_must_match_promotion_rules` | 適用 |
| A GM-06 | 削除 | `crates/minase-core/src/game/tests/win.rs`の`article_21_2_mate_ends_the_game_at_move_completion` | 適用 |
| A GM-07 | 削除 | `crates/minase-core/src/game/tests/exhaustion.rs`の`article_22_5_to_7_grace_capture_draws_and_declining_loses` | 適用 |
| B GM-01 | 削除 | `crates/minase-core/src/game/tests/undo.rs`の`articles_6_9_king_step_moves_one_square_and_passes_the_turn`、`article_12_lion_captures_both_pieces_in_one_turn`、`article_30_p2_nonpromotion_on_entry_defers_promotion`ほか1件 | 見送り |
| B GM-02 | 削除 | `crates/minase-core/src/game/tests/undo.rs`の`article_26_undo_api_rejects_illegal_movement_without_changes`、`article_26_12_undo_api_rejects_moves_after_game_end_without_changes` | 見送り |
| B GM-03 | 統合 | `crates/minase-core/src/game/tests/undo.rs`の`articles_6_9_undo_restores_the_game_before_a_king_step`、`article_12_undo_restores_both_pieces_captured_by_a_lion`、`article_30_p2_undo_restores_the_game_before_deferral`ほか2件 | 見送り |

## テストがない振る舞い

次の表は、規範文書に定めがあるのに、対応するテストが見つからなかった振る舞いである。
両分析者がソースと規範文書を静的に突き合わせて挙げたものであり、今回の作業ではテストを追加していない。
同じ範囲で両分析者が同じ振る舞いを挙げた項目は1行にまとめ、指摘者を「A、B」とした。
「根拠の場所」の行番号は基準コミット`b13bf8f5`のものである。
「置く層」は、[minaseのテストの手引き](../../guides/testing-minase-rules.md)の「検証の層」の番号であり、分析者が示した場合だけ記した。

| 番号 | 範囲 | テストがない振る舞い | 根拠の場所 | 置く層 | 指摘者 |
| --- | --- | --- | --- | --- | --- |
| GM-G01 | GM | R1の裁定が5回目以降に遅れたときの攻撃区間は、最初の出現から裁定までを通算する。最初だけ非攻撃的な駒でじっとし、その後は攻撃的な駒でじっとする固定の具体例で、直近4回の出現だけを採る誤りを検出する。 | `docs/rules/chu-shogi.md:465`、`crates/minase-core/src/game/tests/root_repetition.rs:372`、`docs/rules/chu-shogi.md`、`crates/minase-core/src/game/tests/root_repetition.rs:372` | 層1 | A、B |
| GM-G02 | GM | R1の根の候補絞り込みで保留状態を含む既出局面を検出する。P1で動かさない駒に保留を付けたまま反復による勝敗を作り、`repetition_root_moves`と実着手を照合する。 | `docs/rules/chu-shogi.md:374-383,465`、`crates/minase-core/src/game/root_repetition.rs:33-41,129-130` | 層1 | A |
| GM-G03 | GM | R3で保留の失効をまたぐ4回目の出現を禁止する。P2の待機が消えた後の同じ盤面を2回目から4回目まで順に再現し、合法手一覧と拒否理由を確認する。 | `docs/rules/chu-shogi.md:466-467`、`crates/minase-core/src/game/tests/repetition.rs:7` | 層1 | A |
| GM-G04 | GM | 先獅子の記録の発生と消滅を取り消したときに状態が復元される。獅子以外の駒による獅子の捕獲と直後の別の着手を逆順に戻し、先獅子の記録升、取り返しの可否、反復キー履歴を、`Game::play_with_undo`と`unplay`を用いて各段階で検査する。 | `docs/rules/chu-shogi.md:232-242,374-383`、`crates/minase-core/src/game/referee.rs:176-184` | 層1 | A |
| GM-G05 | GM | `same_state`は反復キーに含まれない局面の違いも区別する。R2またはR3とP2を採り、盤面、手番、手数、反復キー履歴は同じで保留だけが異なる開始局面で`same_state`が偽となることを確認する。 | `crates/minase-core/src/game/referee.rs:90-96,252-258` | 層1 | A |
| GM-G06 | GM | `same_state`は同じキー列でも異なる攻撃連続数を区別する。攻撃可能な獅子と攻撃できない獅子のそれぞれでじっとを指して、盤面とキー列が同じで攻撃の連続数だけが異なる状態を作り、連続数と`same_state`を照合する。 | `crates/minase-core/src/game/referee.rs:90-96`、第31条R1 | 層1 | A |
| GM-G07 | GM | 裸玉側の相手が王駒を持たない場合はE3条件(a)により裸玉負けとならない。裸玉側と、王駒を持たず価値ある駒だけを2枚以上持つ側を配置し、E1併用時に裸玉負けと宣告されないことを検査する。E3の既存テストは双方に王駒がある局面しか扱っておらず、`!position.royal_pieces(opponent).is_empty()`を削っても全テストが通過する。 | `docs/rules/chu-shogi.md:493`、`crates/minase-core/src/game/referee.rs:322-330`、`docs/rules/chu-shogi.md`、`crates/minase-core/src/game/adjudication/bare_king.rs:22` | 層1 | A、B |
| GM-G08 | GM | 猶予中の王駒の合法手集合には、白王が金の利きに入る手を含め周囲8升への着手がすべて残る。 | `docs/rules/chu-shogi.md:107-115,341-351`、`docs/plans/archived/mate-search-shortest-scaling.md:394`、`crates/minase-core/src/game/tests/undo.rs:190-191` | 層1 | A |
| GM-G09 | GM | `move_was_attacking`は到達升が空、または相手駒の場合にパニックする。相手王駒に既に利きがある配置とない配置の両方で、公開関数を通じて検査する。 | `crates/minase-core/src/game/repetition/r1.rs:255-261` | 層1 | A |
| GM-G10 | GM | 攻め方に王駒がない開始局面でも、開始時から王駒のない側が最後の王駒を詰めれば`WinReason::Mate`が成立する。`captures_last_royal`の`royal_count > 0`を削ると全応手が`0 == 0`で先取り回避扱いになるが、その変異を`minase-core`単体では検出できない。 | `docs/rules/chu-shogi.md`第21条第1項から第3項、`crates/minase-core/src/game/referee.rs:319-329`、`crates/minase-core/src/game/tests/royals.rs:88`、`crates/minase-core/src/game/adjudication/mate.rs:39` | 層1 | B |
| GM-G11 | GM | 非手番側による投了を受理し、勝者を`color.opposite()`とする。`agree_draw`の戻り値と手番非依存性を直接検証するテストもない。 | `docs/rules/chu-shogi.md`第21条第6項・第7項、`crates/minase-core/src/game/referee.rs:197-225`、`crates/minase-core/src/game/tests/win.rs:212` | 層1 | B |
| GM-G12 | GM | 直前局面生成器は、`Position::validate`が失敗する、内部の不変条件に違反した局面を`PredecessorError::InvalidPosition`として拒否する。このエラー分岐を通すテストがない。 | `crates/minase-core/src/predecessor/mod.rs:117-120`、`crates/minase-core/src/predecessor/mod.rs:193-195` | 層1 | B |
