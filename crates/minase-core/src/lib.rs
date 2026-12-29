#![forbid(clippy::disallowed_methods)]

//! Rules, board representation, move generation, adjudication, and notation for chu shogi.
//!
//! `minase-core` implements the rules layer of the [Minase](https://github.com/stepney141/minase)
//! chu shogi engine. It provides the 12×12 board, piece types, incremental position updates,
//! legal-move generation, promotion rules, configurable rule sets, game adjudication (checkmate,
//! repetition, and bare-king endings), single-ply predecessor generation, and parsers and
//! formatters for SFEN (Shogi Forsyth-Edwards Notation), USI (Universal Shogi Interface), and
//! CECP (Chess Engine Communication Protocol). Search, evaluation, and protocol loops live in the
//! separate `minase` crate.
//!
//! # Quick Start
//!
//! ```
//! use minase_core::{Game, GameStatus, MoveGenerator, Position, Rules};
//!
//! let pos = Position::initial();
//! let movegen = MoveGenerator::standard();
//! let mut legal_moves = Vec::new();
//! movegen.generate_moves(&pos, &mut legal_moves);
//! assert!(!legal_moves.is_empty());
//!
//! let mut game = Game::new(Rules::JCSA);
//! let status = game.play(legal_moves[0])?;
//! assert_eq!(status, GameStatus::Ongoing);
//! # Ok::<(), minase_core::GameError>(())
//! ```
//!
//! # Module Overview
//!
//! | Module | Responsibility |
//! |---|---|
//! | [`board`] | 12x12 board coordinates ([`Square`]), directions ([`Direction`]), and bitboards ([`Bitboard`]). |
//! | [`piece`] | Player colors ([`Color`]), piece kinds ([`PieceKind`]), and compact piece codes ([`PieceCode`]). |
//! | [`mv`] | Canonical representation of single-stage and two-stage moves ([`Move`]). |
//! | [`position`] | Board state, incremental move application and undo, check queries, and builders ([`Position`], [`PositionBuilder`]). |
//! | [`promotion`] | Promotion zones, eligibility, and deferred promotion choices ([`PromotionChoice`]). |
//! | [`rules`] | Rule options, presets ([`RulePreset`]), two-layer rule sets ([`MoveRules`], [`Rules`]), and parsing of complete or preset-based specifications. |
//! | [`movegen`] | Legal-move generation under a [`MoveRules`] configuration ([`MoveGenerator`]). |
//! | [`game`] | Move history, repetition tracking, and game adjudication ([`Game`], [`GameStatus`], [`GameResult`]). |
//! | [`predecessor`] | Reverse generation of positions that reach a target position in one legal move ([`PredecessorGenerator`]). |
//! | [`notation`] | Parsing and formatting for [`notation::sfen`], [`notation::usi`], and [`notation::cecp`]. |
//!
//! # Rule Sets
//!
//! The default rule preset, [`Rules::JCSA`], follows the Japan Chu Shogi Association rules
//! (except for fourfold repetition, which uses lishogi-style adjudication `repetition:fourfold-draw`). Local rules used
//! by lishogi, HaChu, and historical sources can be selected via [`Rules::LISHOGI`], [`Rules::HACHU`], or by
//! combining options from four rule groups:
//!
//! - Lion capture restrictions (`lion-counter`, [`LionRule`])
//! - Promotion and deferred promotion rules (`promotion`, [`PromotionRule`])
//! - Repetition rules (`repetition`, [`RepetitionRule`])
//! - Exhaustion and bare-king adjudication rules (`exhaustion`, [`ExhaustionRule`])
//!
//! The full rule specification defining each option and its primary sources is maintained in
//! [the chu shogi rule book](https://github.com/stepney141/minase/blob/master/docs/rules/chu-shogi.md)
//! (Japanese).
//!
//! # Cargo Features
//!
//! - `invariants`: Runs [`Position::validate`] after every move and undo, panicking on any
//!   internal consistency violation. Disabled by default in ordinary builds and enabled
//!   automatically when running this crate's own test suite.

// 探索、評価、およびプロトコルはエンジン `minase` が担う。
// 分担の理由は `docs/adr/split-rules-library-from-engine.md` にある。
// 実行ファイルと試験が共有する決定的な乱数は安定した公開面に含めず、`rng` を `#[doc(hidden)]` で公開する。
// 試験標本の `test_util` はライブラリ自身の試験とフィーチャ `test-util` で利用でき、`#[doc(hidden)]` とする。

pub(crate) mod attacks;
pub mod board;
pub mod game;
pub mod movegen;
pub mod mv;
pub mod piece;
pub mod position;
pub mod predecessor;
pub mod promotion;
pub mod rules;

pub mod notation;
#[doc(hidden)]
pub mod rng;

#[cfg(any(test, feature = "test-util"))]
#[doc(hidden)]
pub mod test_util;

pub use crate::board::Bitboard;
pub use crate::board::Direction;
pub use crate::board::{BOARD_FILES, BOARD_RANKS, BOARD_SQUARE_COUNT, RAW_SQUARE_COUNT, Square};
pub use crate::game::{
    DrawReason, Game, GameError, GameResult, GameStatus, GameUndo, IllegalMoveCause,
    RepetitionRootMoves, WinReason, move_was_attacking, repetition_key,
};
pub use crate::movegen::{IllegalMove, MoveGenerator};
pub use crate::mv::Move;
pub use crate::piece::{Color, PieceCode, PieceKind};
pub use crate::position::{Position, PositionBuildError, PositionBuilder, PositionError};
pub use crate::predecessor::{PredecessorError, PredecessorGenerator};
pub use crate::promotion::PromotionChoice;
pub use crate::rules::{
    ExhaustionRule, LionRule, MoveRules, PromotionRule, RepetitionRule, RuleGroup, RuleOption,
    RulePreset, RuleSetParseError, Rules,
};
pub use notation::sfen::{SfenError, parse_sfen, to_sfen};
