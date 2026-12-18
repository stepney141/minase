use std::{fmt, path::PathBuf};

/// Errors from fitting and exporting a piece-square correction.
#[derive(Debug)]
pub enum Error {
    /// Opening, reading or writing a file failed.
    Io(std::io::Error),
    /// Decoding square counts or encoding the report failed.
    Json(serde_json::Error),
    /// Decoding a teacher record failed.
    Record(minase::training::records::Error),
    /// Converting a position to or from a training sample failed.
    Sample(crate::data::Error),
    /// The input or adjusted network violates its format.
    Network(minase::eval::nnue::FormatError),
    /// The network cannot evaluate the supplied position.
    Position(minase::eval::nnue::input::AnchorError),
    /// A prior standard deviation is not a number.
    Number(std::num::ParseFloatError),
    /// The prior or its inverse variance is not finite and positive.
    InvalidTau(f64),
    /// A prior candidate was supplied twice.
    DuplicateTau(f64),
    /// No prior candidate was supplied.
    MissingTau,
    /// Creating the output directory or writing a file failed.
    Output(PathBuf, std::io::Error),
    /// The count array does not cover the 144 squares.
    Counts(usize),
    /// The selected source contains no dragon horse observations.
    NoHorses,
    /// A Simple network has no independent piece-square table.
    UnsupportedNetwork,
    /// A teacher file was supplied more than once.
    DuplicatePath(PathBuf),
    /// Reading or processing the named input file failed.
    Input(PathBuf, Box<Error>),
    /// A teacher was not produced by alpha-beta search.
    TeacherKind(minase::training::records::TeacherKind),
    /// The teacher provenance or rules differ between inputs.
    MixedTeacher,
    /// The same source seed occurs twice.
    DuplicateSeed(u64),
    /// The input contains no games.
    EmptyTeacher,
    /// The given game is not random self-play.
    Origin(u32),
    /// The given game has no recorded outcome.
    MissingOutcome(u32),
    /// A required split has no eligible games.
    EmptySplit(&'static str),
    /// A fitted scale lies outside the open interval from 50 to 4,000.
    Calibration(usize, f64),
    /// A mean cross entropy is not finite.
    Loss,
    /// A rounded delta or its opposite does not fit a signed 32-bit integer.
    Range(&'static str, f64),
    /// A Cholesky pivot was not positive and finite.
    Pivot(&'static str, usize, f64),
    /// The Newton system or step contains a non-finite value.
    Newton(&'static str),
    /// A non-zero Newton step has no positive predicted decrease.
    Direction(&'static str),
    /// No step size satisfied the sufficient decrease criterion.
    LineSearch(&'static str),
    /// The iteration limit was reached before convergence.
    Convergence(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => e.fmt(f),
            Self::Json(e) => e.fmt(f),
            Self::Record(e) => e.fmt(f),
            Self::Sample(e) => e.fmt(f),
            Self::Network(e) => e.fmt(f),
            Self::Position(e) => e.fmt(f),
            Self::Number(e) => e.fmt(f),
            Self::InvalidTau(v) => write!(
                f,
                "expected a positive tau with representable precision, got {v}"
            ),
            Self::DuplicateTau(v) => write!(f, "duplicate tau {v}"),
            Self::MissingTau => f.write_str("missing tau candidates"),
            Self::Output(p, e) => write!(f, "output {}: {e}", p.display()),
            Self::Counts(n) => write!(f, "expected 144 horse counts, got {n}"),
            Self::NoHorses => f.write_str("no unpromoted dragon horse observations"),
            Self::UnsupportedNetwork => {
                f.write_str("Simple networks do not have an A piece-square table")
            }
            Self::DuplicatePath(p) => write!(f, "duplicate teacher path {}", p.display()),
            Self::Input(p, e) => write!(f, "{}: {e}", p.display()),
            Self::TeacherKind(v) => write!(f, "expected alpha-beta self-play data, got {v:?}"),
            Self::MixedTeacher => {
                f.write_str("mixed rules, generation commits, teacher networks or search budgets")
            }
            Self::DuplicateSeed(v) => write!(f, "duplicate teacher seed {v}"),
            Self::EmptyTeacher => f.write_str("empty teacher file"),
            Self::Origin(id) => write!(f, "game {id} is not random self-play"),
            Self::MissingOutcome(id) => write!(f, "game {id} lacks an outcome"),
            Self::EmptySplit(s) => write!(f, "no eligible games for {s}"),
            Self::Calibration(i, v) => write!(
                f,
                "invalid calibration for band {i}: {v} cp per logit (expected 50 < K < 4000)"
            ),
            Self::Loss => f.write_str("non-finite mean loss"),
            Self::Range(p, v) => write!(f, "correction for {p} exceeds signed range: {v}"),
            Self::Pivot(s, i, v) => write!(f, "{s}: invalid pivot {i}: {v}"),
            Self::Newton(s) => write!(f, "{s}: non-finite Newton system"),
            Self::Direction(s) => write!(f, "{s}: invalid Newton direction"),
            Self::LineSearch(s) => write!(f, "{s}: line search failed"),
            Self::Convergence(s) => write!(f, "{s}: Newton iterations did not converge"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::Json(e) => Some(e),
            Self::Record(e) => Some(e),
            Self::Sample(e) => Some(e),
            Self::Network(e) => Some(e),
            Self::Position(e) => Some(e),
            Self::Number(e) => Some(e),
            Self::Output(_, e) => Some(e),
            Self::Input(_, e) => Some(e.as_ref()),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Self::Json(e)
    }
}

impl From<minase::training::records::Error> for Error {
    fn from(e: minase::training::records::Error) -> Self {
        Self::Record(e)
    }
}

impl From<crate::data::Error> for Error {
    fn from(e: crate::data::Error) -> Self {
        Self::Sample(e)
    }
}

impl From<minase::eval::nnue::FormatError> for Error {
    fn from(e: minase::eval::nnue::FormatError) -> Self {
        Self::Network(e)
    }
}

impl From<minase::eval::nnue::input::AnchorError> for Error {
    fn from(e: minase::eval::nnue::input::AnchorError) -> Self {
        Self::Position(e)
    }
}

impl From<std::num::ParseFloatError> for Error {
    fn from(e: std::num::ParseFloatError) -> Self {
        Self::Number(e)
    }
}
