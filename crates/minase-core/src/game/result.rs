//! 対局の結果と勝敗の成立理由。

use crate::piece::Color;

/// Reason why one player won the game.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WinReason {
    // 根拠: chu-shogi.md 第21条第1項。
    /// Capturing the opponent's last royal piece.
    RoyalCapture,
    // 根拠: chu-shogi.md 第31条repetition:fourfold-draw。
    /// Adjudicated win under repetition rule repetition:fourfold-draw.
    Repetition,
    // 根拠: chu-shogi.md 第22条。
    /// Win by piece-exhaustion adjudication.
    PieceExhaustion,
    // 根拠: chu-shogi.md 第32条exhaustion:immediate-bare-king。
    /// Win by bare-king adjudication (rule exhaustion:immediate-bare-king).
    BareKing,
    // 根拠: chu-shogi.md 第23条。
    /// Win because the opponent has no legal moves.
    Stalemate,
    // 根拠: chu-shogi.md 第21条第2項。
    /// Checkmate of the opponent's remaining royal piece or pieces.
    Mate,
    // 根拠: chu-shogi.md 第21条第6項。
    /// Win by opponent resignation.
    Resignation,
}

/// Reason why the game ended in a draw.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DrawReason {
    // 根拠: chu-shogi.md 第31条repetition:fourfold-draw。
    /// Adjudicated draw under repetition rule repetition:fourfold-draw.
    Repetition,
    // 根拠: chu-shogi.md 第22条第8項。
    /// Draw by mutual piece exhaustion.
    PieceExhaustion,
    // 根拠: chu-shogi.md 第32条exhaustion:immediate-bare-king。
    /// Draw by mutual bare-king adjudication (rule exhaustion:immediate-bare-king).
    BareKing,
    // 根拠: chu-shogi.md 第21条第7項。
    /// Draw by mutual agreement.
    Agreement,
}

/// Final outcome of a finished game.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum GameResult {
    /// Victory for one player.
    Win {
        /// The winning side.
        winner: Color,
        /// The reason the win was awarded.
        reason: WinReason,
    },
    /// Drawn game.
    Draw {
        /// The reason the draw was awarded.
        reason: DrawReason,
    },
}

/// Current progression status of a [`Game`](super::Game).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum GameStatus {
    /// The game is still in progress.
    Ongoing,
    /// The game has finished with the contained [`GameResult`].
    Finished(GameResult),
}
