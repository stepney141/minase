//! 裁定の固定局面、生成順の比較、全件生成の参照版と照合する試験。

mod fixtures;
mod oracle;
mod ordering;
mod reference;

use super::*;
use crate::board::Square;
use crate::game::result::WinReason;
use crate::piece::{PieceCode, PieceKind};
use crate::test_util::{position_from_codes as position, sq};

fn piece(color: Color, kind: PieceKind) -> PieceCode {
    PieceCode::new(color, kind).expect("fixture uses an unpromoted-capable kind")
}

fn step(from: Square, to: Square) -> Move {
    Move {
        from,
        mid: None,
        to,
        promote: false,
    }
}

fn fourfold_state(position: &Position) -> AdjudicationState {
    AdjudicationState::new(RepetitionRule::FourfoldDraw, position)
}
