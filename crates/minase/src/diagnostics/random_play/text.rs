//! ランダム対局の規則、着手、結果を表示用の文字列へ変換する。

use minase_core::{GameResult, Move, Square};

use super::game::Outcome;

/// 升をperftと同じ0起算座標で表記する。
fn square_text(square: Square) -> String {
    format!("({},{})", square.file(), square.rank())
}

/// 着手をperftの`move_text`と同じ形式で表記する。
pub(super) fn move_text(mv: Move) -> String {
    if let Some(mid) = mv.mid {
        format!(
            "double {}->{}->{}{}",
            square_text(mv.from),
            square_text(mid),
            square_text(mv.to),
            if mv.promote { "+" } else { "" }
        )
    } else {
        format!(
            "move {}->{}{}",
            square_text(mv.from),
            square_text(mv.to),
            if mv.promote { "+" } else { "" }
        )
    }
}

/// 結果を1局1行の表示形式へ変換する。
pub(super) fn outcome_text(outcome: Outcome) -> String {
    match outcome {
        Outcome::Finished(GameResult::Win { winner, reason }) => {
            format!("win winner={winner:?} reason={reason:?}")
        }
        Outcome::Finished(GameResult::Draw { reason }) => {
            format!("draw reason={reason:?}")
        }
        Outcome::Cutoff => "cutoff".to_owned(),
    }
}
