# 各行は ID、ファイル（minase-core/src からの相対パス）、関数、置換前、置換後。
LION = 'movegen/lion_capture.rs'
PROM = 'promotion.rs'
MUTATIONS = [
    ('M01', PROM, 'MoveRules::promotion_choice_for',
     'if self.p6\n',
     'if self.p6 && self.promotion != PromotionRule::P1\n'),
    ('M02', PROM, 'MoveRules::promotion_choice_for',
     'PieceKind::Lance => self.p3,\n                PieceKind::GoBetween => self.p4,',
     'PieceKind::Lance => self.p3 && !(self.promotion == PromotionRule::P1 && deferred),\n                PieceKind::GoBetween => self.p4 && !(self.promotion == PromotionRule::P1 && deferred),'),
    ('M03', PROM, 'MoveRules::promotion_choice_for',
     '&& matches!(moving_kind, PieceKind::Pawn | PieceKind::Lance)',
     '&& (matches!(moving_kind, PieceKind::Pawn | PieceKind::Lance)\n                    || (self.p4 && moving_kind == PieceKind::GoBetween))'),
    ('M04', PROM, 'MoveRules::promotion_choice_for',
     'if self.p5 && moving_kind == PieceKind::Pawn && deferred {',
     'if self.p5 && deferred {'),
    ('M05', PROM, 'MoveRules::promotion_choice_for',
     'let p2_waiting_promotion = self.promotion == PromotionRule::P2\n',
     'let p2_waiting_promotion = self.promotion == PromotionRule::P2\n            && moving_kind != PieceKind::Pawn\n'),
    ('M06', LION, 'MoveRules::special_move_is_legal',
     'self.l2 && lion_square == trigger && position.lion_capturer_promoted_to_lion();',
     'self.l2 && !matches!(self.lion, LionRule::L0 { l4: true })\n                        && lion_square == trigger && position.lion_capturer_promoted_to_lion();'),
    ('M07', LION, 'MoveRules::special_move_is_legal',
     '.any(|lion| !lion_capture_is_legal(self, position, mv, lion))',
     '''.any(|lion| {
                    !(self.l2
                        && position.lion_capture_square() == Some(lion)
                        && position.lion_capturer_promoted_to_lion())
                        && !lion_capture_is_legal(self, position, mv, lion)
                })'''),
    ('M08', LION, 'MoveRules::special_move_is_legal',
     '&& lion_has_foot_after_capture(self, position, mv, lion_square)',
     '&& lion_has_foot_after_capture(Self { l3: false, ..self }, position, mv, lion_square)'),
    ('M09', LION, 'lion_has_foot_after_capture',
     '''    debug_assert!(!board.enemy.contains(lion_square));
    // 逆引きは元の駒配置を参照するので、獅子を取った段階までに取られた駒を足の候補から除く。
    captured_pawn_or_go_between_had_foot
        || !(position.attackers_to_by(defending_color, lion_square, board.occupied) & board.enemy)
            .is_empty()
''',
     '''    debug_assert!(!board.enemy.contains(lion_square));
    // 逆引きは元の駒配置を参照するので、獅子を取った段階までに取られた駒を足の候補から除く。
    let mut occupied = board.occupied;
    if rules.l3 && mv.to == lion_square && let Some(mid) = mv.mid
        && matches!(position.piece_at(mid).and_then(|piece| piece.kind()),
            Some(PieceKind::Pawn | PieceKind::GoBetween))
    {
        occupied.set(mid);
    }
    captured_pawn_or_go_between_had_foot
        || !(position.attackers_to_by(defending_color, lion_square, occupied) & board.enemy)
            .is_empty()
'''),
    ('M10', LION, 'MoveRules::special_move_is_legal',
     'if moving_kind == Some(PieceKind::Lion)\n',
     'if moving_kind == Some(PieceKind::Lion)\n            && !matches!(self.lion, LionRule::L0 { l4: true })\n'),
    ('M11', LION, 'MoveRules::special_move_is_legal',
     'LionRule::L1 => moving_kind != Some(PieceKind::Lion),',
     '''LionRule::L1 => moving_kind != Some(PieceKind::Lion)
                            && !(mv.mid == Some(lion_square)
                                && matches!(moving_kind, Some(PieceKind::HornedFalcon | PieceKind::SoaringEagle))),'''),
    ('M12', PROM, 'MoveRules::promotion_choice_for',
     'PieceKind::Lance => self.p3,',
     'PieceKind::Lance => self.p3 && color == Color::Black,'),
    ('M13', 'movegen/expand.rs', 'push_with_promotion',
     'PromotionChoice::PromotionForced => output.push(promoting_variant(base)),',
     '''PromotionChoice::PromotionForced => {
            if !position.captured_squares(base).into_iter().flatten().any(|square| {
                position.piece_at(square).and_then(|piece| piece.kind()) == Some(PieceKind::Lion)
            }) {
                output.push(promoting_variant(base));
            }
        }'''),
    ('M14', 'position/make_move.rs', 'Position::make_move_with_captures_unchecked',
     'let defer_for_p1 = rules.promotion == PromotionRule::P1\n',
     '''let defer_for_p1 = rules.promotion == PromotionRule::P1
            && !(moving_kind == PieceKind::GoBetween
                && !was_deferred
                && !enters_zone
                && capture_squares.iter().all(Option::is_none)
                && match moving_color {
                    Color::Black => mv.to.rank() == crate::board::BOARD_RANKS - 1,
                    Color::White => mv.to.rank() == 0,
                })
'''),
    ('N01', 'movegen/lion.rs', 'generate_lion_double_and_jumps',
     'for to in tables.lion_jumps(from) & jump_destinations {',
     '''for to in tables.lion_jumps(from) & jump_destinations {
        let dx = from.file().abs_diff(to.file());
        let dy = from.rank().abs_diff(to.rank());
        if !enemy.contains(to) && dx != 0 && dy != 0 && dx != dy {
            continue;
        }'''),
]
