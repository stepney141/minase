//! 評価関数に依存しない数値更新、損失、並列処理と配列の入出力。

mod adam;
pub mod checkpoint;
mod hash;
mod io;
mod loss;
pub mod npz;
pub mod parallel;
pub mod pipeline;
mod stopping;
pub mod workers;

pub use adam::{AdamCoefficients, AdamWGroup};
pub use hash::{Sha256Hasher, hex, sha256};
pub use io::atomic_write;
pub(crate) use io::atomic_write_with;
pub use loss::{bce_with_logits, bce_with_logits_gradient};
pub use stopping::{BestEpoch, patience_reached, update_best};

/// 数値計算または配列の入出力の失敗。
#[derive(Debug)]
pub enum Error {
    /// 再開条件が保存時の値と異なる。
    CheckpointMismatch(checkpoint::MismatchField),
    /// 保存された設定に`settings`がない。
    MissingSettings,
    /// 保存された設定に`inputs`がない。
    MissingInputs,
    /// 保存された設定に`preprocessing`がない。
    MissingPreprocessing,
    /// チェックポイントのメタデータ配列の型か形状が異なる。
    CheckpointMetadataShape,
    /// チェックポイントのデータ配列の型か形状が異なる。
    CheckpointArrayShape,
    /// チェックポイントのモデルの種別が異なる。
    CheckpointKindMismatch,
    /// ファイル操作またはスレッドの起動に失敗した。
    Io(std::io::Error),
    /// 引数が演算の定義域にない。
    Invalid(&'static str),
    /// 配列の保存形式が不正、または未対応。
    Format(&'static str),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CheckpointMismatch(field) => write!(f, "checkpoint {field} mismatch"),
            Self::MissingSettings => f.write_str("missing settings"),
            Self::MissingInputs => f.write_str("missing inputs"),
            Self::MissingPreprocessing => f.write_str("missing preprocessing"),
            Self::CheckpointMetadataShape => f.write_str("checkpoint meta dtype or shape"),
            Self::CheckpointArrayShape => f.write_str("checkpoint array dtype or shape"),
            Self::CheckpointKindMismatch => f.write_str("checkpoint kind mismatch"),
            Self::Io(error) => error.fmt(f),
            Self::Invalid(reason) | Self::Format(reason) => f.write_str(reason),
        }
    }
}
impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}
impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}
/// 汎用部品の計算結果。
pub type Result<T> = std::result::Result<T, Error>;
