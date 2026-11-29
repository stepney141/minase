//! モンテカルロ木探索の駆動部、対局用エンジン、および選択規則。
//!
//! 駆動部は[`tree::Tree::select_leaf`]の経路で局面を再生し、合法手と終局の判定を
//! [`tree::Tree::create_child`]へ渡す。評価待ちの葉は別々の木から集めてもよく、
//! 推論の結果を[`tree::Tree::evaluate`]へ返すと、価値と確定した勝敗が根まで伝わる。
//! 既知の葉は[`tree::Tree::backup_leaf`]で処理し、推論や容量確保を中止した選択は
//! [`tree::Tree::cancel_leaf`]で取り消す。根の初回評価には空の経路を使う。
//!
//! [`Driver::select_leaf`]が返す[`EvaluationRequest`]は局面と合法手を所有する。
//! 複数局の依頼を[`EvaluationRequest::query`]で借用してまとめて推論し、
//! 各結果を元の駆動部の[`Driver::evaluate`]へ返せる。
//! 自己対局では[`DrawValue::SelfPlay`]と[`tree::SelectionRule::Gumbel`]を使う。
//! [`Engine`]は対局用PUCTを実行し、深さを主変化の長さ、ノード数を根の評価を含む
//! シミュレーション数として、終了時の[`crate::search::SearchEvent::Finished`]だけを送る。
//! 読み筋は`lines`の先頭に格納し、その評価値と深さは完了通知の値と一致する。

pub mod driver;
mod engine;
mod error;
pub mod gumbel;
pub(crate) mod move_stats;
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
