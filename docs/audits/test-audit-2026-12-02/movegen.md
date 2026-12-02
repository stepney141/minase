# テスト監査の候補：合法手生成・利き・盤・駒・局面（MG）

[2026年12月2日のテスト監査](../test-audit-2026-12-02.md)のうち、合法手生成・利き・盤・駒・局面の範囲の候補の全一覧である。
行番号は基準コミット `0d955818` のものである。

## 1. 対象件数

**`#[test]` は172件、テストを含むファイルは25本**だった。すべてユニットテストで、この範囲に `#[ignore]` はない。doctest は件数に含めていない。

| この範囲 | 件数 | テストを含むファイル数 |
|---|---:|---:|
| `crates/minase-core/src/movegen/` | 130 | 12 |
| `crates/minase-core/src/attacks/` | 2 | 1 |
| `crates/minase-core/src/board/` | 7 | 2 |
| `crates/minase-core/src/piece/` | 6 | 2 |
| `crates/minase-core/src/position/` | 26 | 7 |
| `crates/minase-core/src/rng.rs` | 1 | 1 |
| **合計** | **172** | **25** |

`crates/minase-core/Cargo.toml:35` の自己開発依存が `invariants` を有効にする。着手、取消し、ヌルムーブ、ヌルムーブ取消しは `crates/minase-core/src/position/make_move.rs` の `assert_invariants` を通り、`validate` は `crates/minase-core/src/position/validate.rs:171-176` で両キーを再計算する。これとは別に、`PositionBuilder::finish` はフィーチャによらず検査する。

以下の「根拠」はソースと規範文書で確認した内容、「失う検出力」と誤実装の例は静的な判断である。編集、テスト実行、変異実験は行っていない。

## 2. 候補

### 旧実装との照合を公開契約に置き換えるもの

**MG01｜統合｜適用**  
**対象：** `crates/minase-core/src/movegen/tests/pawn_batch.rs:97` `pawn_batch_matches_reference_in_all_rules_and_both_sides`、`crates/minase-core/src/movegen/tests/properties.rs:604` `quiet_generation_matches_reference_in_all_rule_variants`、`crates/minase-core/src/movegen/tests/search_captures.rs:215` `captures_match_reference_in_all_rule_variants`。  
**根拠：** 3件とも同じ `rule_variants()`、bench局面、規則別の固定シード局面を使う。後二者の捕獲列と非捕獲列の旧実装比較は、前者が `pawn_batch.rs:43-62,97-109` で**両手番**に対して実施する比較に含まれる。ただし `search_captures.rs:231-235` の疑似利きの和は、単なる合法捕獲列からは導けない。先獅子で取れない升も疑似利きには含むためである。  
**保持先：** `crates/minase-core/src/movegen/tests/pawn_batch.rs:97` を書き換えた両手番の契約テスト。捕獲と非捕獲の部分列の作り方は `crates/minase-core/src/movegen/tests/properties.rs:116,432-450`、疑似利きの和は `crates/minase-core/src/movegen/tests/search_captures.rs:202` に既存の独立な基準がある。  
**失う検出力：** 旧版と同じであること自体。そのまま全手列を正とするだけでは、全手列と専用列が一緒に順序を誤る変更には弱くなる。  
**適用方法：** 両手番のテストに3件の局面を集約し、全手列を経由升捕獲・到達升捕獲の有無で分けて、専用列と**順序・重複込み**で比較する。各対象マスクについて、公開の `piece_control` から通常駒の疑似利きの和を求め、`collect_ordinary_capturers` の戻り値と比較する。`emit_ordinary_captures` の出力は、通常駒か否かを規則上の特殊3種で判別し、公開捕獲列を対象升で絞った列と駒コード・捕獲升まで比較する。製品の `ORDINARY_KINDS` を期待値側には使わない。絶対順は `crates/minase-core/src/movegen/mod.rs:112-125` の契約から導いた小局面で別に固定する。そのうえで後二者と `properties.rs:652` `generation_before`、`:670` `piece_generation_before` を除く。MG02と一緒に適用する。

**MG02｜書き直し｜適用**  
**対象：** `crates/minase-core/src/movegen/tests/pawn_batch.rs:113` `pawn_batch_preserves_board_edges_and_destination_occupancy`、`:135` `pawn_batch_preserves_sente_lion_restrictions`、`:168` `pawn_batch_preserves_deferred_and_forced_promotion`。  
**根拠：** `:126,161,199` の `assert_matches_before` は、歩兵の規則を旧生成器に問い合わせ、非公開の `OrdinaryCapturer` の4フィールドも `collect_before` と比較する。特に盤端テストは全144升を回すが、正解の手を1手も自分で指定しない。前方にしか遮蔽を置かないため、仲人が後退する側の自駒・敵駒という対照もない。  
**保持先：** 上記3件をそのまま保持。標本全体での順序とマスク別の出力はMG01。  
**失う検出力：** なし。公開されない候補の内部表現の違いは検出しなくなる。  
**適用方法：** 盤端は第7条・第9条に基づき、歩は前、仲人は前後について、盤外・空・自駒・敵駒から期待する捕獲先と非捕獲先を作る。対象駒の起点で絞り、仲人の後方にも遮蔽を置く。先獅子では記録の有無に応じた歩の捕獲列と、合法手が消えても疑似利きには獅子升が残ることを分ける。成りでは既存の両色の `promotes` の列を残す。旧版との比較を除き、条文に対応する3件の名前にも条番号を入れる。

**MG03｜統合｜適用**  
**対象：** `crates/minase-core/src/movegen/tests/attackers.rs:229` `ordinary_attackers_match_reference_in_all_rule_variants`。  
**根拠：** `:176-225,258` 以降に、変更前の通常駒・特殊駒の逆引きが残る。特に後者は本番 `crates/minase-core/src/movegen/control.rs` の `special_attackers_to` と同じ、獅子・角鷹・飛鷲ごとの逆走査である。一方、公開契約は `control.rs:58-74` の「仮想占有のもとでその升へ利く実在の自駒の集合」で、旧走査法を要求しない。  
**保持先：** `crates/minase-core/src/movegen/tests/attackers.rs:48` `attackers_to_by_matches_piece_control_on_reference_positions` と `:76` `attackers_to_by_respects_real_and_virtual_blockers`。前回保持のこの2件は消さない。  
**失う検出力：** 現状の `:48` のまま削ると、標準以外で採った局面、3個に1個を除いたマスク、空升が結果に紛れ込む誤りに対する検査を失う。  
**適用方法：** `:229` の局面とマスクを `:48` へ移す。`:17-41` を、実在し仮想占有にも残る指定色の各駒について、**公開の** `Position::piece_control_with_occupancy` から期待する `Bitboard` を作り、戻り値全体と比較する形にする。現在のように実占有の各升だけの所属を比較しない。`:76` の「実際には空の仮想遮蔽」は残し、両 `*_before` を削る。

**MG04｜一部削除｜適用**  
**対象：** `crates/minase-core/src/movegen/tests/gives_check.rs:73` `article_8_gives_check_matches_post_move_legal_capture_reference`、`:568` `article_8_check_context_distinguishes_unrelated_moves_from_blockers`、および `:25` `assert_generated_check` を使う条文テスト。  
**根拠：** `:39,87,584` では製品だけでなくテスト内の旧王手判定 `gives_check_before` にも正解を要求する。`:486-565` の旧判定は残存王駒数で分岐し、旧版の占有更新や捕獲探索まで保守している。これとは独立に `:50-70` は、着手後に全残存王駒を一手で取れるかを合法手から調べている。  
**保持先：** 同ファイル `:73` の合法捕獲による照合、`:184` 以下の手で定めた真偽、`:568` の同一 `CheckContext` の再利用。  
**失う検出力：** なし。旧版の検証専用コードだけの破損は検出しなくなる。  
**適用方法：** 3か所の `gives_check_before` のassert、同関数、`can_capture_all_royals_before` および専用importを除く。着手前の `gives_check` と実際に着手した後の `is_in_check` は別の製品入口なので残す。`:100` の `compared > 0` は直後の `checks > 0` が含意するため別assertは不要。

**MG05｜統合｜適用**  
**対象：** `crates/minase-core/src/movegen/tests/gives_check.rs:225` `article_8_existing_slider_check_continues_unless_the_move_blocks_it` と `:568` `article_8_check_context_distinguishes_unrelated_moves_from_blockers`。  
**根拠：** 駒4枚の升・色・種類がすべて同じで、横行 `(4,4)` の行先 `(3,4)` と `(5,4)`、期待する `true,false` も同じ。`:568` は3手目とコンテキストの再利用、`:225` は公開の単発判定と適用後の判定も見る点のみ異なる。  
**保持先：** `crates/minase-core/src/movegen/tests/gives_check.rs:568`。  
**失う検出力：** なし。  
**適用方法：** `true,false,true` の3候補を一つの表に置き、同じコンテキストで続けて評価しつつ、各行で公開の単発判定、合法性、着手後の `is_in_check` と照合する。`:225` を削る。共通補助 `:37-38` の「同じ候補で2回」はこの冷・温両状態と異なる候補の検査へ集約できる。

**MG06｜書き直し｜適用**  
**対象：** `crates/minase-core/src/movegen/tests/gives_check.rs:184` `article_8_moved_piece_gives_direct_check`。  
**根拠：** 飛車 `(5,2)` と相手王 `(5,8)` は初めから同じ筋で、間に駒はない。`(5,4)` へ指す前も後も王手であり、「動かした駒が新たに直接王手を掛ける」を「既存の王手が続く」と区別できない。後者には `:252` `article_8_attacking_slider_can_move_away_along_the_same_line` がある。  
**保持先：** 同ファイル `:184` の書き直しと `:252`。  
**失う検出力：** 現行の「同じ線上で**近づく**」事例を消す場合のみ、その配置が失われる。  
**適用方法：** 飛車を `(3,4)` に置き、`(5,4)` へ横移動して初めて `(5,8)` の王に利く手を使う。既存の近づく例も要る場合は `:252` の同一線上の表に移す。

**MG07｜書き直し｜適用**  
**対象：** `crates/minase-core/src/movegen/tests/gives_check.rs:610` `attack_dependencies_bound_all_occupancy_changes`。  
**根拠：** `:616` 付近で試験する変更箇所そのものを非公開の本番表 `attack_dependencies(royal)` の補集合から選ぶ。表が全面を返せば常に同じ占有同士を比較する。逆に表を捨てて公開APIの挙動を保った実装ではコンパイルできない。  
**保持先：** 同ファイル `:610` の書き直し、キャッシュを実際に使う `:568`、線外の獅子跳びを扱う `:590` `article_12_check_context_tracks_lion_jumps_outside_the_rays`。  
**失う検出力：** 幾何だけから作った範囲外を反転するテストに置いただけでは、キャッシュに使う表だけが過小な誤りを検出しない。  
**適用方法：** 逆引きが変化しない性質は、座標から独立に「8本の直線にも距離2以内にもない升」を選んで検査する。キャッシュ表の過小化は、線上の遮蔽の除去・追加、経由捕獲、線外の獅子の出入りを、共有コンテキストの結果と実着手後の結果で比較する。表が大きすぎるだけの性能差は不合格にしない。

**MG08｜書き直し｜適用**  
**対象：** `crates/minase-core/src/movegen/tests/attackers.rs:113` `piece_control_covers_fixed_sliding_and_two_stage_destinations`、`:146` `piece_control_with_occupancy_accepts_a_hypothetical_piece`、`:170` `piece_control_rejects_empty_square`。  
**根拠：** `:138-141` の右辺は、左辺の `Position::piece_control` がまさに同じ引数で呼ぶ内部関数である（`crates/minase-core/src/movegen/control.rs:45-55`）。残りの獅子のassertは前方2升だけで、例えば横の跳びを失っても通る。飛車の両テストも線端4升だけを見る。`:169` はdocが約束していない英語のpanic文言を固定する。  
**保持先：** 上記3件の公開APIテスト。  
**失う検出力：** なし。panic文言の編集だけでは失敗しなくなる。  
**適用方法：** 獅子は `(6,6)` の距離1・2の全24升、飛車は左右の盤端と前後最初の遮蔽を含む線分の和を独立に作って完全一致させる。実在駒の入口と空升からの仮想駒の入口は両方残す。空升の試験は局面構築後、`piece_control` 呼出しだけを `catch_unwind` で囲む。

### 条文テストの検出力と重複

**MG09｜書き直し｜適用**  
**対象：** `crates/minase-core/src/movegen/tests/legality.rs:69` `article_27_legality_and_checked_application_match_full_generation`。  
**根拠：** `:85-88` は `generated_legality` が手番をチェックし、さらに駒1枚分を再生成して全手への所属を調べる。特殊駒については製品の `is_legal_move` も同じ `generate_moves_from` と `contains` を呼ぶ（`crates/minase-core/src/movegen/mod.rs:246-268`）。一方、`:100` 付近の `try_make_move(...).is_ok()` は、拒否時に**どの手**を返したか確認しない。`IllegalMove` の公開契約は「拒否した候補そのもの」（`crates/minase-core/src/movegen/checked.rs:9-13,49-55`）。  
**保持先：** 同ファイル `:69`。駒1枚生成の要素・順序・重複は `crates/minase-core/src/movegen/tests/piece_generation.rs:46` `piece_generation_matches_full_generation_in_order_for_all_rules_and_sides`。  
**失う検出力：** なし。  
**適用方法：** 乱択照合では一度生成した全手列への所属を正として、`is_legal_move` と `try_make_move` を個別に照合する。後者は `Ok(())` または `Err(IllegalMove(candidate))` と完全一致させる。受理後の局面、拒否時の不変性は残す。`:124,154,314` の固定例で生成側も検査する場合は `generated_legality` ではなく公開の全件生成を使い、補助を除く。

**MG10｜統合｜適用**  
**対象：** `crates/minase-core/src/movegen/tests/lion_capture.rs:605` `article_15_1_and_2_igui_depends_on_the_lion_square_foot` と `:628` `article_15_1_and_2_first_stage_capture_depends_on_the_lion_square_foot`。  
**根拠：** 両者とも同じ3駒種で飛車による先獅子を成立させ、`mid == lion_square` の分岐（`crates/minase-core/src/movegen/lion_capture.rs:152-166`）に入る。第1段階の直後に足を判定することが共通の保証。第2段階で元へ戻るか別升へ行くか、および「獅子升でなく最終升だけに利く銅」の配置には区別する価値がある。  
**保持先：** 同ファイル `:628` を第15条1・2項の表駆動テストにする。  
**失う検出力：** なし。  
**適用方法：** 各駒種につき、居喰いなら銅 `5b/5c/なし`、それ以外なら `5b/6a/なし` の全行と現行の期待値を残す。足の有無と2段階目の違いを同じ行に表示する。前回保持した第15条の解釈や複数獅子のテストは対象外。

**MG11｜一部削除｜適用**  
**対象：** `crates/minase-core/src/movegen/tests/lion_capture.rs:517` `article_14_1_an_adjacent_lion_can_be_captured_unconditionally`、`:796` `articles_16_1_and_16_4_tsukegui_captures_a_footed_lion`。  
**根拠：** `:530` の `stop` は同じ局面のまま `:535` の `play` へ、`:802` の `tsukegui` も同様に `:812` へ渡る。`play` 自身が `:131-134` で `assert!(is_generated(...))` を実行した後に適用する。条文や分岐が似ているというより、同じ局面・手・生成・直接判定を2回実行している。  
**保持先：** 同ファイル `:517` の `:535`、`:796` の `:812`。  
**失う検出力：** なし。  
**適用方法：** `:530,802` の2行だけ除く。居喰い形、禁止される直接跳び、着手後の取り返しは残す。

**MG12｜書き直し｜適用**  
**対象：** `crates/minase-core/src/movegen/tests/lion_moves.rs:41` `article_11_1_falcon_has_four_forward_actions`、`:327` `article_12_8_lion_igui`。  
**根拠：** `:73-78` の「2件かつ経由升なし」は、同じ前方1升の手が2回出て2升跳びが欠けても通る。`:351-359` の「隣接2駒に対する居喰いが2件」も、一方の駒への居喰いの二重出力と他方の欠落を区別できない。  
**保持先：** いずれも同じテストを強める。  
**失う検出力：** なし。  
**適用方法：** 前者は `(6,6)→(6,5)` と `(6,6)→(6,4)` の経由なし・不成を各1手、後者は `(6,5)` と `(7,6)` をそれぞれ経由して元に戻る手を各1手と比較する。順序が主題でなければ、多重度を失わない整列列で比較する。

**MG13｜書き直し｜適用**  
**対象：** `crates/minase-core/src/movegen/tests/pieces.rs:260` `article_10_7_horned_falcon_moves` と `:275` `article_10_8_soaring_eagle_moves`。  
**根拠：** 独立に求めた直接到達先集合に加え、`:269,284` で総数41・38と `mid.is_none()` を確認する。しかし「じっと1手の代わりに普通の手を1手重複」でも、到達先集合、総数、`mid` はすべて一致する。前回保持した条文由来の到達先は正解として利用できる。  
**保持先：** 上記2件。`crates/minase-core/src/movegen/tests/lion_moves.rs:167` `article_11_6_jitto_is_generated_exactly_once` の専用例は残す。  
**失う検出力：** なし。  
**適用方法：** 現在の独立な `ray_squares`・`step_squares` の和をすべて直接の不成手に変換し、じっとを1手だけ加える。生成列と多重度込みで比較し、総数のリテラルと経由なしassertを置き換える。28駒の独立期待集合を廃止する提案ではない。

**MG14｜書き直し｜適用**  
**対象：** `crates/minase-core/src/movegen/tests/promotion.rs:223` `article_19_2_unpromoted_pawn_on_last_rank_is_immobile`。  
**根拠：** 最奥段へ不成で進め、相手の応手後にその升からの手が空かだけを見る。歩を盤外へ消してしまい、整合した空升を作る誤りでも「その升からの手は空」は真になる。第19条2項が扱うのは**盤上に残った未成歩兵**である。  
**保持先：** 同ファイル `:223`。  
**失う検出力：** なし。  
**適用方法：** 生成前に `piece_at(msq(6,1)) == PieceCode::new(Color::Black, PieceKind::Pawn)` を加えたうえで、同じ升から着手がないことを残す。前回C05が保持先にした保証を、このテスト自身で観測できるようにする。

**MG15｜書き直し｜適用**  
**対象：** `crates/minase-core/src/movegen/tests/properties.rs:622` `article_17_quiet_generation_never_promotes_an_already_promoted_piece`。  
**根拠：** 敵陣直前に成金・成飛車・成龍王を置くが、非空かつ全要素が不成なら成功する。誤って**敵陣に入る手だけを丸ごと出さない**場合、後方の非捕獲手で通る。非捕獲専用生成は全手生成とは別に成駒を判定する（`crates/minase-core/src/movegen/generate.rs:140-159`）ため、全手生成側の再成禁止テストだけでは代替できない。  
**保持先：** 同ファイル `:622`。  
**失う検出力：** なし。  
**適用方法：** 3例とも `(6,5)→(6,4)` の不成がちょうど1手、成りが0手であることを要求する。他の到達先にも成りがないという現在の全称検査は残す。

**MG16｜書き直し｜適用**  
**対象：** `crates/minase-core/src/movegen/tests/lion_capture.rs:570` `articles_14_5_and_15_1_an_eagle_may_capture_two_lions_and_triggers_senjishi`。  
**根拠：** 飛鷲で `5e` と `4f` の獅子を取り、続く `9j→9d` を禁止することだけで記録を観測する。標準規則のこの分岐は先獅子の記録があれば発動し、記録升が `5e` でも `4f` でも同じ結論になる。一方、`crates/minase-core/src/position/lion_trigger.rs:10-19` と `position/make_move.rs:143-148` は2枚なら**到達升**を記録すると明記している。  
**保持先：** 同ファイル `:570`。  
**失う検出力：** なし。  
**適用方法：** `play` の直後に `position.lion_capture_square() == Some(msq(4,'f'))` を確認する。次の取り返しが禁止される既存の検査も残す。最初の捕獲を記録する誤りと、記録は正しいが禁止を適用しない誤りを別々に検出できる。

### 盤・駒・局面の候補

**MG17｜統合｜適用**  
**対象：** `crates/minase-core/src/piece/code.rs:181` `kind_round_trips_constructible_codes`。  
**根拠：** 生駒と番兵の `kind()` は `crates/minase-core/src/piece/tests.rs:141` `piece_codes_are_injective_over_owner_kind_and_promotion` でも同じ構築子・復号を通る。ただし `piece/tests.rs:145-159` は `new` が `None` の時点で `continue` するため、成駒専用8種は成駒としての単射検査にも入らない。`:181` をそのまま削るだけでは不適当。  
**保持先：** `crates/minase-core/src/piece/tests.rs:141`。  
**失う検出力：** 以下の移植後はなし。  
**適用方法：** 未成と成駒の構築を独立した二つの `if let` にし、各コードについて色、駒種、成否、他コード・番兵との区別を確認する。その後 `code.rs:181` を消す。前回保持した単射テストを強める統合である。`code.rs:169` `kind_decodes_every_byte` は残す。構築できない値まで256欄を検査することを `docs/plans/archived/movegen-speedup-3.md:300-305` が別に要求している。

**MG18｜一部削除｜適用**  
**対象：** `crates/minase-core/src/piece/tests.rs:72` `promotion_pairs_match_article_9_table_and_demotion_is_inverse`。  
**根拠：** 成り対応18組の `:99` で `base.can_promote()` を確認し、`:103-107` で**同じ18種を含む全駒種**に対して `kind.can_promote() == in_table` を確認する。実装も `crates/minase-core/src/piece/kind.rs:212-214` の同じ入口である。  
**保持先：** 同ファイル `:72` の `:103-107`。  
**失う検出力：** なし。  
**適用方法：** `:99` だけを除く。18組の成り先・成り元の値、表にない駒種への否定、コードに変換しての所有者保存は残す。

**MG19｜一部削除｜適用**  
**対象：** `crates/minase-core/src/position/tests/placement.rs:10` `builder_places_any_piece_on_any_square` の `:36`、`position/tests/setup.rs:16` `shuffled_setup_preserves_fixed_ranks_multisets_bishop_parity_and_rotation` の `:70`、`position/tests/validate.rs:7` `validate_rejects_corrupted_zobrist_values` の `:10`（後二者も `crates/minase-core/src/` 以下）。  
**根拠：** 配置テストは `finish().unwrap()` 直後、シャッフルと `Position::initial()` はいずれも `crates/minase-core/src/position/setup.rs:36-37,66,101` の `from_setup_ranks` 経由で同じ `finish()` を通った後である。`crates/minase-core/src/position/builder.rs:106-110` は `validate()` 成功時だけそのまま局面を返す。間に局面への書込みはない。  
**保持先：** 上記の配置・シャッフル・破損拒否テストの残部、および `crates/minase-core/src/position/tests/builder.rs:16` `builder_finish_rejects_corrupted_zobrist_values`。  
**失う検出力：** なし。`invariants` を無効にしてもこの重複は成り立つ。  
**適用方法：** 指定した成功側の検査3か所だけ消す。`validate.rs:13-19` の破損拒否は残す。`builder.rs:8` の `set_lion_capture_preserves_consistent_incremental_zobrist_values` は **`finish` 後に状態を変える**ので対象外。前回C22の保持判断も変えない。

**MG20｜書き直し｜適用**  
**対象：** `crates/minase-core/src/position/tests/placement.rs:10` `builder_places_any_piece_on_any_square` の拒否側 `:40-63`。  
**根拠：** コメントは「拒否され状態を変えない」とするが、3回の `put` のエラーを比較したところで終了する。元の黒王を白王で上書きしてから `SquareOccupied` を返しても、この部分は検出しない。  
**保持先：** 同ファイル `:10`。  
**失う検出力：** なし。  
**適用方法：** 各拒否ケースの後に `finish()` した局面を、黒番で `(4,4)` に黒王だけを直接置いた期待局面と比較する。別々の失敗が互いの破壊を打ち消さないよう、3ケースは同じ初期状態から独立に行う。成功側の全144升×全コードは残す。

**MG21｜書き直し｜適用**  
**対象：** `crates/minase-core/src/position/tests/setup.rs:16` `shuffled_setup_preserves_fixed_ranks_multisets_bishop_parity_and_rotation`。  
**根拠：** `:28-43` の段別個数は `PieceCode::kind` だけで数える。`:58-65` の回転は「実際の駒の反対色」を期待するので、一対の駒を双方とも反対側の所有者に替える誤りは、駒種個数と回転の両方を満たす。`:68-69` は公開アクセサで検証できる状態の非公開フィールドを読む。  
**保持先：** 同ファイル `:16`。根拠は `docs/adr/shuffle-the-first-three-ranks-within-each-rank-for-zero-self-play-start-positions.md` の「決定」。  
**失う検出力：** なし。  
**適用方法：** 元の先手3段とシャッフル後の各段について、空升も含む `Option<PieceCode>` の多重集合を比較する。これで種類・所有者・成否を同時に固定できる。角2枚の偶奇、固定段、回転、手番は残す。一時状態は `lion_capture_square()` と `promotion_deferred()` で読む。MG19の再検査削除と同時に適用できる。再現性、分布、初手の無捕獲は別契約なので件数のために削らない。

**MG22｜書き直し｜適用**  
**対象：** `crates/minase-core/src/position/tests/validate.rs:64` `move_and_unmake_invariants_report_corrupted_keys` の補助 `:28-60`。  
**根拠：** `message.contains(operation)` だと `"unmake move"` にも `"make move"` が含まれる。両キーの値はどの欄に一度現れてもよく、盤面は同じ駒コードがどこか1か所にあれば同種の全駒の反復を通る。診断に求めているのは各キーの役割と**升ごとの**駒コード（`docs/plans/archived/debugging-tools.md:245`、`crates/minase-core/src/position/make_move.rs:306-334`）。これは中間文字列ではなく利用者に渡す診断なので、内容を調べること自体は適切。  
**保持先：** 同ファイル `:64`。  
**失う検出力：** なし。  
**適用方法：** 操作名・理由・手番・手をそれぞれの欄から、キーは通常／権利と増分／再計算の組から読み取って比較する。盤面は12段×12筋に読み取り、`Square` の行列で `piece_at` の値と比較し空升も含める。診断全体の書式文字列を再実装したり行順を固定したりしない。前回C23で除いた書式の複製を戻す提案ではない。4操作の検査はすべて残す。

**MG23｜書き直し｜適用**  
**対象：** `crates/minase-core/src/board/square.rs:167` `article_4_1_board_enumerates_all_144_squares_exactly_once`、`:204` `square_encodings_round_trip_and_reject_out_of_domain_values`、`:240` `offset_succeeds_exactly_when_the_target_stays_on_the_board`。  
**根拠：** 最初の2件は列挙の網羅と符号の全単射を検証するが、例えば列挙を逆順にしても通る。現在の公開契約は `:95,108,128` で生値、密添字、列挙の昇順まで定めており、テストの「具体的なビット割当は仮定しない」というコメントと一致しない。`:278` 以下の変位の全域検査は `Some` のときしか調べず、明示例にない正しい変位を `None` にする誤りを見逃す。  
**保持先：** 上記3件。  
**失う検出力：** なし。  
**適用方法：** 規則の12段×12筋を段優先で列挙した期待座標列と `Square::all()` を比較する。生値・密添字には、例えば `(0,1) → raw 16 / dense 12`、`(11,11) → 187 / 143` の契約例を置き、無効値の拒否と全域往復は保つ。変位は各升・各 `-2..=2` の組で、符号付き座標として盤内ならその升、盤外なら `None` と、`Option<Square>` 全体を比較する。

**MG24｜一部削除｜適用**  
**対象：** `crates/minase-core/src/board/bitboard.rs:340` `rank_shifts_match_square_offsets_without_wrapping_or_sentinels`。  
**根拠：** `:348` は `shifted` を有効な `Square` だけから `from_squares` で構築した期待値と比較する。`Bitboard` は `[u64;3]` の `derive(PartialEq, Eq)`（`:31-34`）なので、番兵ビットが1個でも残ればこの時点で異なる。`:349-354` は同じ戻り値を再度ワードで調べている。  
**保持先：** 同ファイル `:340` の `:348`。  
**失う検出力：** なし。  
**適用方法：** ワードを走査する後半assertだけを除く。単升全域と語境界のシフト照合は残す。

**MG25｜書き直し｜適用**  
**対象：** `crates/minase-core/src/board/bitboard.rs:438` `iteration_yields_each_contained_square_exactly_once_in_order`。  
**根拠：** `:440` の基準列は `set.iter()` で作る。順走査は製品の `Iterator::next` が `pop_lsb` に、逆走査は `next_back` が `pop_msb` にそのまま委譲している（`:269-286`）。したがって、「`pop_lsb` で取り尽くした列」と「`iter` の列」の比較自体は、独立な期待列ではない。現在の件数・所属・単調性assertには検出力があるためテスト全体は削らない。  
**保持先：** 同ファイル `:438`。  
**失う検出力：** なし。  
**適用方法：** 基準列を `Square::all().filter(|s| set.contains(*s))` から作り、順・逆イテレータと両方向の取り出し結果をこれに照合する。`next()` と `next_back()` を交互に呼んだ場合も残りの両端を1回ずつ返す形にすれば、単方向走査の繰り返しでは守れない `DoubleEndedIterator` の契約を守れる。

**MG26｜一部削除｜適用**  
**対象：** `crates/minase-core/src/rng.rs:82` `derive_seed_follows_the_documented_splitmix64_derivation`。  
**根拠：** `:88-93` の最後の2組は、どちらもオーバーフローせず、加算後は厳密に同じ `0x61C8_8646_80B5_83EB`。本番 `:34-38` は加算後の値だけを混合し、同じゼロ置換分岐に入る。両引数を取り違えて使わないことと桁あふれの扱いには、`:83-86` に独立した参照値がある。  
**保持先：** 同ファイル `:82` の通常値、桁あふれ例と、ゼロ原像の1例。  
**失う検出力：** なし。  
**適用方法：** ゼロ原像のループを既存のどちらか1組のassertにする。仕様式から導いた既知値は残し、現在の乱数器で生成し直さない。

### 同じ検査を一度の実行にまとめられるもの

**MG27｜一部削除｜適用**  
**対象：** `crates/minase-core/src/movegen/tests/search_captures.rs:9` `split_captures_preserve_public_order_and_captured_squares` と `:49` `ordinary_targets_select_exactly_the_public_subsequence`。  
**根拠：** どちらも `capture_test_rules()` × `capture_test_positions()` で、同じ `enemy` と空のバッファを `collect_ordinary_capturers` に渡し、`:17` と `:58` で同じ `ordinary_targets_reference` と比較する。さらに後者の `:61-78` の対象マスク一覧には `enemy` 自身が入り、同じ照合をもう一度行う。  
**保持先：** 同ファイル `:49` のマスクごとの `:75-78`。通常駒と特殊駒の合流順・捕獲升は `:9`。  
**失う検出力：** なし。  
**適用方法：** `:17,58` の和集合assertだけ外す。後続の `emit` で利用する捕獲元の収集は残す。前回保持した2テストの異なる契約は統合・削除しない。対象は現在のテストに加わっている同一の疑似利きassertに限る。

**MG28｜統合｜適用**  
**対象：** `crates/minase-core/src/movegen/tests/properties.rs:193` `capture_generation_matches_full_generation_for_special_and_promoting_captures`、`:405` `article_6_7_17_18_mc_canonical_move_invariants_hold_in_seeded_playouts`、`:459` `capture_generation_matches_full_generation_in_seeded_playouts` の各テスト内の重複実行。  
**根拠：** `:224,226,251` で同じ局面の捕獲を繰り返し生成する。`:393,397` は同じ局面・手・規則で、検査用の複製とプレイアウト本体に別々に着手し、同じ不変条件検査も2回走る。`:437-438` は捕獲部分列と非捕獲部分列を作るため全手を2回生成する。3テストの目的が同じなのではない。  
**保持先：** 同ファイル `:193,405,459` の各テスト自身。  
**失う検出力：** なし。  
**適用方法：** `:193` は番兵付き出力に一度だけ捕獲を追記し、その後半を全手の部分列および特殊捕獲のassertに使う。`:405` は適用前の局面を保持し、実際に一度進めた局面を `assert_application_effects(before, after, ...)` へ渡す。`:459` は一度だけ得た全手列から両方の期待部分列を作る。シード、規則、手数、特殊手の出現条件は変えない。

**MG29｜要件上の判断を伴う書き直し｜推奨：要判断**  
**対象：** `crates/minase-core/src/attacks/tables.rs:291` `piece_code_tables_match_decoded_movements`。分類は**書き直し**。  
**根拠：** `:315-330` は、`:56-62,79-96` で表を作る際の `1 << kind.index()` と、本番の `movement_profile` から走り方向ビットを合成する式を再現する。一般原則だけなら公開の逆引きへ移せるが、`docs/plans/archived/movegen-speedup-3.md:292-295` は、構築できる全コードでの表の一致と構築不能欄のゼロを明記し、`docs/adr/decode-piece-codes-through-256-entry-tables.md:31` も単体テストでの固定を明記する。標本局面の逆引きとの単純な重複ではない。  
**保持先：** 同ファイル `:291`。公開挙動は `crates/minase-core/src/movegen/tests/attackers.rs:48,76`。  
**失う検出力：** 公開テストだけに替えれば、盤上に出現しない欄の非ゼロを検出できなくなる。  
**適用方法：** 現在の決定の下ではテストを削らない。期待側の走り方向は製品の `movement_profile` ではなく、第9・10条の駒別方向から作る。添字の具体値は固定しない。未使用欄のゼロまでを恒久要件から外す決定を別途する場合に限り、実在の全コード・両色・全方向に対する公開逆引き検査へ移す。`:355` の逐次歩行との比較は独立な規則オラクルであり、今回も保持する。

## 3. 精査したが候補のないテストファイル

| ファイル | 件数 | 保持理由 |
|---|---:|---|
| `crates/minase-core/src/movegen/tests/movement.rs` | 4 | 走りの最初の遮蔽、跳び越した駒の保存、王が敵の利きへ入る手、既存王手の放置は区別できる。 |
| `crates/minase-core/src/movegen/tests/piece_generation.rs` | 3 | 駒別の部分列、既存出力への追記、作業領域の再利用、特殊捕獲、前提違反を検査する。駒別入口には対局裁定・反復判定で実際の利用者がいる。 |
| `crates/minase-core/src/position/tests/builder.rs` | 2 | `set_lion_capture` 後には自動検査がない。破損したビルダーを `finish()` が拒否するテストは前回C22どおり保持。 |
| `crates/minase-core/src/position/tests/make_move.rs` | 5 | 手番、捕獲後の再構築との一致、複数手の逆順取消し、ヌルムーブ時の先獅子消滅と保留権保存は、それぞれ自動整合検査とは異なる。 |
| `crates/minase-core/src/position/tests/promotion_rights.rs` | 1 | P2で相手応手を越えて待機し、次の自手で満了することに加え、取消しで満了前の局面全体へ戻ることを検査する。 |
| `crates/minase-core/src/position/tests/zobrist.rs` | 9 | 衝突下の `Eq`、各反復キー成分の区別、到達手順からの独立性は、同一局面内の増分・再計算一致とは別契約。前回保持のキー区別を再提案しない。 |

ほかの19ファイルは第2節に対象として挙げた。`movegen/tests/mod.rs` と `position/tests/mod.rs` は補助を精査したが、`#[test]` を含まないため25本に含めていない。

## 4. その他の問題

- **局面検査自身が見逃す不整合がある。** `crates/minase-core/src/position/validate.rs:102-109,130-146` は、駒種別集合の和が色別集合に等しいことと、実駒が正しい駒種集合に属することを調べる。一方、同じ升が同色の**余分な別駒種集合にも**属する場合、和は変わらず、正しい集合にも属したままである。盤面とキーを変えずその1ビットだけを立てる反例を、`position/tests/validate.rs` のキー破損とは別に扱う価値がある。これは `invariants` の実行回数を増やしても検出できない。
- **不変条件失敗時の拡張SFEN出力には到達条件の矛盾がある。** `crates/minase-core/src/position/make_move.rs:317-335` は `validate()` が失敗したとき、同じ局面の複製で `SetupPosition::new` が成功すればSFENを出す。しかし `crates/minase-core/src/notation/sfen.rs:56-64` は最初に同じ `validate()` を実行する。現状の失敗経路に対して「SFEN行が出る」というテストだけを追加すべきではない。診断要件と生成経路のどちらを変えるかを先に決める。
- **公開の生ワード入力。** `crates/minase-core/src/board/bitboard.rs:47-55` の `from_words` は番兵ビットを消すと約束するが、`:390` の直接往復の入力はすでに正規化済みである。3語に異なる有効ビットと番兵ビットを混ぜた固定入力があれば、各語のマスク取り違えも直接検出できる。
- **相対順と絶対順を区別する必要がある。** 全手・捕獲・非捕獲の3列が同時に同じ並べ替えを受けると、部分列契約は成立したままになる。公開docは駒種順、起点順、獅子系の段階順、成り選択順まで約束しているため、MG01の適用条件とした小さな絶対順の例を省かない。
- この範囲には、固定時間待機、シードなし乱数、学習済み重みへの依存、環境欠落時の早期成功、理由のない `#[ignore]`、本番メソッドに直接付けた `#[cfg(test)]` は見当たらなかった。
