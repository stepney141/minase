//! 探索方式の選択、オプション、および対局内で持ち越す状態。

use core::{fmt, num::NonZeroUsize};

#[cfg(feature = "native")]
use super::mcts;
use super::{
    SearchHandle, SearchLimits, SearchSnapshot, TranspositionTable, TranspositionTableError,
    alphabeta,
};
use crate::eval::search::PreparedEvaluation;

/// 選ばれた探索方式と、その方式が対局の間に持ち越す状態。
pub enum Searcher {
    /// αβ探索。
    AlphaBeta(alphabeta::Engine),
    /// モンテカルロ木探索。
    #[cfg(feature = "native")]
    Mcts(mcts::Engine),
}

/// 探索方式が宣言する、プロトコルの表記に依存しないオプション。
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SearchOption {
    /// オプションの宣言名。
    pub name: &'static str,
    /// 値の種類と受理する範囲。
    pub kind: SearchOptionKind,
}

/// 探索オプションの値の種類。
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SearchOptionKind {
    /// 真偽値。
    Check {
        /// 既定値。
        default: bool,
    },
    /// 範囲を持つ非負の整数。
    Spin {
        /// 既定値。
        default: usize,
        /// 最小値。境界を含む。
        min: usize,
        /// 最大値。境界を含む。
        max: usize,
    },
    /// 自由な文字列。
    String {
        /// 既定値。空文字列も受理する。
        default: String,
    },
    /// 大文字小文字を区別しない選択肢。
    Combo {
        /// 既定値。
        default: &'static str,
        /// 選択肢の宣言順。
        choices: &'static [&'static str],
    },
}

/// プロトコル層が解析した探索オプションの値。
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SearchOptionValue {
    /// 真偽値オプションの値。
    Check(bool),
    /// 整数オプションの値。
    Spin(usize),
    /// 文字列オプションの値。
    String(String),
    /// 選択肢オプションの値。
    Combo(String),
}

impl fmt::Display for SearchOptionValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Check(value) => value.fmt(formatter),
            Self::Spin(value) => value.fmt(formatter),
            Self::String(value) | Self::Combo(value) => value.fmt(formatter),
        }
    }
}

impl SearchOption {
    /// プロトコルを通さない設定も、宣言された種類と範囲で検査する。
    pub(super) fn validate(&self, value: &SearchOptionValue) -> Result<(), SetOptionError> {
        match (&self.kind, value) {
            (SearchOptionKind::Check { .. }, SearchOptionValue::Check(_)) => {}
            (SearchOptionKind::Spin { min, max, .. }, SearchOptionValue::Spin(value)) => {
                if !(min..=max).contains(&value) {
                    return Err(SetOptionError::OutOfRange {
                        name: self.name,
                        value: *value,
                        min: *min,
                        max: *max,
                    });
                }
            }
            (SearchOptionKind::String { .. }, SearchOptionValue::String(_)) => {}
            (SearchOptionKind::Combo { choices, .. }, SearchOptionValue::Combo(value))
                if choices
                    .iter()
                    .any(|choice| choice.eq_ignore_ascii_case(value)) => {}
            _ => {
                return Err(SetOptionError::InvalidValue {
                    name: self.name,
                    value: value.to_string(),
                });
            }
        }
        Ok(())
    }
}

/// 探索オプションを適用できない理由。
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SetOptionError {
    /// 真偽値として解釈できないプロトコルの入力。
    InvalidCheckValue {
        /// オプションの宣言名。
        name: &'static str,
        /// 指定された値。
        value: String,
    },
    /// 探索方式が宣言していない名前。
    UnknownOption {
        /// 指定された名前。
        name: String,
    },
    /// 宣言された範囲外の整数。
    OutOfRange {
        /// オプションの宣言名。
        name: &'static str,
        /// 指定された値。
        value: usize,
        /// 最小値。
        min: usize,
        /// 最大値。
        max: usize,
    },
    /// 種類または選択肢が宣言と一致しない値。
    InvalidValue {
        /// オプションの宣言名。
        name: &'static str,
        /// 指定された値。
        value: String,
    },
    /// 置換表の確保または容量の変更に失敗した。
    TranspositionTable(TranspositionTableError),
}

impl fmt::Display for SetOptionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidCheckValue { name, .. } => {
                write!(formatter, "{name} must be true or false")
            }
            Self::UnknownOption { name } => write!(formatter, "unknown search option {name}"),
            Self::OutOfRange { name, min, max, .. } => {
                write!(formatter, "{name} must be an integer from {min} to {max}")
            }
            Self::InvalidValue { name, value } => {
                write!(formatter, "invalid {name} value '{value}'")
            }
            Self::TranspositionTable(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for SetOptionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::TranspositionTable(error) => Some(error),
            Self::InvalidCheckValue { .. }
            | Self::UnknownOption { .. }
            | Self::OutOfRange { .. }
            | Self::InvalidValue { .. } => None,
        }
    }
}

/// 探索前の推論器の準備に失敗した理由。
#[derive(Debug)]
pub enum PrepareError {
    /// NNUEのパスが指定されていない。
    MissingEvalFile,
    /// NNUEファイルの読み取りまたは復号の失敗。
    Nnue(crate::eval::nnue::NetworkFileError),
    /// ホストの指定で置換表を確保できない。
    TranspositionTable(TranspositionTableError),
    /// MCTSの勝率尺度が指定されていない。
    #[cfg(feature = "native")]
    MissingScale,
    /// MCTSの勝率尺度が有限の正数でない。
    #[cfg(feature = "native")]
    InvalidScale(String),
    /// 推論に使うネットのパスが指定されていない。
    #[cfg(feature = "native")]
    MissingModel,
    /// TensorRTのキャッシュ先が指定されていない。
    #[cfg(feature = "native")]
    MissingCacheDir,
    /// ネットを読み込めない、または推論セッションを作成できない。
    #[cfg(feature = "native")]
    Network(crate::nn::NnError),
}

impl fmt::Display for PrepareError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingEvalFile => formatter.write_str("required option EvalFile is not set"),
            Self::Nnue(error) => error.fmt(formatter),
            Self::TranspositionTable(error) => error.fmt(formatter),
            #[cfg(feature = "native")]
            Self::MissingScale => formatter.write_str("required option NnCpPerLogit is not set"),
            #[cfg(feature = "native")]
            Self::InvalidScale(value) => write!(
                formatter,
                "NnCpPerLogit must be a positive finite number: '{value}'"
            ),
            #[cfg(feature = "native")]
            Self::MissingModel => formatter.write_str("required option NnModel is not set"),
            #[cfg(feature = "native")]
            Self::MissingCacheDir => {
                formatter.write_str("NnCacheDir must be set for NnBackend tensorrt")
            }
            #[cfg(feature = "native")]
            Self::Network(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for PrepareError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::MissingEvalFile => None,
            #[cfg(feature = "native")]
            Self::MissingModel
            | Self::MissingCacheDir
            | Self::MissingScale
            | Self::InvalidScale(_) => None,
            Self::Nnue(error) => Some(error),
            Self::TranspositionTable(error) => Some(error),
            #[cfg(feature = "native")]
            Self::Network(error) => Some(error),
        }
    }
}

/// 探索スレッドを開始する前の準備に失敗した理由。
#[derive(Clone, Debug)]
pub enum StartError {
    /// ネットが探索の根の王駒構成に対応しない。
    UnsupportedRoot(crate::eval::nnue::input::AnchorError),
    /// ネットが準備されていない。
    NotPrepared,
    /// MCTSの入力または設定が不正。
    #[cfg(feature = "native")]
    Mcts(mcts::Error),
    /// 置換表を確保できない。
    TranspositionTable(TranspositionTableError),
    /// 呼び出したスレッド上で探索を開始できない。
    CurrentThreadSearch(super::SearchError),
}

impl fmt::Display for StartError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedRoot(error) => error.fmt(formatter),
            Self::NotPrepared => formatter.write_str("go requires isready"),
            #[cfg(feature = "native")]
            Self::Mcts(error) => error.fmt(formatter),
            Self::TranspositionTable(error) => error.fmt(formatter),
            Self::CurrentThreadSearch(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for StartError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::UnsupportedRoot(error) => Some(error),
            Self::NotPrepared => None,
            #[cfg(feature = "native")]
            Self::Mcts(error) => Some(error),
            Self::TranspositionTable(error) => Some(error),
            Self::CurrentThreadSearch(error) => Some(error),
        }
    }
}

/// 開始に失敗した探索器と、その原因。
pub struct StartFailure {
    /// 開始前の状態を保持した探索器。
    pub searcher: Searcher,
    /// 探索を開始できなかった理由。
    pub error: StartError,
}

impl fmt::Debug for StartFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("StartFailure")
            .field("error", &self.error)
            .finish_non_exhaustive()
    }
}

impl fmt::Display for StartFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.error.fmt(formatter)
    }
}

impl std::error::Error for StartFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}

impl Searcher {
    /// 置換表を未確保とし、既定のワーカー数でαβ探索器を作る。
    pub fn alpha_beta() -> Self {
        Self::AlphaBeta(alphabeta::Engine::new())
    }

    /// ネットと勝率尺度が未設定のMCTSを作る。
    /// `NnModel`と`NnCpPerLogit`を設定し、`prepare`で準備する。
    #[cfg(feature = "native")]
    pub fn mcts() -> Self {
        Self::Mcts(mcts::Engine::new())
    }

    /// 選ばれた方式のオプションを宣言順に返す。
    pub fn options(&self) -> Vec<SearchOption> {
        match self {
            Self::AlphaBeta(engine) => engine.options(),
            #[cfg(feature = "native")]
            Self::Mcts(engine) => engine.options(),
        }
    }

    /// 宣言どおりの名前でオプションを適用する。
    /// 名前の大文字小文字の照合と文字列の解析はプロトコル層が行う。
    /// 値の種類と範囲は探索器でも検査する。
    ///
    /// # Errors
    /// 名前が未知、値の種類・範囲・選択肢が不正、または必要なメモリを確保できない場合は、
    /// 状態を変えずに元の原因を保持したエラーを返す。
    pub fn set_option(
        &mut self,
        name: &str,
        value: SearchOptionValue,
    ) -> Result<(), SetOptionError> {
        match self {
            Self::AlphaBeta(engine) => engine.set_option(name, value),
            #[cfg(feature = "native")]
            Self::Mcts(engine) => engine.set_option(name, value),
        }
    }

    /// 現在の探索ワーカー数を返す。
    pub fn threads(&self) -> NonZeroUsize {
        match self {
            Self::AlphaBeta(engine) => engine.threads,
            #[cfg(feature = "native")]
            Self::Mcts(_) => super::DEFAULT_THREADS,
        }
    }

    /// 対局をまたいで持ち越さない探索状態を消去する。
    pub fn clear(&mut self) {
        match self {
            Self::AlphaBeta(engine) => engine.clear(),
            #[cfg(feature = "native")]
            Self::Mcts(engine) => engine.clear(),
        }
    }

    /// 探索前に必要な領域と推論器を準備する。
    /// αβ探索ではローカルの評価源を使うか、`EvalFile`を読み、未確保の置換表を既定容量で確保する。
    /// nativeでは置換表の確保の失敗を次の[`Self::start`]で再試行して報告する。
    /// MCTSでは`NnModel`の指定、`NnCpPerLogit`の指定と値の順に検査し、ネットと推論器を準備する。
    ///
    /// # Errors
    /// ネットや勝率尺度などの必須設定がない、尺度が不正、ネットの読み取りや復号、
    /// または推論器の作成に失敗した場合は原因を返す。
    pub fn prepare(&mut self) -> Result<(), PrepareError> {
        match self {
            Self::AlphaBeta(engine) => engine.prepare(),
            #[cfg(feature = "native")]
            Self::Mcts(engine) => engine.prepare(),
        }
    }

    /// 読み込み済みのネットのファイル全体のSHA-256を返す。未読込とPST＋FMでは`None`。
    pub fn network_sha256(&self) -> Option<&[u8; 32]> {
        match self {
            Self::AlphaBeta(engine) => engine
                .evaluation
                .as_ref()
                .and_then(PreparedEvaluation::network_file)
                .map(|file| file.sha256()),
            #[cfg(feature = "native")]
            Self::Mcts(engine) => engine.network_sha256(),
        }
    }

    /// 診断用に準備済みのNNUEを借りる。未準備、MCTS、またはPST＋FMなら`None`。
    pub fn network(&self) -> Option<&std::sync::Arc<crate::eval::nnue::Network>> {
        match self {
            Self::AlphaBeta(engine) => engine
                .evaluation
                .as_ref()
                .and_then(PreparedEvaluation::network_file)
                .map(|file| file.network()),
            #[cfg(feature = "native")]
            Self::Mcts(_) => None,
        }
    }

    #[cfg(feature = "embedded-pst-search")]
    pub(crate) fn uses_embedded_pst_fm(&self) -> bool {
        match self {
            Self::AlphaBeta(engine) => {
                matches!(
                    engine.evaluation,
                    Some(PreparedEvaluation::EmbeddedPstFm(_))
                )
            }
            #[cfg(feature = "native")]
            Self::Mcts(_) => false,
        }
    }

    /// 準備済みの推論器で局面の列を評価する。
    ///
    /// `NnBatchSize`局面ずつ推論し、依頼順の生のlogitを`logits`へ連結し、
    /// 手番側の勝率を`values`へ1局面につき1つ格納する。探索木と局面は変更しない。
    /// 両出力は処理の初めに空にし、失敗時の内容は未規定とする。
    ///
    /// # Errors
    /// αβ探索、未準備、および推論の失敗を原因別に返す。
    /// 各依頼の着手は、その局面に適用する規則の合法手を呼び出し側が渡す。
    #[cfg(feature = "native")]
    pub fn evaluate(
        &mut self,
        queries: &[crate::nn::Query<'_>],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), super::EvaluationError> {
        logits.clear();
        values.clear();
        match self {
            Self::AlphaBeta(_) => Err(super::EvaluationError::UnsupportedSearch),
            Self::Mcts(engine) => engine.evaluate(queries, logits, values),
        }
    }

    /// 診断用に確保済みの置換表を返す。
    pub fn transposition_table(&self) -> Option<&TranspositionTable> {
        match self {
            Self::AlphaBeta(engine) => engine.transposition_table.as_ref(),
            #[cfg(feature = "native")]
            Self::Mcts(_) => None,
        }
    }

    /// 自身を別スレッドへ移して探索を始める。
    /// `ponder`が真なら時間制限は的中の通知まで無効とする。
    ///
    /// 旧探索を置き換える場合は、そのハンドルへ停止を要求して
    /// [`SearchHandle::join`]で回収してから新しい入力を渡す。
    /// 遅れて届いた通知は[`super::SearchEvent::search_id`]で識別する。
    /// 探索ワーカーがパニックした場合は残るワーカーへ停止を通知し、
    /// `join`がペイロードを返す。この場合は`Finished`を送信しない。
    /// MCTSの推論が失敗した場合も`Finished`を送らず、`join`が元の`NnError`を返す。
    ///
    /// # Errors
    /// αβ探索はネットの準備済み状態、根の王駒構成、置換表の確保の順に検査する。
    /// MCTSは推論器、深さ制限、および設定を検査する。
    /// 失敗した場合は探索を始めず、探索器と原因を返す。
    #[allow(clippy::result_large_err)] // 再試行に必要な探索状態を所有権ごと返す。
    pub fn start(
        self,
        snapshot: SearchSnapshot,
        limits: SearchLimits,
        search_id: u64,
        ponder: bool,
    ) -> Result<SearchHandle, StartFailure> {
        match self {
            Self::AlphaBeta(engine) => engine.start(snapshot, limits, search_id, ponder),
            #[cfg(feature = "native")]
            Self::Mcts(engine) => engine.start(snapshot, limits, search_id, ponder),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error;

    // 探索方式の境界は、宣言順と既定値を固定し、プロトコルを通さない不正入力も拒否する。
    #[test]
    fn alpha_beta_options_reject_unknown_names_and_out_of_range_values() {
        let mut searcher = Searcher::alpha_beta();
        let options: Vec<_> = searcher
            .options()
            .into_iter()
            .filter(|option| option.name != "EvalFile")
            .map(|option| {
                let SearchOptionKind::Spin { default, min, max } = option.kind else {
                    panic!("alpha-beta declares only spin options");
                };
                (option.name, default, min, max)
            })
            .collect();
        assert_eq!(
            options,
            [("USI_Hash", 256, 1, 65_536), ("Threads", 1, 1, 256)]
        );
        assert_eq!(searcher.threads().get(), 1);
        assert!(searcher.transposition_table().is_none());
        searcher.histories_mut_for_test().workers[0][0][60][60] = 123;
        for (name, value) in [
            ("USI_Hash", 0),
            ("USI_Hash", 65_537),
            ("Threads", 0),
            ("Threads", 257),
        ] {
            assert!(matches!(
                searcher.set_option(name, SearchOptionValue::Spin(value)),
                Err(SetOptionError::OutOfRange { value: rejected, .. }) if rejected == value
            ));
        }
        assert!(matches!(
            searcher.set_option("Unknown", SearchOptionValue::Spin(1)),
            Err(SetOptionError::UnknownOption { name }) if name == "Unknown"
        ));
        assert_eq!(searcher.threads().get(), 1);
        assert!(searcher.transposition_table().is_none());
        assert_eq!(searcher.histories_for_test().workers[0][0][60][60], 123);
    }

    // メモリ確保の失敗は文字列へ失わず、従来の表示と元のエラー型を保持する。
    #[test]
    fn search_boundary_errors_preserve_allocation_causes_and_messages() {
        let cause = TranspositionTableError::AllocationFailed;
        let option_error = SetOptionError::TranspositionTable(cause);
        assert_eq!(option_error.to_string(), cause.to_string());
        assert_eq!(
            option_error
                .source()
                .unwrap()
                .downcast_ref::<TranspositionTableError>(),
            Some(&cause)
        );
        let start_error = StartError::TranspositionTable(cause);
        assert_eq!(start_error.to_string(), cause.to_string());
        assert_eq!(
            start_error
                .source()
                .unwrap()
                .downcast_ref::<TranspositionTableError>(),
            Some(&cause)
        );
    }

    #[test]
    fn search_options_reject_wrong_value_kinds_without_panicking() {
        assert!(matches!(
            Searcher::alpha_beta().set_option("Threads", SearchOptionValue::String("1".to_owned())),
            Err(SetOptionError::InvalidValue { .. })
        ));
    }

    #[cfg(feature = "native")]
    #[test]
    fn mcts_options_reject_wrong_value_kinds_without_panicking() {
        let mut searcher = Searcher::mcts();
        for (name, value) in [
            ("Threads", SearchOptionValue::Combo("1".to_owned())),
            ("Threads", SearchOptionValue::Check(true)),
            ("VerboseMoveStats", SearchOptionValue::Spin(1)),
            (
                "VerboseMoveStats",
                SearchOptionValue::String("true".to_owned()),
            ),
            (
                "VerboseMoveStats",
                SearchOptionValue::Combo("true".to_owned()),
            ),
            ("NnBackend", SearchOptionValue::Spin(1)),
            ("NnCacheDir", SearchOptionValue::Combo("/cache".to_owned())),
        ] {
            assert!(matches!(
                searcher.set_option(name, value),
                Err(SetOptionError::InvalidValue { .. })
            ));
        }
    }

    #[cfg(feature = "native")]
    #[test]
    fn preparation_error_preserves_the_network_error_source() {
        let error = PrepareError::Network(crate::nn::NnError::RuntimeLibraryPathUnset);
        assert!(matches!(
            error.source().unwrap().downcast_ref::<crate::nn::NnError>(),
            Some(crate::nn::NnError::RuntimeLibraryPathUnset)
        ));
    }
}

#[cfg(test)]
mod test_support;
