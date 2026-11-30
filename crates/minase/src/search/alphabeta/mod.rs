//! Alpha-beta search engine implementation.
//!
//! This module exposes [`Engine`], which holds per-game alpha-beta search state behind
//! [`crate::search::Searcher::AlphaBeta`]. Supporting types and synchronous entry points
//! ([`crate::search::TranspositionTable`], [`crate::search::HistoryTables`],
//! [`crate::search::search`], and [`crate::search::search_on_current_thread`]) are re-exported
//! from [`crate::search`].

mod capture_history;
mod correction;
mod deepening;
mod engine;
pub(crate) mod history;
mod negamax;
mod ordering;
mod pruning;
mod quiesce;
mod root;
mod royal;
mod searcher;
mod see;
pub(in crate::search) mod team;
#[cfg(test)]
mod tests;
mod time;
pub(in crate::search) mod tt;

pub use engine::Engine;

use crate::search::MATE;

/// 探索窓の初期値。全評価値より大きい。
const INFINITY: i32 = MATE + 1;

/// USIの履歴持ち越しテストで使う減衰率。
#[cfg(test)]
pub(crate) fn history_decay_for_test() -> i32 {
    crate::search::params::history_decay()
}
