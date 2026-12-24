//! Canonical move-to-policy-label mapping (249 planes) and in-place softmax normalization.
//!
//! # Examples
//!
//! ```
//! use minase::nn::{POLICY_SIZE, policy_label, softmax};
//! use minase_core::{MoveGenerator, Position};
//!
//! let pos = Position::initial();
//! let mut moves = Vec::new();
//! MoveGenerator::standard().generate_moves(&pos, &mut moves);
//!
//! let labels: Vec<usize> = moves
//!     .iter()
//!     .map(|&mv| policy_label(mv, pos.side_to_move()))
//!     .collect();
//! assert!(labels.iter().all(|&label| label < POLICY_SIZE));
//!
//! let mut logits = vec![0.0_f32; moves.len()];
//! softmax(&mut logits);
//! assert!((logits.iter().sum::<f32>() - 1.0).abs() < 1e-6);
//! ```

use super::relative_square;
use minase_core::{BOARD_SQUARE_COUNT, Color, Move, Square};

/// Number of policy planes assigned to each origin square (`249`).
pub const POLICY_PLANES: usize = 249;
/// Total number of unpacked policy labels (`249 * 144 = 35,856`).
pub const POLICY_SIZE: usize = POLICY_PLANES * BOARD_SQUARE_COUNT;

/// 手番側から見た筋と段の差を返す。
fn delta(from: Square, to: Square, side: Color) -> (i8, i8) {
    let dx = to.file() as i8 - from.file() as i8;
    let dy = to.rank() as i8 - from.rank() as i8;
    match side {
        Color::Black => (dx, dy),
        Color::White => (-dx, -dy),
    }
}

/// 8方向の単位移動を方策の方向番号へ写す。
fn direction(dx: i8, dy: i8) -> usize {
    match (dx, dy) {
        (0, 1) => 0,
        (1, 1) => 1,
        (1, 0) => 2,
        (1, -1) => 3,
        (0, -1) => 4,
        (-1, -1) => 5,
        (-1, 0) => 6,
        (-1, 1) => 7,
        _ => panic!("not an eight-direction unit step: ({dx}, {dy})"),
    }
}

/// Maps a canonical legal move to its unpacked policy label `plane * 144 + relative_square(mv.from)`.
///
/// `relative_square` equals [`Square::dense_index`] for [`Color::Black`] and `143 - dense_index`
/// for [`Color::White`] (180-degree board rotation). Direction indices `0..8` enumerate
/// side-to-move-relative `(delta_file, delta_rank)` unit vectors in the order `(0, 1)`, `(1, 1)`,
/// `(1, 0)`, `(1, -1)`, `(0, -1)`, `(-1, -1)`, `(-1, 0)`, `(-1, 1)`; for [`Color::White`],
/// coordinate deltas are negated before indexing.
///
/// | Planes | Move family | Plane formula |
/// |---|---|---|
/// | `0..=87` | Direct orthogonal or diagonal move (`mid == None`), unpromoted | `dir * 11 + dist - 1`, `dist` in `1..=11` |
/// | `88..=175` | Direct orthogonal or diagonal move (`mid == None`), promoted | `88 + dir * 11 + dist - 1` |
/// | `176..=183` | Knight-shaped lion jump (`mid == None`, unpromoted) | `176 + k` for `(1, 2)`, `(2, 1)`, `(2, -1)`, `(1, -2)`, `(-1, -2)`, `(-2, -1)`, `(-2, 1)`, `(-1, 2)` |
/// | `184..=239` | Two-step move capturing at `mid` and ending at `to != from` | `184 + first_dir * 7 + packed_second_dir` |
/// | `240..=247` | Stationary capture (*igui*: `mid == Some(_)`, `to == from`) | `240 + first_dir` |
/// | `248` | Pass-like adjacent round-trip move (*jitto*: `mid == None`, `to == from`) | `248` |
///
/// `packed_second_dir` is the `0..7` index obtained from `second_dir` by excluding the reverse of
/// `first_dir` (`(first_dir + 4) % 8`). A distance-2 ray plane covers both direct leaps (lion,
/// kirin, phoenix, horned falcon, and soaring eagle) and two-step moves passing through an empty
/// intermediate square, because canonical [`Move`] values collapse empty-intermediate two-step
/// moves into direct moves (`mid: None`). Distinct canonical legal moves therefore never collide.
/// This function expects canonical moves from [`minase_core::MoveGenerator`], which guarantees an
/// opponent piece occupies `mid` whenever `mid` is `Some`.
///
/// # Panics
///
/// Panics if `mv` has invalid two-step geometry (non-adjacent steps or returning to `from` along
/// the non-*igui* branch), sets `promote: true` on a two-step, *igui*, *jitto*, or knight-shaped
/// move, or has a displacement that cannot be encoded.
///
/// # Examples
///
/// ```
/// use minase::nn::{POLICY_SIZE, policy_label};
/// use minase_core::{Color, Move, Square};
///
/// let mv = Move {
///     from: Square::new(0, 8).unwrap(),
///     mid: None,
///     to: Square::new(0, 7).unwrap(),
///     promote: false,
/// };
/// let label = policy_label(mv, Color::Black);
/// assert!(label < POLICY_SIZE);
/// ```
pub fn policy_label(mv: Move, side_to_move: Color) -> usize {
    let plane = if let Some(mid) = mv.mid {
        assert!(!mv.promote, "two-step moves cannot promote");
        let (dx, dy) = delta(mv.from, mid, side_to_move);
        let first = direction(dx, dy);
        if mv.to == mv.from {
            240 + first
        } else {
            let (dx, dy) = delta(mid, mv.to, side_to_move);
            let second = direction(dx, dy);
            let reverse = (first + 4) % 8;
            assert_ne!(second, reverse);
            184 + first * 7 + second - usize::from(second > reverse)
        }
    } else if mv.from == mv.to {
        assert!(!mv.promote, "stationary moves cannot promote");
        248
    } else {
        let (dx, dy) = delta(mv.from, mv.to, side_to_move);
        if dx == 0 || dy == 0 || dx.abs() == dy.abs() {
            let distance = dx.abs().max(dy.abs()) as usize;
            direction(dx.signum(), dy.signum()) * 11 + distance - 1 + usize::from(mv.promote) * 88
        } else {
            assert!(!mv.promote, "knight-shaped lion jumps cannot promote");
            176 + match (dx, dy) {
                (1, 2) => 0,
                (2, 1) => 1,
                (2, -1) => 2,
                (1, -2) => 3,
                (-1, -2) => 4,
                (-2, -1) => 5,
                (-2, 1) => 6,
                (-1, 2) => 7,
                _ => panic!("move cannot be encoded: {mv:?}"),
            }
        }
    };
    plane * BOARD_SQUARE_COUNT + relative_square(mv.from, side_to_move)
}

/// Normalizes `logits` into probabilities in place by subtracting the maximum, exponentiating,
/// and dividing by the sum.
///
/// Pass only legal-move logits so that illegal moves receive zero probability mass. All input
/// logits must be finite; an empty slice is left unchanged.
///
/// # Examples
///
/// ```
/// use minase::nn::softmax;
///
/// let mut logits = [-1.0_f32, 0.0, 1.0];
/// softmax(&mut logits);
/// assert!((logits.iter().sum::<f32>() - 1.0).abs() < 1e-6);
/// assert!(logits[0] < logits[1] && logits[1] < logits[2]);
/// ```
pub fn softmax(logits: &mut [f32]) {
    if logits.is_empty() {
        return;
    }
    let maximum = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut sum = 0.0;
    for logit in logits.iter_mut() {
        *logit = (*logit - maximum).exp();
        sum += *logit;
    }
    for probability in logits {
        *probability /= sum;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nn::test_support::{random_positions, rotate};
    use minase_core::test_util::sq;
    use minase_core::{MoveGenerator, Rules};
    use std::collections::HashSet;

    /// 方策の仕様表から、盤面を参照せず着手を復元する。
    fn move_from_label(label: usize, side: Color) -> Move {
        const DIRECTIONS: [(i8, i8); 8] = [
            (0, 1),
            (1, 1),
            (1, 0),
            (1, -1),
            (0, -1),
            (-1, -1),
            (-1, 0),
            (-1, 1),
        ];
        const KNIGHT_JUMPS: [(i8, i8); 8] = [
            (1, 2),
            (2, 1),
            (2, -1),
            (1, -2),
            (-1, -2),
            (-2, -1),
            (-2, 1),
            (-1, 2),
        ];
        let from = Square::from_dense(label % 144).unwrap();
        let plane = label / 144;
        let mut mv = Move {
            from,
            mid: None,
            to: from,
            promote: false,
        };
        match plane {
            0..=175 => {
                let ray = plane % 88;
                let (dx, dy) = DIRECTIONS[ray / 11];
                let distance = (ray % 11 + 1) as i8;
                mv.to = from.offset(dx * distance, dy * distance).unwrap();
                mv.promote = plane >= 88;
            }
            176..=183 => {
                let (dx, dy) = KNIGHT_JUMPS[plane - 176];
                mv.to = from.offset(dx, dy).unwrap();
            }
            184..=239 => {
                let first = (plane - 184) / 7;
                let (dx, dy) = DIRECTIONS[first];
                let mid = from.offset(dx, dy).unwrap();
                let (_, &(dx, dy)) = DIRECTIONS
                    .iter()
                    .enumerate()
                    .filter(|&(index, _)| index != (first + 4) % 8)
                    .nth((plane - 184) % 7)
                    .unwrap();
                mv.mid = Some(mid);
                mv.to = mid.offset(dx, dy).unwrap();
            }
            240..=247 => {
                let (dx, dy) = DIRECTIONS[plane - 240];
                mv.mid = Some(from.offset(dx, dy).unwrap());
            }
            248 => {}
            _ => panic!("label outside the policy planes: {label}"),
        }
        if side == Color::White {
            mv.from = rotate(mv.from);
            mv.mid = mv.mid.map(rotate);
            mv.to = rotate(mv.to);
        }
        mv
    }

    // [`policy_label`]の契約: 合法手のラベルは範囲内で、180度回転で不変、盤面なしで逆変換できる。
    #[test]
    fn labels_round_trip_and_are_rotation_invariant_in_random_games() {
        let generator = MoveGenerator::new(Rules::JCSA.moves);
        let positions = random_positions();
        assert!(positions.len() >= 300);
        let mut moves = Vec::new();
        for position in positions {
            moves.clear();
            generator.generate_moves(&position, &mut moves);
            let side = position.side_to_move();
            for &mv in &moves {
                let label = policy_label(mv, side);
                assert!(label < POLICY_SIZE, "{mv:?}: {label}");
                let rotated = Move {
                    from: rotate(mv.from),
                    mid: mv.mid.map(rotate),
                    to: rotate(mv.to),
                    promote: mv.promote,
                };
                assert_eq!(label, policy_label(rotated, side.opposite()));
                assert_eq!(move_from_label(label, side), mv);
            }
        }
    }

    // [`policy_label`]の契約: 全升の正準形の着手の族がラベルを共有せず、仕様表から元の着手へ戻せる。
    #[test]
    fn canonical_move_families_never_share_labels() {
        for from in Square::all() {
            let mut moves = Vec::new();
            for to in Square::all() {
                let dx = (to.file() as i8 - from.file() as i8).abs();
                let dy = (to.rank() as i8 - from.rank() as i8).abs();
                if from == to {
                    moves.push(Move {
                        from,
                        mid: None,
                        to,
                        promote: false,
                    });
                } else if dx == 0 || dy == 0 || dx == dy {
                    for promote in [false, true] {
                        moves.push(Move {
                            from,
                            mid: None,
                            to,
                            promote,
                        });
                    }
                } else if (dx, dy) == (1, 2) || (dx, dy) == (2, 1) {
                    moves.push(Move {
                        from,
                        mid: None,
                        to,
                        promote: false,
                    });
                }
            }
            for dx in -1..=1 {
                for dy in -1..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let Some(mid) = from.offset(dx, dy) else {
                        continue;
                    };
                    for ex in -1..=1 {
                        for ey in -1..=1 {
                            if (ex != 0 || ey != 0)
                                && let Some(to) = mid.offset(ex, ey)
                            {
                                moves.push(Move {
                                    from,
                                    mid: Some(mid),
                                    to,
                                    promote: false,
                                });
                            }
                        }
                    }
                }
            }
            for side in Color::ALL {
                let mut labels = HashSet::new();
                for &mv in &moves {
                    let label = policy_label(mv, side);
                    assert!(label < POLICY_SIZE);
                    assert!(labels.insert(label), "{mv:?}: {label}");
                    assert_eq!(move_from_label(label, side), mv);
                }
            }
        }
    }

    // [`policy_label`]の契約: 不正な経路と、成れない形の成りを内部の不変条件違反として拒む。
    #[test]
    fn invalid_move_shapes_panic() {
        for (mid, to, promote) in [
            (Some(sq(5, 5)), sq(5, 6), false),
            (Some(sq(5, 6)), sq(5, 6), false),
            (Some(sq(5, 7)), sq(5, 8), false),
            (Some(sq(5, 6)), sq(5, 7), true),
            (Some(sq(5, 6)), sq(5, 5), true),
            (None, sq(5, 5), true),
            (None, sq(6, 7), true),
            (None, sq(7, 8), false),
        ] {
            let mv = Move {
                from: sq(5, 5),
                mid,
                to,
                promote,
            };
            assert!(std::panic::catch_unwind(|| policy_label(mv, Color::Black)).is_err());
        }
    }

    // [`softmax`]の契約: 合法手の確率の和は1で、定数加算に不変、空入力はそのままになる。
    #[test]
    fn softmax_normalizes_and_is_invariant_under_constant_shifts() {
        let mut logits = [-2.0, 0.0, 1.0, 3.0];
        let mut shifted = logits.map(|logit| logit + 1000.0);
        softmax(&mut logits);
        softmax(&mut shifted);
        assert!((logits.iter().sum::<f32>() - 1.0).abs() < 1e-6);
        for (&actual, &shifted) in logits.iter().zip(&shifted) {
            assert!((actual - shifted).abs() < 1e-6);
            assert!((0.0..=1.0).contains(&actual));
        }
        // 入力の並びを保ち、隣接する確率の比はlogit差の指数になる。
        for (index, input_gap) in [(0, 2.0_f32), (1, 1.0), (2, 2.0)] {
            let (lower, higher) = (logits[index], logits[index + 1]);
            assert!(
                lower < higher,
                "positions {index} and {}: {lower} >= {higher}",
                index + 1
            );
            let actual = lower / higher;
            let expected = (-input_gap).exp();
            assert!(
                (actual - expected).abs() < 1e-6,
                "position {index}: ratio {actual}, expected {expected}"
            );
        }
        // 逆比の絶対誤差では許容範囲が広がるので、中央は正比の精度も守る。
        let central_ratio = logits[2] / logits[1];
        let expected = std::f32::consts::E;
        assert!(
            (central_ratio - expected).abs() < 1e-6,
            "central ratio {central_ratio}, expected {expected}"
        );
        let mut singleton = [-1000.0];
        softmax(&mut singleton);
        assert!((singleton[0] - 1.0).abs() < 1e-6);
        softmax(&mut []);
    }
}
