# 合法手生成、利き、盤、駒、局面、表記（`minase-core`）の候補と欠落（テストの棚卸し監査、2026年12月24日）

[テストの棚卸し監査（2026年12月24日）](../test-audit-2026-12-24.md)のうち、合法手生成、利き、盤、駒、局面、表記（`minase-core`）の範囲について、候補ごとの処置と、テストがない振る舞いの一覧を収める。
監査はこの範囲を次の2つに分けて行った。
テスト数は、Rustではソース上の`#[test]`の数、Pythonでは`def test_`の数であり、「前」は基準コミット`b13bf8f5`、「後」は適用後の値である。

| 記号 | 範囲 | テスト数（前→後） |
|---|---|---:|
| MG1 | minase-coreの合法手生成（movegen）のテスト。規則コード間の関係のテストrelations/を含む | 175→173 |
| MG2 | minase-coreの利き、盤、駒、局面、規則コード、表記（SFEN、USI、CECP）、乱数のテスト | 82→82 |

## 候補と処置

次の表は、両分析者が挙げた候補と、反証と裁定を経て実際に行った処置の一覧である。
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
| A MG1-01 | 補強または書き直し | `crates/minase-core/src/movegen/tests/lion_capture.rs`の`article_14_1_an_adjacent_lion_can_be_captured_unconditionally`、`articles_16_1_and_16_4_tsukegui_captures_a_footed_lion`、`articles_16_4_and_16_5_tsukegui_stands_even_if_a_sliding_foot_opens`ほか2件 | 適用 |
| A MG1-02 | 補強または書き直し | `crates/minase-core/src/movegen/tests/lion_capture.rs`の`articles_15_5_and_3_13_jitto_is_a_move_that_expires_senjishi` | 適用 |
| A MG1-03 | 補強または書き直し | `crates/minase-core/src/movegen/tests/search_captures.rs`の`split_captures_preserve_public_order_and_captured_squares` | 適用 |
| A MG1-04、B MG1-01 | 補強または書き直し | `crates/minase-core/src/movegen/tests/relations/promotion.rs`の`article_19_30_last_rank_relief_reaches_both_colors`、`article_30_recovered_p2_allows_quiet_zone_exit` | 適用 |
| A MG1-05 | 補強または書き直し | `crates/minase-core/src/movegen/tests/relations/lion.rs`の`article_15_senjishi_only_removes_lion_captures`、`article_14_15_lion_recaptures_added_by_senjishi_rules_are_adjacent`、`article_16_29_l3_only_adds_two_stage_pawn_or_go_between_recaptures` | 適用 |
| A MG1-06 | 補強または書き直し | `crates/minase-core/src/movegen/tests/relations/lion.rs`の`article_15_29_l4_combines_l0_non_lion_and_l1_lion_moves`、`article_29_l1_filters_all_non_lion_recaptures`、`article_14_15_29_l2_exempts_only_the_new_lion_from_senjishi` | 適用 |
| A MG1-07 | 補強または書き直し | `crates/minase-core/src/movegen/tests/relations/frames.rs`の`article_18_30_promotion_preserves_move_shapes`、`crates/minase-core/src/movegen/tests/relations/promotion.rs`の`article_17_18_two_stage_moves_never_promote`、`article_18_30_p6_removes_only_eligible_unpromoted_versions`、`article_30_p5_preserves_waiting_non_pawn_and_limits_marked_pawn_moves` | 適用 |
| A MG1-08 | 補強または書き直し | `crates/minase-core/src/movegen/tests/relations/trajectories.rs`の`article_18_30_p5_deferral_survives_moves_and_p2_expiration`、`article_18_30_p1_p2_waiting_expires_and_p1_restarts` | 適用 |
| A MG1-09、B MG1-03 | 統合、補強または書き直し | `crates/minase-core/src/movegen/tests/checking_moves.rs`の`articles_8_and_9_black_lance_can_enter_the_dependencies_by_promoting`、`articles_8_and_9_white_lance_can_enter_the_dependencies_by_promoting`、`articles_8_and_9_lance_can_enter_the_dependencies_by_promoting` | 一部適用 |
| B MG1-02 | 補強または書き直し | `crates/minase-core/src/movegen/tests/promotion.rs`の`articles_19_and_30_p4_unpromoted_go_between_can_leave_the_last_rank` | 適用 |
| B MG1-04、B MG1-05、A MG1-09の拡張部分 | 統合 | `crates/minase-core/src/movegen/tests/checking_moves.rs`の`article_11_5_igui_falcon_checks_via_mid_only`、`article_11_5_igui_eagle_checks_via_mid_only`、`article_11_jump_and_double_capture_falcon_checks_via_destination`ほか1件 | 見送り |
| B MG1-06 | 削除 | `crates/minase-core/src/movegen/tests/gives_check.rs`の`article_8_current_check_matches_every_move_of_random_games_in_both_rules` | 見送り |
| B MG1-07 | 削除 | `crates/minase-core/src/movegen/tests/promotion.rs`の`article_17_4_promoted_pieces_never_promote_again`、`article_18_2a_generation_offers_promotion_for_a_capture_inside_the_zone`、`articles_17_4_and_18_2a_in_zone_capture_offers_promotion_only_to_unpromoted_pieces` | 適用 |
| A（番号なし、観点N） | 補強または書き直し | `crates/minase-core/src/movegen/tests/piece_generation.rs`の`article_11_piece_generation_preserves_igui_mid_only_capture_and_empty_captures`、`article_12_piece_generation_preserves_igui_mid_only_capture_and_empty_captures` | 適用 |
| B（番号なし） | 候補の外の指摘 | `crates/minase-core/src/movegen/gives_check.rs`の`Position::gives_check`と`CheckContext::gives_check`。 | 本番コードの疑い |
| B（番号なし） | 候補の外の指摘 | `crates/minase-core/src/movegen/search_captures.rs`のテスト専用メソッド。 | 残件 |
| A MG2-01 | 補強または書き直し | `crates/minase-core/src/notation/usi.rs`の`public_text_rejects_an_unvalidated_move`、`articles_9_and_18_public_text_rejects_moves_outside_the_legal_set` | 適用 |
| A MG2-02／B MG2-02 | 補強または書き直し | `crates/minase-core/src/notation/usi.rs`の`jitto_text_supplies_a_deterministic_legal_first_step_square`、`articles_11_and_12_jitto_text_supplies_a_deterministic_legal_first_step_square` | 適用 |
| A MG2-03 | 補強または書き直し | `crates/minase-core/src/notation/sfen.rs`の`lion_capture_field_accepts_dash_empty_and_non_mover_squares_only` | 適用 |
| A MG2-04 | 補強または書き直し | `crates/minase-core/src/notation/sfen.rs`の`deferred_field_is_a_strictly_ordered_comma_list_that_round_trips` | 適用 |
| A MG2-05 | 補強または書き直し | `crates/minase-core/src/rules/tests.rs`の`article_33_4_from_codes_reports_duplicate_conflict_and_missing_in_contract_order` | 適用 |
| A MG2-06 | 補強または書き直し | `crates/minase-core/src/notation/cecp.rs`の`cecp_squares_cover_all_144_squares_and_correspond_to_usi_names`、`crates/minase-core/src/notation/sfen.rs`の`square_names_follow_lishogi_coordinates_and_round_trip_all_144_squares` | 適用 |
| A MG2-07 | 補強または書き直し | `crates/minase-core/src/position/tests/validate.rs`の`move_and_unmake_invariants_report_corrupted_keys` | 適用 |
| A MG2-08／B MG2-01 | 補強または書き直し | `crates/minase-core/src/notation/usi.rs`の`move_strings_concatenate_square_names_without_separators`、`crates/minase-core/src/notation/cecp.rs`の`null_move_input_is_rejected_by_the_notation_layer` | 一部適用 |
| A MG2-09 | 補強または書き直し | `crates/minase-core/src/attacks/tables.rs`の`piece_code_tables_match_decoded_movements`、`articles_9_and_10_piece_code_tables_match_decoded_movements`、`crates/minase-core/src/notation/sfen.rs`の`deferred_squares_must_hold_an_unpromoted_promotable_piece` | 一部適用 |

## テストがない振る舞い

次の表は、規範文書に定めがあるにもかかわらず、対応するテストが見つからなかった振る舞いの一覧である。
両分析者がソースと規範文書を静的に突き合わせて挙げたものであり、今回の作業ではテストを追加していない。
同じ範囲で両分析者が同じ振る舞いを挙げた項目は1行にまとめ、指摘者を「A、B」とした。
「根拠の場所」の行番号は基準コミット`b13bf8f5`のものである。
「置く層」は、[minaseのテストの手引き](../../guides/testing-minase-rules.md)の「検証の層」の番号であり、分析者が示した場合だけ記した。

| 番号 | 範囲 | テストがない振る舞い | 根拠の場所 | 置く層 | 指摘者 |
| --- | --- | --- | --- | --- | --- |
| MG-G01 | MG1 | 先獅子の下で、非獅子が1手で獅子2枚を取り、その片方だけが保護される場合の着手全体の拒否。角鷹・飛鷲の第1段階と第2段階のどちらが禁止対象かを入れ替え、L2で新しい獅子だけが免除される場合も検査する。 | `docs/rules/chu-shogi.md:232-243`、`crates/minase-core/src/movegen/lion_capture.rs:19-23,48-64` | 層1 | A |
| MG-G02 | MG1 | 成りを保留した駒が経由升で取られた場合の保留の消去。経由升と到達升の両方に印のある駒を置き、取り除いた印と無関係な印を公開状態で比較する。 | `crates/minase-core/src/position/make_move.rs:132-140,182-186` | 層1 | A |
| MG-G03 | MG1 | 最奥段の未成香車（および歩兵）が盤上に残り、移動不能でも相手に取られること。成らないまま最奥段へ到達した香車が以後移動できないことも検査する。 | `docs/rules/chu-shogi.md:301-303`、`docs/rules/chu-shogi.md`第19条第3項・第5項、`promotion.rs:217` | 層1 | A、B |
| MG-G04 | MG1 | 王手専用生成で、角鷹・飛鷲の二段階捕獲により相手の王駒2枚を同時に取る場合。今回の手で両王駒を取る特殊駒2種の固定例を用い、専用生成の結果を検査する。 | `crates/minase-core/src/movegen/mod.rs:138-144`、`docs/rules/chu-shogi.md:164-173` | 層1 | A |
| MG-G05 | MG1 | 王手専用生成で、P6による強制成りと、成れない最奥段到達を区別する場合。強制成りの不成版の混入がないことを検査する。 | `docs/rules/chu-shogi.md:456`、`docs/adr/generate-checking-moves-by-royal-dependency-filter-and-reject-tree-altering-df-pn-variants.md:25-28` | 層1 | A |
| MG-G06 | MG1 | 捕獲手の検査で、獅子の取って逃げる手を確認した直後に、同じキャッシュで別局面の候補を拒否すること。前の局面と同じ形の捕獲が次の局面では不合法になる対照例を検査する。 | `crates/minase-core/src/movegen/search_captures.rs:260-275,306-310` | 層1 | A |
| MG-G07 | MG1 | 全手生成で既存の出力へ追記すること、および捕獲生成で作業領域を再利用すること。`generate_captures_with_scratch`を直接呼び出し、手番側の駒がない場合に作業領域へ触れない契約も検査する。 | `crates/minase-core/src/movegen/mod.rs:111-128,219-224`、`crates/minase-core/src/movegen/mod.rs:110`、`crates/minase-core/src/movegen/mod.rs:212-218` | 層1 | A、B |
| MG-G08 | MG1 | 通常駒の捕獲元を収集する処理が既存の出力に追記すること。同一局面で対象升を分けて収集し、公開の出力を通じて先に収集した候補が消えないことを確認する。 | `crates/minase-core/src/movegen/search_captures.rs:164-170` | 層1 | A |
| MG-G09 | MG1 | 取られる獅子自身が味方の走り駒の利きを遮っており、その獅子が除かれることで利きが通る裏足・影足の扱い。味方の走り駒と同一直線上に2枚の味方獅子が並ぶ先獅子局面で、手前の獅子が2段階移動の第1段階で取られた直後に奥の獅子へ裏足が通ることを検査する。 | `docs/rules/chu-shogi.md`第13条第2項・第14条第4項、`lion_capture.rs:351` | 層1 | B |
| MG-G10 | MG1 | `Position::gives_check`と`CheckContext::gives_check`の前提違反時のパニック。移動元が空升の場合、および成れない駒に`mv.promote = true`を指定した場合を検査する。 | `crates/minase-core/src/movegen/gives_check.rs:47-50, 84-87` | 層1 | B |
| MG-G11 | MG1 | 公開型`CaptureCache::clear`が保持中の候補を消去して領域を再利用可能にする契約。 | `crates/minase-core/src/movegen/search_captures.rs:361-364` | 層1 | B |
| MG-G12 | MG2 | 同じ升が同色の複数の駒種集合に属する破損の検出。正しい集合を残したまま別の駒種集合にも同じ升を追加し、`validate()`が拒否することを検査する。 | `crates/minase-core/src/position/validate.rs:82-92`、`crates/minase-core/src/position/mod.rs:105-109` | 層1 | A |
| MG-G13 | MG2 | 獅子捕獲升の記録から麒麟由来の成獅子を判別する公開述語。成獅子、生獅子、他の駒、空升、記録なしの各場合を比べ、直接設定した記録升に未成の獅子がある場合に`false`を返すことを検査する。 | 第15条第7項、第29条L2、`crates/minase-core/src/position/lion_trigger.rs:22-41`、`docs/plans/archived/spec-first-tests/ledgers/d5.md:70`、`crates/minase-core/src/position/lion_trigger.rs:37` | 層1 | A、B |
| MG-G14 | MG2 | 規則コードからの修飾規則の個別設定。各コードを単独で追加し、対応する公開フィールドだけが真になることを確認する（現状のテスト例ではP4とP5の読込みを入れ替えても区別できない）。 | 第30条、第33条第2項、`crates/minase-core/src/rules/set.rs:113-123`、`crates/minase-core/src/rules/tests.rs:41-57` | 層1 | A |
| MG-G15 | MG2 | P2とP5の保留期限の違い。同じ側の保留中の歩兵と銀将を置き、別の自駒を動かした後に歩兵だけが保留され、取消しで両方が復元されることを局面更新の層で検査する。 | 第30条P2、P5、`crates/minase-core/src/position/make_move.rs:187-197` | 層1 | A |
| MG-G16 | MG2 | 局面の整合検査におけるキー以外の破損の拒否。色集合の重複、駒種集合の欠落、盤面と占有集合の不一致、番兵の破損、不適格な保留対象をそれぞれ独立に用意し、`ColorAggregateMismatch`、`ColorOverlap`、`PaddingIsNotWall`、`ValidSquareIsWall`、`InvalidPieceCode`、`OccupancyMismatch`、`KindMismatch`、`PaddingBitSet`、`InvalidPromotionDeferred`の各拒否分岐を検査する。 | `crates/minase-core/src/position/validate.rs:17-55,92-169`、`crates/minase-core/src/position/validate.rs:8-73, 92-168`、`docs/adr/enable-invariant-checks-in-tests-by-feature.md`、`crates/minase-core/src/position/tests/validate.rs:7` | 層1 | A、B |
| MG-G17 | MG2 | CECPの非ASCII入力の拒否。例えば`e6d6,d6あ`を`InvalidSquare { leg: 2, field: 2 }`として拒否する。 | `docs/guides/testing-minase-rules.md:50`、`crates/minase-core/src/notation/cecp.rs:29-36,198-220` | 層1 | A |
| MG-G18 | MG2 | USIの3升連結に成り接尾辞を付けた表記の受理。相手駒を経由する`6f5e6d+`の表記を受理し、`mid`と`promote: true`を保持することを解析境界で検査する。 | `docs/research/usi-lishogi.md:94`、`crates/minase-core/src/notation/usi.rs:130-138` | 層1 | A |
| MG-G19 | MG2 | 空升数を現在の筋に足す際の桁あふれ。駒1枚の後に`usize::MAX`の10進表記を置き、累積自体は成功して筋への加算だけがあふれる入力を`InvalidEmptyCount`として拒否する。 | `crates/minase-core/src/notation/sfen.rs:159-163,598-609` | 層1 | A |
| MG-G20 | MG2 | 生ワードからの番兵ビット除去。3語にそれぞれ異なる有効ビットと番兵ビットを入れ、有効ビットだけが残ることを公開の`from_words`と`words`で検査する。 | `crates/minase-core/src/board/bitboard.rs:47-55`、`crates/minase-core/src/board/bitboard.rs:384` | 層1 | A、B |
| MG-G21 | MG2 | 規則コード列における非ASCIIの拒否と原文保存。例えば`L0,P0,Ｒ1,E0`のように全角英字を含む要素がある入力を`UnknownCode`として拒否し、`input()`が`Ｒ1`を保持することを検査する。 | `docs/guides/testing-minase-rules.md:50`、`crates/minase-core/src/rules/parse.rs:55-67` | 層1 | A |
| MG-G22 | MG2 | `Rules`における`RuleCode::P2`と`RuleCode::R3`のコード列変換と正準文字列表示。`From<Rules> for Vec<RuleCode>`と`Display for Rules`の`adopts`分岐を検査する。 | `docs/rules/chu-shogi.md`第30条・第31条・第33条第2項・第4項、`crates/minase-core/src/rules/set.rs:228-269`、`crates/minase-core/src/rules/tests.rs` | 層1 | B |
| MG-G23 | MG2 | `XorShift64::next`と`XorShift64::index`の乱数列・添字導出の再現性。`xorshift64`（シフト量13・7・17）の再現性契約を検査する。 | `docs/guides/testing-minase-rules.md`「決定性」、`crates/minase-core/src/rng.rs:1-6, 42-73`、`crates/minase-core/src/rng.rs:82` | 層1 | B |
| MG-G24 | MG2 | `notation::usi::parse`が末尾以外の位置にある成り・不成記号（`+`・`=`・`?`）を`UsiError::InvalidSuffix`で拒否すること。`"7g+7d"`や`"7g+7d+"`を検査する。 | `docs/research/usi-lishogi.md`「指し手の文字列表記」、`crates/minase-core/src/notation/usi.rs:47-48, 183-202`、`crates/minase-core/src/notation/usi.rs:451` | 層1 | B |
| MG-G25 | MG2 | `notation::cecp::parse`が、空文字列、非ASCII文字列、および第2レグの末尾に余剰文字がある入力（`CecpError::MalformedLeg { leg: 2 }`）を拒否すること。 | `docs/guides/testing-minase-rules.md`「書く範囲」、`crates/minase-core/src/notation/cecp.rs:42-46, 94-105`、`crates/minase-core/src/notation/cecp.rs:168-170` | 層1 | B |
| MG-G26 | MG2 | `SetupPosition::new`が不変条件に違反する`Position`を`SfenError::PositionBuild`で拒否することと、`SetupPosition::into_parts`が3要素を返すこと。 | `crates/minase-core/src/notation/sfen.rs:48-61, 105-109`、`crates/minase-core/src/notation/sfen.rs:1125` | 層1 | B |
| MG-G27 | MG2 | `PieceKind::from_index`の上限境界と範囲外拒否。`0..29`で`Some`、範囲外で`None`を返すことを、境界値`28`・`29`および`u8::MAX`で検査する。 | `crates/minase-core/src/piece/kind.rs:129-137`、`crates/minase-core/src/piece/tests.rs` | 層1 | B |
