//! Policy-value Monte Carlo tree search (PV-MCTS) driver, game engine, and selection rules.
//!
//! [`Driver`] replays paths selected by [`tree::Tree::select_leaf`] through `minase_core::Game`
//! adjudication and reports legal moves or terminal outcomes back via
//! [`tree::Tree::create_child`]. Pending leaves may be collected across multiple trees and
//! evaluated in a single neural-network batch; feeding results into [`tree::Tree::evaluate`]
//! propagates win probabilities and proven outcomes to the root. Known terminal or unexpanded
//! leaves are processed with [`tree::Tree::backup_leaf`], aborted selections are rolled back with
//! [`tree::Tree::cancel_leaf`], and the initial root evaluation uses an empty path.
//!
//! Each [`EvaluationRequest`] returned by [`Driver::select_leaf`] owns its position and legal
//! moves, allowing callers to borrow [`EvaluationRequest::query`] slices across multiple games for
//! batched inference before returning each result to [`Driver::evaluate`]. Self-play uses
//! [`DrawValue::SelfPlay`] and [`tree::SelectionRule::Gumbel`]. [`Engine`] runs game-play PUCT
//! search and emits a single [`crate::search::SearchEvent::Finished`] event upon completion, with
//! `depth` set to the principal variation length, `nodes` set to the simulation count including
//! the root evaluation, and ranked root variations placed in `lines`.

pub mod driver;
mod engine;
mod error;
pub mod gumbel;
pub(crate) mod move_stats;
pub(crate) mod params;
mod profile;
pub mod puct;
pub mod tree;

pub use driver::{DrawValue, Driver, EvaluationRequest, Step};
pub use engine::{Config, Engine, SearchConfig};
pub(crate) use engine::{new_cache, run};
pub use error::Error;
pub(crate) use profile::SearchProfile;

#[cfg(test)]
pub(crate) mod test_support;
#[cfg(test)]
mod tests;
