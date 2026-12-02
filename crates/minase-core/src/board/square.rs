//! Square coordinates for the 12×12 board.
// 座標系の詳細は board モジュールおよび Square の公開ドキュメントに記載する。

use core::iter::FusedIterator;

/// Number of files (columns) on the 12×12 board (`12`).
pub const BOARD_FILES: u8 = 12;
/// Number of ranks (rows) on the 12×12 board (`12`).
pub const BOARD_RANKS: u8 = 12;
// 規則参照: chu-shogi.md 第4条（12×12の144升）。
/// Total number of valid squares on the 12×12 board (`144`).
pub const BOARD_SQUARE_COUNT: usize = 144;
/// Size of the sentinel-padded raw square index space (`16 * 12 = 192`).
pub const RAW_SQUARE_COUNT: usize = 192;

/// A square on the 12×12 chu shogi board.
///
/// Coordinates use 0-based `file` (`0..12`, west to east, corresponding to USI files `12` down
/// to `1`) and 0-based `rank` (`0..12`, south to north, with rank `0` on
/// [`Color::Black`](crate::Color::Black)'s home edge and rank `11` on
/// [`Color::White`](crate::Color::White)'s home edge, corresponding to USI ranks `l` up to `a`).
///
/// Internally, a square is stored as the raw byte `(rank << 4) | file`, placing each 12-square
/// rank in a 16-slot stride where files `12..16` act as off-board sentinels. Use
/// [`Square::dense_index`] for compact `0..144` indexing without sentinels.
///
/// # Examples
///
/// ```
/// use minase_core::{BOARD_SQUARE_COUNT, Square};
///
/// let sq = Square::new(5, 3).expect("coordinates in 0..12 are valid");
/// assert_eq!(sq.file(), 5);
/// assert_eq!(sq.rank(), 3);
/// assert_eq!(sq.offset(0, 1), Square::new(5, 4));
/// assert_eq!(Square::from_dense(sq.dense_index()), Some(sq));
/// assert_eq!(Square::new(12, 0), None);
/// assert_eq!(Square::all().count(), BOARD_SQUARE_COUNT);
/// ```
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Square(u8);

impl Square {
    /// Creates a square from 0-based `file` and `rank`, returning `None` if out of bounds.
    #[inline]
    pub const fn new(file: u8, rank: u8) -> Option<Self> {
        if file < BOARD_FILES && rank < BOARD_RANKS {
            Some(Self::new_unchecked(file, rank))
        } else {
            None
        }
    }

    /// Creates a square from a raw sentinel-padded value `(rank << 4) | file`.
    ///
    /// Returns `None` if `raw` addresses an off-board sentinel or exceeds the 12×12 board.
    #[inline]
    pub const fn from_raw(raw: u8) -> Option<Self> {
        Self::new(raw & 0x0f, raw >> 4)
    }

    /// Creates a square from a dense index in `0..144`, returning `None` if out of range.
    #[inline]
    pub const fn from_dense(index: usize) -> Option<Self> {
        if index < BOARD_SQUARE_COUNT {
            Some(Self::new_unchecked(
                (index % BOARD_FILES as usize) as u8,
                (index / BOARD_FILES as usize) as u8,
            ))
        } else {
            None
        }
    }

    /// 範囲検査なしで筋と段から升を作る。
    #[inline]
    pub(crate) const fn new_unchecked(file: u8, rank: u8) -> Self {
        Self((rank << 4) | file)
    }

    /// Returns the 0-based file (`0..12`, west to east, corresponding to USI files `12` down to `1`).
    #[inline]
    pub const fn file(self) -> u8 {
        self.0 & 0x0f
    }

    /// Returns the 0-based rank (`0..12`, south to north, with rank `0` at
    /// [`Color::Black`](crate::Color::Black)'s home edge).
    #[inline]
    pub const fn rank(self) -> u8 {
        self.0 >> 4
    }

    /// Returns the sentinel-padded raw byte `(rank << 4) | file`.
    #[inline]
    pub const fn raw(self) -> u8 {
        self.0
    }

    /// Returns [`Self::raw`] widened to `usize` for indexing sentinel-padded arrays of length
    /// [`RAW_SQUARE_COUNT`].
    #[inline]
    pub const fn raw_index(self) -> usize {
        self.0 as usize
    }

    /// Returns the compact index `rank * 12 + file` in `0..144` for dense arrays without sentinels.
    #[inline]
    pub const fn dense_index(self) -> usize {
        self.rank() as usize * BOARD_FILES as usize + self.file() as usize
    }

    /// Shifts this square by `(file_delta, rank_delta)`, returning `None` if the target falls off
    /// the board.
    #[inline]
    pub const fn offset(self, file_delta: i8, rank_delta: i8) -> Option<Self> {
        let file = self.file() as i16 + file_delta as i16;
        let rank = self.rank() as i16 + rank_delta as i16;

        if file >= 0 && file < BOARD_FILES as i16 && rank >= 0 && rank < BOARD_RANKS as i16 {
            Some(Self::new_unchecked(file as u8, rank as u8))
        } else {
            None
        }
    }

    /// Returns an iterator over all 144 valid squares in ascending [`Self::dense_index`] order.
    #[inline]
    pub const fn all() -> SquareRange {
        SquareRange { next_dense: 0 }
    }
}

/// Iterator over all 144 board squares in ascending [`Square::dense_index`] order.
#[derive(Clone, Debug)]
pub struct SquareRange {
    /// 次に返す升の密インデックス。
    next_dense: usize,
}

impl Iterator for SquareRange {
    type Item = Square;

    fn next(&mut self) -> Option<Self::Item> {
        let square = Square::from_dense(self.next_dense)?;
        self.next_dense += 1;
        Some(square)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = BOARD_SQUARE_COUNT - self.next_dense;
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for SquareRange {}
impl FusedIterator for SquareRange {}

#[cfg(test)]
mod tests {
    use super::*;

    // 盤は縦12升・横12升の144升である(第4条)。
    // 升の列挙は重複なく網羅的で、有効な筋・段の組からだけ升を構築できる。
    #[test]
    fn article_4_1_board_enumerates_all_144_squares_exactly_once() {
        let coordinates: Vec<_> = Square::all().map(|s| (s.file(), s.rank())).collect();
        let expected: Vec<_> = (0..12)
            .flat_map(|rank| (0..12).map(move |file| (file, rank)))
            .collect();
        assert_eq!(coordinates, expected);

        // 有効な筋・段の全組から升を構築でき、元の筋・段を復元できる。
        for file in 0..BOARD_FILES {
            for rank in 0..BOARD_RANKS {
                let square = Square::new(file, rank).unwrap();
                assert_eq!((square.file(), square.rank()), (file, rank));
            }
        }

        // 盤外座標(内部0始まりでは筋12・段12以上に相当)からの構築は拒否される。
        for file in 0..=BOARD_FILES {
            assert!(Square::new(file, BOARD_RANKS).is_none());
        }
        for rank in 0..=BOARD_RANKS {
            assert!(Square::new(BOARD_FILES, rank).is_none());
        }
        assert!(Square::new(u8::MAX, 0).is_none());
        assert!(Square::new(0, u8::MAX).is_none());
    }

    // 公開docが定める生値と密インデックスの規約。往復と無効値の拒否も検査する。
    #[test]
    fn square_encodings_round_trip_and_reject_out_of_domain_values() {
        for (square, raw, dense) in [
            (Square::new(0, 1).unwrap(), 16, 12),
            (Square::new(11, 11).unwrap(), 187, 143),
        ] {
            assert_eq!(square.raw(), raw);
            assert_eq!(square.dense_index(), dense);
        }

        let mut dense_seen = [false; BOARD_SQUARE_COUNT];
        let mut raw_image = [false; 256];
        for square in Square::all() {
            assert_eq!(Square::from_dense(square.dense_index()), Some(square));
            assert_eq!(Square::from_raw(square.raw()), Some(square));
            assert_eq!(square.raw_index(), usize::from(square.raw()));
            assert!(!dense_seen[square.dense_index()], "密インデックスの衝突");
            dense_seen[square.dense_index()] = true;
            assert!(!raw_image[square.raw_index()], "生値の衝突");
            raw_image[square.raw_index()] = true;
        }

        // 密インデックスは0..144を過不足なく覆い、範囲外の復号は拒否される。
        assert!(dense_seen.iter().all(|&seen| seen));
        for dense in BOARD_SQUARE_COUNT..2 * BOARD_SQUARE_COUNT {
            assert!(Square::from_dense(dense).is_none());
        }

        // 生値の復号は、ちょうど符号化の像の上でだけ成功する(全単射性)。
        for raw in 0..=u8::MAX {
            assert_eq!(
                Square::from_raw(raw).is_some(),
                raw_image[usize::from(raw)],
                "raw={raw:#04x}"
            );
            if let Some(square) = Square::from_raw(raw) {
                assert_eq!(square.raw(), raw);
            }
        }
    }

    // 実装上の契約として、変位の適用は、移動後の筋・段がともに盤内に収まるとき、
    // そのときに限り成功し、反対側の筋・段への回り込みは決して起こらない。
    // 変位は駒の動きに現れる全種(8方向の1升・2升、桂馬型の跳び。第9条・第12条)を覆う。
    #[test]
    fn offset_succeeds_exactly_when_the_target_stays_on_the_board() {
        use crate::test_util::sq;

        // 四隅と各辺について、盤内へ進む例と盤外へ出る例を対にする。
        for (from, delta, expected) in [
            (sq(0, 0), (1, 1), Some(sq(1, 1))),
            (sq(0, 0), (-1, -1), None),
            (sq(11, 0), (-1, 1), Some(sq(10, 1))),
            (sq(11, 0), (1, -1), None),
            (sq(0, 11), (1, -1), Some(sq(1, 10))),
            (sq(0, 11), (-1, 1), None),
            (sq(11, 11), (-1, -1), Some(sq(10, 10))),
            (sq(11, 11), (1, 1), None),
            (sq(0, 5), (1, 0), Some(sq(1, 5))),
            (sq(0, 5), (-1, 0), None),
            (sq(11, 5), (-1, 0), Some(sq(10, 5))),
            (sq(11, 5), (1, 0), None),
            (sq(5, 0), (0, 1), Some(sq(5, 1))),
            (sq(5, 0), (0, -1), None),
            (sq(5, 11), (0, -1), Some(sq(5, 10))),
            (sq(5, 11), (0, 1), None),
            (sq(1, 5), (-2, 0), None),
            (sq(10, 5), (2, 0), None),
            (sq(5, 1), (0, -2), None),
            (sq(5, 10), (0, 2), None),
            (sq(5, 5), (2, -1), Some(sq(7, 4))),
            (sq(5, 5), (-1, 2), Some(sq(4, 7))),
        ] {
            assert_eq!(
                from.offset(delta.0, delta.1),
                expected,
                "{from:?}, {delta:?}"
            );
        }

        for square in Square::all() {
            for file_delta in -2_i8..=2 {
                for rank_delta in -2_i8..=2 {
                    let file = i16::from(square.file()) + i16::from(file_delta);
                    let rank = i16::from(square.rank()) + i16::from(rank_delta);
                    let expected = if (0..12).contains(&file) && (0..12).contains(&rank) {
                        Some(sq(file as u8, rank as u8))
                    } else {
                        None
                    };
                    assert_eq!(
                        square.offset(file_delta, rank_delta),
                        expected,
                        "{square:?}, {file_delta}, {rank_delta}"
                    );
                    if let Some(target) = expected {
                        assert_eq!(target.offset(-file_delta, -rank_delta), Some(square));
                    }
                }
            }
        }
    }
}
