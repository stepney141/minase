//! Input feature set specifications and first-layer row indexing for NNUE networks.
//!
//! For each perspective (`Color::Black` or `Color::White`), a chu shogi position is represented by
//! `13_680` perspective-relative base features numbered `0..13_680`:
//!
//! - Indices `0..13_536` encode board pieces as
//!   `(relative_color * 47 + piece_state) * 144 + relative_rank * 12 + file`.
//!   `relative_color` is `0` for friendly pieces and `1` for opponent pieces. `piece_state`
//!   distinguishes `47` combinations of [`minase_core::PieceKind`] and remaining promotion
//!   eligibility (`0..29` for pieces that can no longer promote, indexed by
//!   `PieceKind::index()`, and `29..47` for the 18 unpromoted promotable piece kinds in
//!   `PieceKind::ALL` order). `relative_rank` is `square.rank()` for Black and
//!   `11 - square.rank()` for White, while files are left unflipped.
//! - Indices `13_536..13_680` encode the 144 squares for a lion captured by a non-lion on the
//!   preceding ply (lion-capture restriction target), using the same `relative_rank * 12 + file`
//!   square mapping.
//!
//! At most `145` base features are active in a single perspective (at most one piece on each of
//! the 144 squares plus at most one lion-capture target). Implementations of [`Indexer`] map these
//! base features to first-layer row indices for a given [`FeatureSet`].

mod a;
mod half_kp_vm;
pub use a::A;
pub use half_kp_vm::{HalfKpVm, HalfKpVmContext};

use crate::eval::features::active_features_for;
use minase_core::{Color, Position};
use std::fmt;

/// Supported NNUE input feature sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeatureSet {
    /// Single-bucket feature set containing all board pieces (including kings) and the
    /// lion-capture target.
    A,
    /// King-anchored feature set partitioning non-king pieces and the lion-capture target into 72
    /// horizontal-mirror buckets based on the perspective's royal anchor.
    HalfKpVm,
}

impl FeatureSet {
    /// All supported input feature sets.
    pub const ALL: [FeatureSet; 2] = [Self::A, Self::HalfKpVm];

    /// Returns the immutable [`FeatureSetSpec`] describing dimensions, bucketing, and mirroring
    /// for this feature set.
    pub const fn spec(self) -> FeatureSetSpec {
        let (arch_name, king_buckets, piece_inputs, mirror, factorized) = match self {
            Self::A => ("A", 1, 13_680, Mirror::HalfWidthRotation, false),
            Self::HalfKpVm => ("HalfKPVm", 72, 13_392, Mirror::KingFile, true),
        };
        FeatureSetSpec {
            feature_set: self,
            arch_name,
            king_buckets,
            piece_inputs,
            max_active: 145,
            feature_hash: fnv1a32(arch_name.as_bytes()),
            mirror,
            factorized,
        }
    }

    /// Looks up a [`FeatureSet`] by its case-sensitive architecture description name.
    ///
    /// Returns `None` if `name` does not match any supported feature set.
    pub fn from_arch_name(name: &str) -> Option<FeatureSet> {
        Self::ALL
            .into_iter()
            .find(|set| set.spec().arch_name() == name)
    }
}

/// Dimension, active-feature bound, mirroring, and factorization specification for a
/// [`FeatureSet`].
///
/// Constructed exclusively by [`FeatureSet::spec`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeatureSetSpec {
    feature_set: FeatureSet,
    arch_name: &'static str,
    king_buckets: usize,
    piece_inputs: usize,
    max_active: usize,
    feature_hash: u32,
    mirror: Mirror,
    factorized: bool,
}

impl FeatureSetSpec {
    /// Returns the corresponding [`FeatureSet`].
    pub const fn feature_set(&self) -> FeatureSet {
        self.feature_set
    }
    /// Returns the feature-set name used in tatara architecture description strings.
    pub const fn arch_name(&self) -> &'static str {
        self.arch_name
    }
    /// Returns the number of buckets partitioning the perspective's royal anchor square.
    pub const fn king_buckets(&self) -> usize {
        self.king_buckets
    }
    /// Returns the number of input features per bucket.
    pub const fn piece_inputs(&self) -> usize {
        self.piece_inputs
    }
    /// Returns the total number of first-layer rows (`king_buckets * piece_inputs`).
    pub const fn dimensions(&self) -> usize {
        self.king_buckets * self.piece_inputs
    }
    /// Returns the upper bound on active features per perspective in any position (`145`).
    pub const fn max_active(&self) -> usize {
        self.max_active
    }
    /// Returns the 32-bit FNV-1a hash of [`Self::arch_name`].
    pub const fn feature_hash(&self) -> u32 {
        self.feature_hash
    }
    /// Returns how horizontal mirroring is handled by this feature set.
    pub const fn mirror(&self) -> Mirror {
        self.mirror
    }
    /// Returns whether training augments the input with king-independent virtual factorizer rows.
    pub const fn factorized(&self) -> bool {
        self.factorized
    }
}

/// Horizontal-mirroring convention for an NNUE input feature set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mirror {
    // 設計の根拠は `docs/adr/share-p-type-mirror-weights-in-the-first-layer-and-the-psqt.md` にある。
    /// Mirrors feature pairs in [`FeatureSet::A`] by sharing first-layer rows with a half-width
    /// rotation and equal PSQT weights.
    HalfWidthRotation,
    /// Mirrors the entire board horizontally according to the anchor royal's file in
    /// [`FeatureSet::HalfKpVm`].
    KingFile,
}

const fn fnv1a32(bytes: &[u8]) -> u32 {
    let mut hash = 0x811C_9DC5_u32;
    let mut index = 0;
    while index < bytes.len() {
        hash ^= bytes[index] as u32;
        hash = hash.wrapping_mul(0x0100_0193);
        index += 1;
    }
    hash
}

/// Maps perspective-relative base features (`0..13_680`) to first-layer row indices for a
/// [`FeatureSet`].
pub trait Indexer {
    /// Feature set implemented by this indexer.
    const FEATURE_SET: FeatureSet;
    /// Per-perspective indexing context derived from a position.
    type Context: Copy + PartialEq + Eq + fmt::Debug;
    /// Computes the indexing context for `perspective` in `position`.
    ///
    /// # Errors
    ///
    /// Returns [`AnchorError`] if this feature set requires a unique royal anchor and
    /// `perspective` does not have one.
    fn context(position: &Position, perspective: Color) -> Result<Self::Context, AnchorError>;
    /// Maps a base feature index in `0..13_680` (as defined in the [module docs](self)) to a
    /// first-layer row index under `context`, returning `None` for features excluded by this
    /// feature set.
    ///
    /// # Panics
    ///
    /// Panics if `base >= 13_680`.
    fn row(context: Self::Context, base: usize) -> Option<usize>;
    /// Verifies that every non-terminal position reachable during search from `position` will
    /// preserve a unique indexing context for both perspectives.
    ///
    /// # Errors
    ///
    /// Returns [`AnchorError`] if `position` fails this search-root invariant.
    fn check_search_root(position: &Position) -> Result<(), AnchorError>;
}

/// Enumerates all active base features of `position` for `perspective` and invokes `f` with each
/// mapped first-layer row index accepted by `I`.
pub fn for_each_active_row<I: Indexer>(
    context: I::Context,
    perspective: Color,
    position: &Position,
    mut f: impl FnMut(usize),
) {
    active_features_for(perspective, position, |base| {
        if let Some(row) = I::row(context, base) {
            f(row);
        }
    });
}

/// Reason a unique royal anchor cannot be determined for a king-anchored feature set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorError {
    /// The side has neither a king nor a crown prince on the board.
    MissingRoyal {
        /// Side missing a royal piece.
        color: Color,
    },
    /// The side has two or more kings on the board.
    MultipleKings {
        /// Side with multiple kings.
        color: Color,
    },
    /// The side has no king and two or more crown princes on the board.
    MultiplePrinces {
        /// Side with multiple crown princes.
        color: Color,
    },
    /// The side has two or more pieces combined among crown princes and unpromoted drunk
    /// elephants (returned only by [`Indexer::check_search_root`]).
    PrinceCandidates {
        /// Side with multiple crown-prince candidates.
        color: Color,
    },
}

impl fmt::Display for AnchorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingRoyal { color } => write!(f, "{color:?} has no king or crown prince"),
            Self::MultipleKings { color } => write!(f, "{color:?} has multiple kings"),
            Self::MultiplePrinces { color } => {
                write!(f, "{color:?} has multiple crown princes without a king")
            }
            Self::PrinceCandidates { color } => {
                write!(f, "{color:?} has multiple crown prince candidates")
            }
        }
    }
}
impl std::error::Error for AnchorError {}

#[cfg(test)]
mod tests;
