# テスト監査の候補：対局進行・審判・規則コード・表記・直前局面（GM）

[2026年12月2日のテスト監査](../test-audit-2026-12-02.md)のうち、対局進行・審判・規則コード・表記・直前局面の範囲の候補の全一覧である。
行番号は基準コミット `0d955818` のものである。

## 1. 件数

この範囲では **30ファイル、`#[test]` 180件**を数えた。内訳は次のとおり。doctestは含めず、`#[ignore]` は含めた。

| 範囲 | テストのあるファイル | `#[test]` |
|---|---:|---:|
| `crates/minase-core/src/game/` | 15 | 101 |
| `crates/minase-core/src/rules/` | 1 | 10 |
| `crates/minase-core/src/notation/` | 3 | 31 |
| `crates/minase-core/src/predecessor/` | 9 | 36 |
| `crates/minase-core/tests/` | 2 | 2 |
| **合計** | **30** | **180** |

`#[ignore]` は直前局面の全合法辺4件と有限状態オラクル4件。全件に理由があり、`docs/guides/testing-minase-rules.md` の「`#[ignore]`で除外するテスト」に変更時の実行条件と両方のコマンドがある。通常実行テストの削除先としては数えていない。

`crates/minase-core/Cargo.toml:28-35` の自己dev-dependencyと、`crates/minase-core/src/position/make_move.rs:66-67,83-84,253-254,301-302` の検査フックを確認した。**局面が内部整合していることと、取り消し後に元の局面へ戻ったことは別**なので、後者の比較を `invariants` の重複とはしていない。編集・テスト実行・変異実験は行っていない。

## 2. 候補

以下のパス接頭辞はリポジトリ根からの相対パスで、`G/` = `crates/minase-core/src/game/`、`A/` = `crates/minase-core/src/game/adjudication/tests/`、`N/` = `crates/minase-core/src/notation/`、`R/` = `crates/minase-core/src/rules/`、`P/` = `crates/minase-core/src/predecessor/tests/`。行は原則として関数定義行。「失う検出力」はコードからの判断であり、実測ではない。

### 審判・反復

| ID・分類 | 対象・根拠 | 保持先・失う検出力 | 推奨・適用方法 |
|---|---|---|---|
| **GM01 統合** | `A/fixtures.rs:497` `article_31_r1_candidate_gates_match_recording_a_cloned_history` と `:609` `article_31_r1_candidate_evaluates_attack_only_when_adjudicating`。王の4手周期、不可逆な捕獲、未出現への移動、6手周期、獅子のじっとの**配置・履歴・候補・結果が同じ**。後者だけが `:596-603` で遅延呼出しと履歴不変を確かめ、前者だけが複製履歴への記録と照合する。 | `A/fixtures.rs:497` に両方の固有保証を保持。失う検出力：なし。 | **適用**。`:497` の5ケースに期待呼出しの有無を持たせ、候補ごとに本番の `candidate_result` を1回、複製への記録を1回だけ実行する。履歴不変も残して `:609` の棋譜再生を削る。これは呼出し回数を無条件に消す例ではない。`docs/plans/archived/referee-adjudication-movegen.md:248` と `G/repetition/r1.rs` の `candidate_result` の契約が、早期終了では評価せず裁定時だけ評価することを明記している。 |
| **GM02 統合** | `A/mod.rs:35` `article_21_3_r1_candidate_at_eleven_reversible_plies_does_not_rescue_mate`。前回は仮想着手込み11手の**唯一の**検査として保持された。現在は `G/tests/adjudication_history.rs:42` `article_21_3_r1_eleven_and_twelve_reversible_plies_change_mate` が、4回目になる同じR1条件を実際の `Game::play` で作り、11手側では詰み、12手側では継続して反復勝ちと判別する。`A/fixtures.rs:497` は11手時の候補結果 `None` も直接観測する。 | 上記 `:42` と `:497`。元のテストは `:93` 付近で仮想探索後の盤面復元も見るため、そこは移す。失う検出力：移植すればなし。 | **適用**。`:42` の11手側で最後の白じっとを裁定なしで適用した期待局面を別に作り、詰みを返した `game.position()` と比較する。その後 `A/mod.rs:35` を削る。前回保持の前提が変わった案件。 |
| **GM03 削除・重複** | `A/mod.rs:99` `article_21_3_r1_repetition_loss_does_not_rescue_mate`。`:112-154` の白飛・黒飛の11手列と黒の戻り手は、`A/fixtures.rs:760` `articles_21_31_immediate_win_draw_and_loss_have_distinct_mate_effects` の `(black_pawn=false, white_pawn=true)` と同じ配置・同じ手。後者は `:822-844` で履歴なし対照、履歴ありの詰み、候補結果、盤面復元まで検査する。実着手による負けも別にある。 | `A/fixtures.rs:760`、`G/tests/adjudication_history.rs:167` `article_21_3_r1_repetition_loss_is_not_an_escape_through_play`。後者はE1を使って候補を実際に指し、白の反復勝ちまで確認する。失う検出力：なし。 | **適用**。`:99` を削る。`:760` の負けの行、`:167` のE1あり・なしの両側は残す。 |
| **GM04 削除・重複** | `A/mod.rs:160` `article_21_3_immediate_loss_overrides_royal_capture_avoidance`。黒王 `(0,0)`、白飛 `(0,5)`、白王 `(11,11)`、黒王の候補 `(1,0)`、JCSAという全入力が `A/fixtures.rs:851` `articles_21_22_immediate_exhaustion_loss_is_not_a_mate_escape` と一致。後者も最後の王駒を取れないこと、詰み、盤面復元を見るうえ、即時負けの**勝者と理由**まで検査する。 | `A/fixtures.rs:851-882`。失う検出力：なし。 | **適用**。`A/mod.rs:160` だけを削る。 |
| **GM05 削除・重複** | `A/fixtures.rs:887` `article_23_no_legal_move_is_distinct_from_mate`。`A/ordering.rs:130` `articles_21_23_32_piece_group_order_matches_piece_kind_order` の `immobile` と全駒・手番が同じ。`reference.rs:15,30` の「詰み」「合法手なし」は、今は同じ `stalemate_or_mate` の列挙値をそれぞれ `Mate`、`Stalemate` と比較するラッパーである。`:130` は `assert_orders`（`:53-81`）で値そのものと盤面復元を確認する。E0とE2の差はこの局面で合法手なしを変えない。 | `A/ordering.rs:130`、公開裁定は `G/tests/no_legal_move.rs:6` `article_23_1_no_move_at_all_loses_even_without_check`。失う検出力：なし。 | **適用**。`:887` を削る。参照版も含めて「合法手なしの局面は詰みではない」を明示的に残すなら、`:130` の `immobile` で参照版の `oracle_is_mate == false` だけを移す。 |
| **GM06 統合** | `A/ordering.rs:243` `articles_23_31_32_repetition_prohibition_preserves_results_in_both_orders`。`(0,0)` の仲人だけが動ける歩の壁、白王の往復、その帰還手を禁止するR2の3手・R3の3/7/11手、E1両設定。`G/tests/no_legal_move.rs:55` と `G/tests/adjudication_history.rs:256` に**同じ壁、同じ棋譜、同じE1両設定**がある。後者はR3の2・3回目に残る手を `vec![帰還手]` と照合し、4回目の終局理由も検査する。内部版の独自部分は走査順比較と盤面復元。 | `G/tests/no_legal_move.rs:55` `article_23_3_r2_filtered_out_moves_cause_a_stalemate_loss`、`G/tests/adjudication_history.rs:256` `articles_23_and_31_r3_fourth_occurrence_removes_the_last_legal_move`、順序の代表は `A/ordering.rs:243`。失う検出力：すべての閾値での**テスト専用順序**との比較。公開裁定の閾値は失わない。 | **適用**。公開2件は残し、`:243` を禁止手を飛ばして全候補が尽きる代表1例に絞る。そこで `assert_orders` と盤面復元を残す。R2/R3の公開テストを逆に削らない。 |
| **GM07 統合** | `A/reference.rs:366` `articles_21_23_31_32_random_games_match_full_generation` の共有処理 `:37-55`。`:275` 付近では `!rules.e1` のときだけこれを呼ぶ。したがって `production_is_mate` がE1をfalseにした文脈と `production_has_no_legal_move` の文脈は同じ。**同一局面を同一の本番関数で2回裁定**して、異なる列挙値との等号に分解している。 | 同テスト `A/reference.rs:366`。失う検出力：なし。 | **適用**。本番から `Option<WinReason>` を1回得て盤面復元を1回確認する。参照側の `oracle_has_no_legal_move` と `oracle_is_mate` の観測は残し、元と同じ2つの真偽をその本番結果と照合する。乱数対局や独立した全件生成は削らない。 |
| **GM08 書き直し** | `A/fixtures.rs:62,89,134,169,336,688` の `articles_8_12_20_last_royal_capture_counts_all_remaining_royals`、`articles_11_12_15_royal_capture_jumps_over_uncapturable_blockers`、`article_30_p5_p6_forced_promotion_preserves_royal_capture`、`article_19_dead_pawns_and_lances_cannot_capture_a_royal`、`article_22_grace_counts_either_royal_and_ignores_dead_pieces`、`article_21_mate_handles_one_two_and_separated_royals_and_restores_position`、および `:851`。共通 `assert_last_royal`（`:24`）は内部の `mate::can_capture_last_royal` を直接呼ぶ。現在は**同じ問い・同じ戻り値の公開API** `Game::can_capture_last_royal`（`G/referee.rs:201-216`）がある。 | 保持先：各対象自身。失う検出力：なし。 | **適用**。固定局面・明示した期待真偽・独立の全件生成はそのまま、実測側だけ、同じ `MoveRules` を持つ `Game::from_position` の公開問い合わせにする。0・2・3王、先獅子、強制成りを省かない。大量標本を回す `A/reference.rs:60` まで各手で `Game` を再構築する提案ではない。 |
| **GM09 統合** | `G/tests/root_repetition.rs:483` `article_31_r1_key_filter_matches_exhaustive_classification_in_all_states` と `:504` `article_31_r1_classification_preserves_game_and_skips_unrepeated_history`。どちらも `classified_states()`（`:445` 付近）の**全状態**を再度構築し、同じ `game.repetition_root_moves()` を実行。`:504` の後半で繰り返す0手、7手、直接負けの状態もその標本に含む。 | `G/tests/root_repetition.rs:483`。失う検出力：なし。 | **適用**。`:483` の実測を `classify_preserving_game`（`:263`）に置き換え、`:504` にある「既出3回のキーなし」「したがって勝ち負け列とも空」という独立期待を該当標本へ移す。直接負けの手の明示期待は `:283` `article_31_r1_root_classification_follows_repetition_outcomes` に既にある。`:504` を削る。総当たりとの順序込み一致は残す。 |
| **GM10 書き直し** | `G/tests/illegal_move.rs:93,133` `article_27_4_r2_r3_reject_before_acceptance`、`article_27_1_rejected_moves_leave_the_game_state_unchanged`。`:68-90` の拒否前後比較は盤面・手数・キー列・合法手・状態を見るが、`Game::play` が拒否時に保存すると明記する**駒枯れ猶予や審判内部の履歴**の変化には気づかない。`:103,122` 付近の非空検査も、別の合法手が誤って落ちていても通る。 | 保持先：この2件。比較API自体には `G/referee.rs:300` `same_state_compares_the_complete_referee_state` がある。失う検出力：なし。 | **適用**。拒否前の `Game` を複製し、エラー値と `game.same_state(&before)` を検査する。`legal_moves()` の保証は別なので、禁止手がないこと、既知の `alternative` があること、その実受理を残す。`!is_empty()` は `contains(&alternative)` に替える。 |
| **GM11 書き直し** | `G/referee.rs:333` `same_state_distinguishes_real_histories_ending_at_the_same_position`。開始時対4手後なので、局面は同じでも**手数だけを比べる実装**で「実履歴を区別した」ことになってしまう。`:300` の人工的なキー列差は有用だが、実着手のこの盲点を埋めない。 | 保持先：`:333` 自身。失う検出力：なし。開始対4手の差は `:300` の `advanced` 対 `fresh` にもある。 | **適用**。同じ盤面から黒飛・白飛を別の中継升へ1回ずつ往復させた**同じ4手**の2局を作る。盤面・規則・状態・手数が一致し、キー履歴は異なり、`same_state` は偽、各自の複製とは真、とする。`:300` の猶予だけ・キー列だけを変える検査は削らない。 |
| **GM12 書き直し** | `G/tests/no_legal_move.rs:18` `article_23_2_unsafe_moves_still_count_as_legal_moves`。変形aは「香車の捕獲手が残る」という根拠なのに白の準備手の結果 `Ongoing` だけを見る。黒王 `(0,11)` からも白歩 `(1,11)` を取れるので、**香車の当該捕獲だけ欠落しても継続できる**。 | 保持先：なし。失う検出力：なし。 | **適用**。白の準備手の後、少なくとも黒香 `(1,10)→(1,11)` が `game.legal_moves()` に含まれ、公開APIで受理されることを確認する。変形bの「王を利きへ入れる実着手が受理される」は別なので残す。 |
| **GM13 一部削除** | `G/tests/exhaustion.rs:537` `article_22_8_and_9_material_determines_exhaustion_at_move_completion` 冒頭の `22_8_uncapturable_royals_draw` 4組。新しい `:401` `article_22_8_adjacent_royals_continue_until_capture_or_separation` は、死に駒なし・先手始動の周回だけでも**王／太子の同じ4組**について、隣接時継続→離れた直後の引き分けまで確認する。本番 `G/adjudication/exhaustion.rs:62-71` は現在の王駒数と双方の利きで決め、以前隣接したかを見ない。 | `G/tests/exhaustion.rs:401`。失う検出力：なし。任意開始局面で即時裁定しない契約は `G/tests/royals.rs:87` にも残る。 | **適用**。`:537` の最初の4組だけを除く。片側だけの死に駒、多数の死に駒、一段手前の歩、成歩／成香、双方に余分な駒、王駒2枚側の手番の例は同一視しない。 |
| **GM14 統合** | `G/tests/local_rules.rs:154` `article_32_e3_bare_side_threatening_a_royal_defers_the_loss` と `:177` `article_32_e3_threatening_either_of_two_royals_defers_the_loss`。いずれも裸王を `(5,4)→(5,5)`、脅かされた王駒を `(6,6)→(7,7)` と動かし、`Ongoing → BareKing`。E3の「有効駒3枚・相手王駒のどれかを取れるか」の同じ分岐（`G/adjudication/bare_king.rs:18-31,72-82`）。異なるのは第2王駒の有無・脅かされる駒種。 | `G/tests/local_rules.rs:177`。失う検出力：**全入力を移せば**なし。 | **適用**。`:177` に「王将1枚＋飛車2枚」の元の行を加え、王＋太子＋飛車の2行と同じ着手・結果で表駆動にする。前回保持されたE3の(a)(b)(c)のいずれも取り除かない。 |

### 規則コード・表記

| ID・分類 | 対象・根拠 | 保持先・失う検出力 | 推奨・適用方法 |
|---|---|---|---|
| **GM15 書き直し** | `R/tests.rs:8` `article_29_30_all_rule_codes_round_trip_through_text`。`Display` と `FromStr` はともに `R/code.rs` の `RuleCode::text` を使うため、例えば `P4` と `P5` の文字列を交換しても往復する。`ALL.len()==19` は同じコードを二重に載せた欠落を検出しない。 | 保持先：なし。失う検出力：なし。 | **適用**。`docs/rules/chu-shogi.md` 第29～33条に基づき、`("L0", L0)` から `("E3", E3)` までの提供19組を独立に列挙する。表から `ALL` の内容・正準順、各文字列→値と値→文字列、大文字小文字を検査。R0の拒否は `:485` の明文により残す。前回保持の「ALLの欠落検出」を取り去るのではなく強くする。 |
| **GM16 書き直し** | `N/usi.rs:527` `jitto_text_supplies_a_deterministic_legal_first_step_square`。空盤の獅子・飛鷲は同じ関数を2回呼び、候補のいずれかなら合格する。**常に最大密番号を選ぶ**処理でも通る。前回の根拠だった密番号未定義は、現在の `crates/minase-core/src/board/square.rs:108-112` の公開契約 `rank * 12 + file` と `N/usi.rs:97-103` により解消されている。古い判断は `docs/plans/archived/spec-first-tests/ledgers/d5.md:32-34` にある。 | 保持先：なし。失う検出力：なし。 | **適用**。現fixtureなら `(5,5)` の獅子は `(4,4)` 経由で `7g8h7g`、空盤の先手飛鷲は `(4,6)` 経由で `7g8f7g`。文字列全体を比較する。片方塞ぎは `7g6f7g`、角鷹は先手 `7g7f7g`・後手 `7g7h7g`。同じ関数の再呼出し、内部 `parse_square` による切り出し、書き手と同じ `square_to_text` からの期待値組立てをなくす。唯一の候補しかない隅の例は残す。 |
| **GM17 書き直し** | `N/sfen.rs:1160` `deferred_field_is_a_strictly_ordered_comma_list_that_round_trips`。`:1172-1185` は2順序を両方試し、**通った側を正解として採用**する。読み書きを一緒に降順にしても合格する。`N/sfen.rs:437` は密番号昇順を要求し、`7j=(5,2)` の29が `8c=(4,9)` の112より小さい。前回までのSU-2についてはGM16と同じ状況変化。 | 保持先：なし。失う検出力：なし。 | **適用**。`7j,8c` のみ受理し、両方の保留升と出力全文を検査。`8c,7j` は `PromotionDeferredNotStrictlyAscending { previous: (4,9), current: (5,2) }` と明示する。重複・空要素・不正升の拒否は残す。 |
| **GM18 書き直し** | `N/usi.rs:612` `public_text_rejects_an_unvalidated_move`。受理側の期待値 `:618` が、本番の `text` が成功時にそのまま返す `text_generated(position, legal)`。生成順の先頭を選ぶ必要もない。 | 保持先：同テスト。失う検出力：なし。 | **適用**。モジュールの公開例にある初期局面の `7i7h` に相当する `Move` を座標で構築し、`text(...)=Ok("7i7h")` とする。既存の空升からの入力と `Err(IllegalMove(invalid))` は必ず残す。 |
| **GM19 書き直し** | `N/usi.rs:305,315` `non_ascii_move_text_is_rejected_as_a_parse_error`、`move_strings_concatenate_square_names_without_separators`、`N/cecp.rs:249,327,413,452` `cecp_squares_cover_all_144_squares_and_correspond_to_usi_names`、`comma_separated_legs_parse_with_continuity`、`promotion_suffix_attaches_to_the_final_leg_only`、`null_move_input_is_rejected_by_the_notation_layer`。`is_err()` または `{ .. }` の箇所では、今の公開エラー型が運ぶ原因・位置を取り違えても通る。前回の「両表記は別実装なので残す」とは両立する。 | 保持先：各テスト自身。失う検出力：なし。 | **適用**。USI非ASCIIは `NonAscii`、空列・4升は `InvalidFieldCount { found: 0/4 }`、範囲外升は該当 `field` まで比較。CECPは `e6d6,` と `,d6e6` をそれぞれ `InvalidSquare { leg: 2/1, field: 1 }`、非最終レグの `+`・`=` は `InvalidSuffix`、`e6d6q` は `MalformedLeg { leg: 1 }`、`@@@@,f6e6` は `MalformedJittoInput` とする。複数の文法違反を含み優先順位が未規定な入力にまで原因の順序を固定しない。 |
| **GM20 一部削除** | `N/sfen.rs:1059` `lion_capture_field_accepts_dash_empty_and_non_mover_squares_only` の `:1104-1111`。`13a,0a,7m` は `:723` `square_names_follow_lishogi_coordinates_and_round_trip_all_144_squares` の `:754-763` と入力・エラーが同一。4欄／5欄の違いは `:449-474` の `fields[2]` の解析前には分岐しない。 | `N/sfen.rs:723`。失う検出力：なし。 | **適用**。`--` だけを `:723` の異常升名表に移し、`:1059` の末尾ループを削る。空升、非手番駒、手番駒、成獅子・生獅子の占有例は残す。 |
| **GM21 書き直し** | `N/sfen.rs:1239` `deferred_squares_must_hold_an_unpromoted_promotable_piece`。`:1253-1261` は広い `PositionBuild(_)` のみ。盤面を違う理由で拒否したり、不正な保留升でなく隣の升を報告したりしても成功する。`crates/minase-core/src/position/builder.rs:80-90` はエラーと失敗升を明記する。 | 保持先：なし。失う検出力：なし。 | **適用**。各不正入力とその内部座標を表にして `PositionBuild(InvalidPosition(InvalidPromotionDeferred { square }))` まで照合する。成功側は `ok.position().promotion_deferred()` と歩の単升集合を比較する。 |
| **GM22 書き直し** | `N/sfen.rs:1291` `extended_output_always_writes_five_fields_and_round_trips_all_state`。前回C29の保持対象であり削除しない。ただし現在の `rich_text` は手番が既定の `b`、検査は `write(parse(text)) == text` 一方向だけである。読み書きが対応して誤る場合や、復元操作が先獅子を落とす場合は検出できない。 | 保持先：同テスト。失う検出力：なし。 | **適用**。白手番、非既定手数、先獅子、保留を**同時に持つ独立に組んだ期待局面**を使う。現盤面を流用するなら先獅子は白駒の `7j` でなく黒銀の `8c`、保留を白銀の `7j` にして `… w 8c 4321 7j` とできる。正確な書出し、解析した手数、`restore_position()` と期待局面の一致を検査する。C35の保持先としても強くなる。 |

### 直前局面

| ID・分類 | 対象・根拠 | 保持先・失う検出力 | 推奨・適用方法 |
|---|---|---|---|
| **GM23 統合** | `P/material.rs:34,49` `article_5_9_full_pawn_stock_prevents_restoring_pawn_origin`、`article_9_missing_pawn_restores_both_unpromoted_and_promoted_forms`。既知の金の一歩捕獲では、復元した各候補から順適用した先は**すべて最初に用意した同一target**。`:36-44,51-63` は先に `checked(target)` して包含を調べた後、`round_trip`（`P/mod.rs:62-72`）内でも同一targetを再生成し、同じ包含を再検査している。`:64` の非空も直前の包含から従う。 | 各テスト自身の `checked(target)` と各候補の包含。失う検出力：なし。 | **適用**。順方向も残したいので、`round_trip` 呼出しを「既知の手を候補の複製に適用して `== target`」に替える。そのうえで逆生成は1つのtargetにつき1回。`:64` は削る。歩兵由来12枚・11枚の両側、生歩・成金・生金の区別は前回判断どおり残す。 |
| **GM24 一部削除** | `P/material.rs:75` `double_capture_respects_shared_origin_stock`。第2targetの `:131-147` は、13枚の歩由来を含む特定局面の不在と、全回答の歩＋成金が12枚以下を検査する。直前の `checked` は全回答について独立に出自を数え、歩の上限12を既に検査する（`P/mod.rs:147-185`）。一方、この第2targetに**何も返さない**誤りでも今の末尾は通る。 | 同テスト `:96-116` の不足2枚側、および `:130` の `checked`。失う検出力：なし。 | **適用**。上限の再検査を削り、不足1枚側では「経由升だけに白歩を復元、到達升は空、追加した歩は盤上に残る」既知の直前局面が返ることを検査する。不足2枚側の不成・成駒4組は残す。 |
| **GM25 一部削除** | `P/promotion.rs:36` `article_17_18_newly_promoted_and_already_promoted_are_distinct_predecessors`。`:47` の `round_trip` は既に歩の包含、全回答の一意性、正しい順方向辺を検査する（`P/mod.rs:41-53,62-72`）。`:48` の歩がちょうど1個は重複。`:49-50` は同じ成金到達局面を再び逆生成する。`:55` の生金は不成で動いても目標の**成**金にならず、全回答の辺の検査が既に排除する。 | `P/promotion.rs:36`。失う検出力：なし。 | **適用**。歩の成りからの `round_trip` を1回残し、同じ結果に対して成金の `contains(&gold)` を1回検査する。成金の順適用を残すなら、同一targetへの一致だけを検査し逆生成は繰り返さない。 |
| **GM26 統合** | `P/promotion.rs:89` `p1_restores_mover_and_captured_deferred_bits_independently`。`:107-128` では移動元・捕獲升の保留4通りで `round_trip` し、各手をもう一度順適用し、最後に**4つの到達局面が同じ**ことを表明する。必要なのは、その1局面から4種類すべてを返すこと。`:119-120` の無関係な保留まで消した候補は、有効な順方向辺を持たない。 | 同テスト、`P/mod.rs:32` の全回答の辺の検査。失う検出力：なし。 | **適用**。手番白、`to` に黒飛、無関係な黒歩の保留だけ残るtargetを直接組む。1回の `checked` の結果に4種類のpredecessorが**すべて**含まれると検査。各順適用を残す場合もこの固定targetと比べる。`targets` と同じ `wrong` の4回検査は不要。 |
| **GM27 一部削除** | `P/deferred.rs:8` `p2_restores_expired_waiting_and_new_entry` の `:33-38`、`:61` `p2_p5_preserves_pawns_and_restores_one_waiting_piece` の `:82`、`P/promotion.rs:133` `p5_restores_only_pawn_deferral_and_keeps_unrelated_bits` の `:144-145`、`P/lion_state.rs:9` `article_15_lion_capture_restores_previous_records` の `:35`。同側のP2待機2個は `P/mod.rs:188-205` の上限違反。前者の配置には相手の待機を置ける捕獲升もない。無関係な歩の保留が消えた2例は `P/mod.rs:45-55` が要求するtargetへの合法辺がない。最後の例は生の相手獅子を記録升にするため `P/mod.rs:207-218` の集合A違反。 | 各対象自身から呼ぶ `checked` とその肯定側の包含。失う検出力：なし。 | **適用**。指定した否定assertと、それだけのための局面構築だけを削る。`:8` の「待機なし、aのみ、bのみ」、`:61` の「永久保留2個＋待機あり／なし」、先獅子の有効な3通りは残す。前回C25が別テストの保持先に指定した `P/lion_state.rs:41` のループには触れない。 |
| **GM28 一部削除** | `P/completeness.rs:35,42,49,56` の `predecessor_completeness_standard`、`predecessor_completeness_l1_l2_l3`、`predecessor_completeness_l4_p1`、`predecessor_completeness_p2_p5_p6` と `A/reference.rs:60` `articles_8_22_31_function_results_match_full_generation`。`crates/minase-core/src/test_util.rs:17-18,36-55` で `bench[0]` は初期局面、乱数2局も**どちらも0手目に初期局面を採る**。前者では明示した初期局面も足し、同一規則の同一開始点の全辺を4度、後者では初期局面を3度比較する。 | 各対象自身の最初の同一局面。失う検出力：なし。 | **適用**。規則ごとに局面の初出順を保ったまま重複を除き、初出局面だけ既存の全辺ループに渡す。規則間では共有しない。8件の `#[ignore]` の構成、異なる標本、段階手が現れた検査は保持する。 |
| **GM29 一部削除** | `P/lion_movement.rs:77` `article_11_falcon_and_eagle_all_special_moves_for_both_sides`。飛鷲は `df=-1,+1` を回るが、`:94-104` 付近の `(from, None, vec![])` のじっとだけは `first` も `second` も使わない。`fixture(color, kind, from, &[])` と `Move { from, mid: None, to: from, promote: false }` が左右で完全に一致する。 | 同テストの各色・駒種1回のじっと。失う検出力：なし。 | **適用**。じっとの行だけを方向ループの外へ移す。先後の向き、左右の直行跳び、経由捕獲、居喰いは方向に依存するので両側を残す。 |

### 条番号による追跡

**GM30 — 書き直し（命名のみ）。** 次のテストは規則の具体的な分岐を期待値にしているが、現行名に条番号がない。これは汎用のSFEN文法試験や、全列挙用の手動コマンド名まで機械的に改名する提案ではない。

| 対象 | 現在のテスト名 | 付ける根拠 |
|---|---|---|
| `P/deferred.rs:8,43,61,87,109` | `p2_restores_expired_waiting_and_new_entry`、`p2_restores_waiting_on_moving_piece`、`p2_p5_preserves_pawns_and_restores_one_waiting_piece`、`p5_deferred_pawn_promotion_at_last_rank_has_its_predecessor`、`p2_restores_waiting_on_either_of_two_captured_pieces` | 第30条P2・P5 |
| `P/promotion.rs:59,89,133,152` | `p6_rejects_unpromoted_pawn_on_last_rank`、`p1_restores_mover_and_captured_deferred_bits_independently`、`p5_restores_only_pawn_deferral_and_keeps_unrelated_bits`、`p2_capture_with_another_enemy_piece_waiting_has_its_predecessor` | 第19・30条、または第30条 |
| `P/lion_state.rs:77` | `l2_allows_recapture_of_just_promoted_kirin` | 第15条7項・第29条L2 |
| `P/material.rs:75` | `double_capture_respects_shared_origin_stock` | 第5・9・12条 |
| `G/tests/self_play.rs:198` | `deterministic_random_r2_self_play_never_forbids_captures_or_promotions` | 第27・31条R2 |
| `N/sfen.rs:1202` | `deferred_field_requires_p1_p2_or_p5_and_round_trips_for_each` | 第30条P1・P2・P5。表記一般でなく規則別の受理条件を検査する。 |
| `R/tests.rs:191` | `rule_set_display_includes_all_four_base_groups` | 第33条の基本4群とプリセット表示 |

保持先：各テスト自身。失う検出力：なし。**推奨：適用**。上記の名前に `article_30_`、`articles_15_7_and_29_` 等を付ける。GM24・26・27と同じ関数は本文変更時にまとめて改名する。過去の計測結果に記録された当時のテスト名は書き換えない。

## 3. 精査したが候補なしのファイル

以下は、`#[test]` のある30ファイルのうち、**そのファイル自身のテスト**に上記の編集候補がないもの。保持先として登場するだけのファイルを含む。

- `crates/minase-core/src/game/tests/adjudication_history.rs` — 実着手により11／12手、3／4回目、反復負けと詰み、R3とE1の境界を区別する。GM02の移植先。
- `crates/minase-core/src/game/tests/repetition.rs` — 実着手のカウンタ・不可逆手・キーと、仮想着手による詰み回避は別の契約。
- `crates/minase-core/src/game/tests/royals.rs`
- `crates/minase-core/src/game/tests/win.rs` — 特に `:212` の投了は前回C20どおり保持。外部棋譜の差し替えに依存しない。
- `crates/minase-core/src/predecessor/tests/input.rs` — `:157` が前回C37の提案と異なり `checked` を使うことは確認したが、当該3種類の**入力target**について返却集合全体を同等に検査する別テストは確認できず、今回は重複と断定しない。
- `crates/minase-core/src/predecessor/tests/movement.rs`
- `crates/minase-core/src/predecessor/tests/oracle.rs` — 有限集合に制限した厳密な逆像の一致は、単一の既知predecessorの包含より強い。
- `crates/minase-core/tests/lishogi_replay.rs` — 実棋譜の各手の受理・途中終局の不在・最終結果を外部記録と照合する層3。単に `replay_count > 0` を検査するテストではない。
- `crates/minase-core/tests/predecessor_search.rs` — 公開API越しに拡張SFENを入出力し、2段の逆探索で初期局面を発見する代表1件。`docs/plans/archived/predecessor-generator.md:532-535` がこの境界を明示する。1段の包含や単体のSFEN往復だけで置き換えない。

## 4. その他の問題・保持判断

- **規則セットの欠落エラー。** `R/assembly.rs:115-126` は不足群を獅子→成り→反復→駒枯れの順で返す。`R/tests.rs:37` は獅子不足と反復不足を実入力で作るが、成り不足と駒枯れ不足は作らない。`:197` はエラー値を直接作って表示するので代替にならない。`[L0,R1,E0]`、`[L0,P0,R1]` を既存表に足す価値がある。
- **外部入力の境界。** `R/parse.rs` は要素周囲の空白を許さない契約だが、`R/tests.rs` に空文字、空要素、前後空白、小文字の個別コード列の代表例がない。`N/sfen.rs:1116` では手数 `10000` は仕様上限超過であって `u32` の桁あふれではない。手数欄自体の桁あふれを表に1例加えたい。CECPの `InvalidSquare { leg, field }` には、第2レグ・第2升で非ASCIIまたは過長の段数字を与える例が有用。
- **終局後の操作。** `G/referee.rs` は `play` だけでなく `resign` と `agree_draw` にも終局後の `GameAlreadyOver` を約束する。`G/tests/illegal_move.rs:28` は終局後の `play` だけ。既に確定した結果を投了や合意で上書きできないことを、同じ終局fixtureで検査できる。
- **全件生成の参照版は一括削除しない。** `A/oracle.rs:344-374` の `oracle_record_move` は本番と同じR1履歴・R2/R3記録を使うので、その一致を「反復実装全体の独立検証」とはみなせない。一方、全件生成で求める捕獲・攻撃と本番の疑似利き／駒別生成は別経路である。`docs/measurements/referee-adjudication-movegen/referee-adjudication-movegen-driver-cost/mutation-results.json` には、駒枯れ猶予を疑似利きで誤判定する変更を `A/fixtures.rs:297` **だけ**が検出した記録がある。「フェーズ1の参照」と書かれているだけで陳腐化とはしない。
- **前回見送りのUSI重複。** `N/usi.rs:464` の相手駒経由 `6f5e6d` が `:379` と同じなのは現在も事実。ただし前回 `protocol.md` がこのassertを特定して保持しており、入力・分岐・保持先に状況変化を確認できないため再提案しなかった。GM16の密番号契約の確定とは別件である。
