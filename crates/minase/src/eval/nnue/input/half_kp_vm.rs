use super::{AnchorError, FeatureSet, Indexer};
use crate::eval::features::{BOARD_FEATURE_COUNT, FEATURE_COUNT, PIECE_STATE_COUNT};
use minase_core::{Color, PieceKind, Position};

/// King-anchored [`Indexer`] for [`FeatureSet::HalfKpVm`] that maps non-king features into 72
/// buckets determined by the perspective's royal anchor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HalfKpVm;

/// Royal-anchor bucket and horizontal-mirroring flag for [`HalfKpVm`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HalfKpVmContext {
    bucket: u8,
    mirrored: bool,
}

impl HalfKpVmContext {
    /// Returns the bucket index in `0..72`.
    pub const fn bucket(self) -> usize {
        self.bucket as usize
    }
    /// Returns whether files are mirrored via `11 - file`.
    pub const fn mirrored(self) -> bool {
        self.mirrored
    }
}

impl Indexer for HalfKpVm {
    const FEATURE_SET: FeatureSet = FeatureSet::HalfKpVm;
    type Context = HalfKpVmContext;

    /// Selects the perspective's sole king as the anchor, falling back to its sole crown prince
    /// when no king is present.
    ///
    /// For White, ranks are flipped (`11 - rank`). If the anchor's file is strictly less than 6,
    /// the entire board is mirrored horizontally (`11 - file`). With mirrored file `f` and
    /// perspective-relative rank `r`, the bucket index is `6 * r + (11 - f)`.
    ///
    /// # Errors
    ///
    /// Returns [`AnchorError::MissingRoyal`] if the side has neither a king nor a crown prince,
    /// [`AnchorError::MultipleKings`] if it has more than one king, or
    /// [`AnchorError::MultiplePrinces`] if it has no king and more than one crown prince.
    fn context(position: &Position, perspective: Color) -> Result<Self::Context, AnchorError> {
        let kings = position.pieces_of_kind(perspective, PieceKind::King);
        let anchors = match kings.popcount() {
            0 => {
                let princes = position.pieces_of_kind(perspective, PieceKind::CrownPrince);
                match princes.popcount() {
                    0 => return Err(AnchorError::MissingRoyal { color: perspective }),
                    1 => princes,
                    _ => return Err(AnchorError::MultiplePrinces { color: perspective }),
                }
            }
            1 => kings,
            _ => return Err(AnchorError::MultipleKings { color: perspective }),
        };
        let anchor = anchors
            .into_iter()
            .next()
            .expect("exactly one anchor was checked");
        let mirrored = anchor.file() < 6;
        let file = if mirrored {
            11 - anchor.file()
        } else {
            anchor.file()
        };
        let rank = match perspective {
            Color::Black => anchor.rank(),
            Color::White => 11 - anchor.rank(),
        };
        Ok(HalfKpVmContext {
            bucket: 6 * rank + (11 - file),
            mirrored,
        })
    }

    /// Maps a base feature index in `0..13_680` into the active bucket of `13_392` rows,
    /// excluding both kings.
    ///
    /// In the 47-state piece numbering, state `11` (`PieceKind::King`) is omitted and states
    /// `s > 11` are packed to `s - 1`. Board features map to
    /// `bucket * 13_392 + (relative_color * 46 + packed_state) * 144 + relative_rank * 12 + mirrored_file`,
    /// and lion-capture target features map to
    /// `bucket * 13_392 + 13_248 + relative_rank * 12 + mirrored_file`.
    ///
    /// # Panics
    ///
    /// Panics if `base >= 13_680`.
    fn row(context: Self::Context, base: usize) -> Option<usize> {
        assert!(base < FEATURE_COUNT, "base feature out of range");
        let square = base % 144;
        let file = square % 12;
        let square = square / 12 * 12 + if context.mirrored { 11 - file } else { file };
        let piece_offset = if base < BOARD_FEATURE_COUNT {
            let state = base / 144 % PIECE_STATE_COUNT;
            if state == 11 {
                return None;
            }
            let relative_color = base / (PIECE_STATE_COUNT * 144);
            let state = if state < 11 { state } else { state - 1 };
            (relative_color * 46 + state) * 144
        } else {
            13_248
        };
        Some(context.bucket() * Self::FEATURE_SET.spec().piece_inputs() + piece_offset + square)
    }

    /// Verifies that both sides have at most one king, at most one combined crown prince or
    /// unpromoted drunk elephant, and at least one royal piece.
    ///
    /// Because chu shogi has no piece drops, kings cannot be created by promotion, and only an
    /// unpromoted drunk elephant can promote to a crown prince (a drunk elephant promoted from a
    /// go-between cannot promote again), this guarantees a unique royal anchor in every
    /// non-terminal descendant position. A side that loses its last royal loses immediately before
    /// static evaluation is invoked.
    ///
    /// # Errors
    ///
    /// Returns [`AnchorError::MultipleKings`], [`AnchorError::PrinceCandidates`], or
    /// [`AnchorError::MissingRoyal`] if either side violates these conditions.
    // 王駒をすべて失った側は、評価の前に負けとして処理される（規則第20条、第21条）。
    fn check_search_root(position: &Position) -> Result<(), AnchorError> {
        for color in Color::ALL {
            let kings = position.pieces_of_kind(color, PieceKind::King).popcount();
            if kings > 1 {
                return Err(AnchorError::MultipleKings { color });
            }
            let princes = position
                .pieces_of_kind(color, PieceKind::CrownPrince)
                .popcount();
            let elephants = position
                .pieces_of_kind(color, PieceKind::DrunkElephant)
                .into_iter()
                .filter(|&square| {
                    !position
                        .piece_at(square)
                        .expect("piece set contains a piece")
                        .is_promoted()
                })
                .count();
            if princes as usize + elephants > 1 {
                return Err(AnchorError::PrinceCandidates { color });
            }
            if kings + princes == 0 {
                return Err(AnchorError::MissingRoyal { color });
            }
        }
        Ok(())
    }
}
