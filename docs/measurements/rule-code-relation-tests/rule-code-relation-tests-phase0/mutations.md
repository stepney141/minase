# 規則の組合せに入れる変異

変異は1回に1つだけ適用する。
ファイルは`crates/minase-core/src/`からの相対パスである。
置き換える関数と置き換え前後の正確な文字列は[定義](phase0_mutants.py)にある。
同じ文字列が1箇所にしかないことを要件として、置き換え前を`-`、置き換え後を`+`としたパッチを`patches/`に置く。

| 変異 | ファイル、関数、置き換える判断 | 担当のテスト | 失敗を要求する検査 |
|---|---|---|---|
| [M01](patches/M01.patch) | `promotion.rs` `promotion_choice_for`。強制条件からP1を外す | `article_18_30_p6_removes_only_eligible_unpromoted_versions` | WP-pawnで、P1からP1+P6にしても`6b6a`の不成が残る |
| [M02](patches/M02.patch) | `promotion.rs` `promotion_choice_for`。P1の印がある香車と仲人の救済を外す | `article_19_30_p3_p4_grant_last_rank_relief_without_forcing_go_between` | 表IIIのP1待機中の香車と仲人の取らない`2→1`で、P3/P4による成る版がない |
| [M03](patches/M03.patch) | `promotion.rs` `promotion_choice_for`。P4を採るとき仲人をP6の強制対象に加える | `article_19_30_p3_p4_grant_last_rank_relief_without_forcing_go_between` | 表IIの仲人の取らない`2→1`で、P0+P4+P6の不成がなくなる |
| [M04](patches/M04.patch) | `promotion.rs` `promotion_choice_for`。保留歩兵への枝から歩兵の条件を外す | `article_30_p5_changes_only_pawns_and_limits_deferred_promotion_to_last_rank` | 表IVのP1待機仲人の`4→3`の捕獲で、P5を足すと成る版が消える |
| [M05](patches/M05.patch) | `promotion.rs` `promotion_choice_for`。P2の追加の非捕獲成りから歩兵を外す | `article_30_p1_p2_extend_quiet_promotion_to_their_zones` | 表Iの印なし歩兵の取らない`3→2`で、P2でも不成だけになる |
| [M06](patches/M06.patch) | `movegen/lion_capture.rs` `special_move_is_legal`。L0+L4でL2の例外を外す | `article_14_15_29_l2_exempts_only_the_new_lion_from_senjishi` | WL2-newの`5k6j`がL0+L2+L4の`G(p)`で消え、L0+L4の`G(p⁻)`に残る |
| [M07](patches/M07.patch) | `movegen/lion_capture.rs` `special_move_is_legal`。L2の新しい獅子に限り第14条も飛ばす | `article_14_15_29_l2_exempts_only_the_new_lion_from_senjishi` | WL2-newの`6l6j`がL0+L2の`G(p)`に入り、L0の`G(p⁻)`にはない |
| [M08](patches/M08.patch) | `movegen/lion_capture.rs` `special_move_is_legal`。先獅子で足を調べる呼び出しにだけL3を渡さない | `article_13_16_29_l3_matches_jump_after_removing_the_intermediate_piece` | WL3-sole-recordの`6h6g6f`がL0+L3の`G(p)`から消え、経由駒を除いた`6h6f`は残る |
| [M09](patches/M09.patch) | `movegen/lion_capture.rs` `lion_has_foot_after_capture`。L3では直後の盤面の経由升に占有だけを戻し、新しく通った利きを遮る | `article_13_16_29_l3_matches_jump_after_removing_the_intermediate_piece` | WL3-sliderの`6h5g6f`がL0+L3の`G(p)`に入り、経由駒を除いた`6h6f`は入らない |
| [M10](patches/M10.patch) | `movegen/lion_capture.rs` `special_move_is_legal`。L4の下で第14条の判定を飛ばす | `article_14_15_29_senjishi_rules_are_inert_without_record` | WL1-farの`p⁻`で`6h6f`がL0+L4でだけ増える |
| [M11](patches/M11.patch) | `movegen/lion_capture.rs` `special_move_is_legal`。L1で角鷹/飛鷲による経由升での捕獲を先獅子から外す | `article_29_l1_filters_all_non_lion_recaptures` | WL1-destの`9i9h9g`と`8i9h10g`がL1の`G(p)`に入る |
| [M12](patches/M12.patch) | `promotion.rs` `promotion_choice_for`。P3の香車救済を先手に限る | `article_19_30_last_rank_relief_reaches_both_colors` | 後手のWP-lanceの`6k6l`で、P0+P3に成る版がない |
| [M13](patches/M13.patch) | `movegen/expand.rs` `push_with_promotion`。強制成りの展開から獅子を取る着手を落とす | `article_18_30_promotion_preserves_move_shapes` | WP-F1の`6b6a`の形がP0+P6にだけない |
| [M14](patches/M14.patch) | `position/make_move.rs` `make_move_with_captures_unchecked`。P1の回復仲人が取らずに最奥段へ進んで不成を選ぶ着手を待機の開始から外す | `article_18_30_p1_p2_waiting_expires_and_p1_restarts` | TC4の`6a6b`にP1およびP1+P4で成る版が現れる |
| [N01](patches/N01.patch) | `movegen/lion.rs` `generate_lion_double_and_jumps`。取らない非直線の距離2の直接の跳びを落とす | なし（陰性対照） | 新しいテストでは失敗を要求しない。L-GとL-Hの名指しの跳びは捕獲なのでこの変異では落ちない |

同じ関係を2層で検査するときも、表の1テストだけを指定して測る。
特にM09は経由升を足の候補には戻さず、走り駒を遮る占有としてだけ戻す。
このため、経由升を除くことで通る利きを持たない別の足は、引き続き取られる獅子を守る。
