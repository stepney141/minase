//! 審判の条文別試験と共通の補助関数。

mod adjudication_history;
mod exhaustion;
mod illegal_move;
mod local_rules;
mod no_legal_move;
mod repetition;
mod root_repetition;
mod royals;
mod self_play;
mod undo;
mod win;

use super::{DrawReason, Game, GameError, GameResult, GameStatus, IllegalMoveCause, WinReason};
use crate::board::Square;
use crate::movegen::MoveGenerator;
use crate::mv::Move;
use crate::piece::Color;
use crate::piece::{PieceCode, PieceKind};
use crate::position::Position;
use crate::rules::RuleOption;
use crate::rules::Rules;
use crate::test_util::{position_from_codes as position, sq};

fn piece(color: Color, kind: PieceKind) -> PieceCode {
    PieceCode::new(color, kind).expect("fixture uses an unpromoted-capable kind")
}

fn prince(color: Color) -> PieceCode {
    PieceCode::new_promoted(color, PieceKind::CrownPrince).unwrap()
}

fn game(position: Position) -> Game {
    Game::from_position(Rules::JCSA, position)
}

fn game_with_codes(position: Position, codes: &[RuleOption]) -> Game {
    let lion = if codes.contains(&RuleOption::LionCounterUnconditionalNonLion) {
        RuleOption::LionCounterUnconditionalNonLion
    } else {
        RuleOption::LionCounterProtected
    };
    let promotion = if codes.contains(&RuleOption::PromotionOneMoveRecovery) {
        RuleOption::PromotionOneMoveRecovery
    } else if codes.contains(&RuleOption::PromotionZoneWithEntryDelay) {
        RuleOption::PromotionZoneWithEntryDelay
    } else {
        RuleOption::PromotionStandard
    };
    let repetition = [
        RuleOption::RepetitionFourfoldDraw,
        RuleOption::RepetitionForbidAny,
        RuleOption::RepetitionForbidFourth,
    ]
    .into_iter()
    .find(|code| codes.contains(code))
    .unwrap_or(RuleOption::RepetitionFourfoldDraw);
    let exhaustion = if codes.contains(&RuleOption::ExhaustionImmediateBareKing) {
        RuleOption::ExhaustionImmediateBareKing
    } else if codes.contains(&RuleOption::ExhaustionNone) {
        RuleOption::ExhaustionNone
    } else {
        RuleOption::ExhaustionStandard
    };
    let mut complete = vec![lion];
    complete.extend(codes.iter().copied().filter(|code| {
        !matches!(
            code,
            RuleOption::LionCounterProtected
                | RuleOption::LionCounterUnconditionalNonLion
                | RuleOption::PromotionStandard
                | RuleOption::PromotionOneMoveRecovery
                | RuleOption::PromotionZoneWithEntryDelay
                | RuleOption::RepetitionFourfoldDraw
                | RuleOption::RepetitionForbidAny
                | RuleOption::RepetitionForbidFourth
                | RuleOption::ExhaustionStandard
                | RuleOption::ExhaustionNone
                | RuleOption::ExhaustionImmediateBareKing
        )
    }));
    complete.extend([promotion, repetition, exhaustion]);
    Game::from_position(crate::rules::tests::options_for_test(&complete), position)
}

fn step(from: Square, to: Square) -> Move {
    Move {
        from,
        mid: None,
        to,
        promote: false,
    }
}

fn promoting(from: Square, to: Square) -> Move {
    Move {
        from,
        mid: None,
        to,
        promote: true,
    }
}

fn win(winner: Color, reason: WinReason) -> Result<GameStatus, GameError> {
    Ok(GameStatus::Finished(GameResult::Win { winner, reason }))
}

fn draw(reason: DrawReason) -> Result<GameStatus, GameError> {
    Ok(GameStatus::Finished(GameResult::Draw { reason }))
}

// 詰み直前局面(第21条2項)。白の(10,8)→(10,9)の完了時に黒王将の受けが尽きる。
fn mate_predecessor() -> (Position, Move) {
    let mv = step(sq(10, 8), sq(10, 9));
    (
        position(
            Color::White,
            &[
                (sq(0, 0), piece(Color::Black, PieceKind::King)),
                (sq(0, 11), piece(Color::White, PieceKind::Rook)),
                (sq(11, 0), piece(Color::White, PieceKind::Rook)),
                (sq(11, 11), piece(Color::White, PieceKind::Bishop)),
                (sq(10, 8), piece(Color::White, PieceKind::King)),
            ],
        ),
        mv,
    )
}

// F3(第23条): 手番先手に着手が1つも存在しない局面。王手はかかっていない。
fn f3_no_move_position() -> Position {
    position(
        Color::White,
        &[
            (sq(0, 11), piece(Color::Black, PieceKind::King)),
            (sq(1, 11), piece(Color::Black, PieceKind::Pawn)),
            (sq(0, 10), piece(Color::Black, PieceKind::Lance)),
            (sq(1, 10), piece(Color::Black, PieceKind::Lance)),
            (sq(10, 0), piece(Color::White, PieceKind::King)),
        ],
    )
}

// 第22条5項の猶予直前局面。黒金が白歩を取ると条件が成立し、白王将が
// (4,7)から金を取り返せる。
fn grace_predecessor() -> (Position, Move) {
    (
        position(
            Color::Black,
            &[
                (sq(0, 0), piece(Color::Black, PieceKind::King)),
                (sq(5, 5), piece(Color::Black, PieceKind::GoldGeneral)),
                (sq(4, 7), piece(Color::White, PieceKind::King)),
                (sq(5, 6), piece(Color::White, PieceKind::Pawn)),
            ],
        ),
        step(sq(5, 5), sq(5, 6)),
    )
}
