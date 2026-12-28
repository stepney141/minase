//! αβ探索が使う評価源と、探索の深さごとの累算器。

use super::nnue::{
    DirectAccumulator, DirectNetwork, LayerStackAccumulator, LayerStackNetwork, Network,
    NetworkFile, SimpleNetwork,
    input::{AnchorError, HalfKpVm},
    stats,
    transformer::FtAccumulator,
};
#[cfg(feature = "embedded-pst-search")]
use super::pst::{Pst, accumulator::PstAccumulator};
use crate::search::MAX_PLY;
use minase_core::{Color, Move, Position, Square, position::Undo};
#[cfg(feature = "embedded-pst-search")]
use std::sync::Arc;

/// 準備済みの評価関数とその重み。NNUEの場合はファイルの識別子も持つ。
///
/// PST＋FMはWeb版のローカルセッションからだけ選べる。
/// CLI、CECP、教師生成、および対局比較で`EvalFile`のNNUEを使う契約を変えないためである。
pub(crate) enum PreparedEvaluation {
    Nnue(NetworkFile),
    #[cfg(feature = "embedded-pst-search")]
    EmbeddedPstFm(Arc<Pst>),
}

impl PreparedEvaluation {
    pub(crate) fn weights(&self) -> SearchWeights<'_> {
        match self {
            Self::Nnue(file) => SearchWeights::Nnue(file.network()),
            #[cfg(feature = "embedded-pst-search")]
            Self::EmbeddedPstFm(pst) => SearchWeights::EmbeddedPstFm(pst),
        }
    }

    pub(crate) fn network_file(&self) -> Option<&NetworkFile> {
        match self {
            Self::Nnue(file) => Some(file),
            #[cfg(feature = "embedded-pst-search")]
            Self::EmbeddedPstFm(_) => None,
        }
    }
}

/// 探索ワーカーが共有する読み取り専用の評価源。
/// `embedded-pst-search`なしでは識別子を持たない`&Network`と同じ表現になる。
#[cfg_attr(not(feature = "embedded-pst-search"), repr(transparent))]
#[derive(Clone, Copy)]
pub(crate) enum SearchWeights<'a> {
    Nnue(&'a Network),
    #[cfg(feature = "embedded-pst-search")]
    EmbeddedPstFm(&'a Pst),
}

impl<'a> From<&'a Network> for SearchWeights<'a> {
    fn from(network: &'a Network) -> Self {
        Self::Nnue(network)
    }
}

impl SearchWeights<'_> {
    pub(crate) fn check_search_root(self, position: &Position) -> Result<(), AnchorError> {
        match self {
            Self::Nnue(network) => network.check_search_root(position),
            #[cfg(feature = "embedded-pst-search")]
            Self::EmbeddedPstFm(_) => Ok(()),
        }
    }

    /// 静かな手の同点破りに使う、評価源ごとの線形項の差分。
    #[inline]
    pub(crate) fn quiet_move_delta(self, position: &Position, mv: Move) -> i64 {
        match self {
            Self::Nnue(network) => network.quiet_move_delta(position, mv),
            #[cfg(feature = "embedded-pst-search")]
            Self::EmbeddedPstFm(pst) => pst.quiet_move_pst_delta(position, mv),
        }
    }
}

/// plyごとに累算値を保持し、着手を戻すと親の累算値を再利用する。
pub(crate) enum SearchEvaluator<'a> {
    LayerStack {
        net: &'a LayerStackNetwork,
        accumulators: Vec<LayerStackAccumulator>,
    },
    Direct {
        net: &'a DirectNetwork,
        accumulators: Vec<DirectAccumulator>,
    },
    Simple {
        net: &'a SimpleNetwork,
        accumulators: Vec<FtAccumulator<HalfKpVm>>,
    },
    #[cfg(feature = "embedded-pst-search")]
    EmbeddedPstFm {
        pst: &'a Pst,
        accumulators: Vec<PstAccumulator>,
    },
}

impl<'a> SearchEvaluator<'a> {
    pub(crate) fn new(weights: SearchWeights<'a>, root: &Position) -> Self {
        match weights {
            SearchWeights::Nnue(network) => {
                stats::attach(network.accumulator_stats());
                stats::record(true);
                match network {
                    Network::LayerStack(net) => Self::LayerStack {
                        net,
                        accumulators: std::iter::once(net.refresh(root))
                            .chain((0..MAX_PLY).map(|_| net.new_accumulator()))
                            .collect(),
                    },
                    Network::Direct(net) => Self::Direct {
                        net,
                        accumulators: std::iter::once(net.refresh(root))
                            .chain((0..MAX_PLY).map(|_| net.new_accumulator()))
                            .collect(),
                    },
                    Network::Simple(net) => Self::Simple {
                        net,
                        accumulators: std::iter::once(net.refresh(root))
                            .chain((0..MAX_PLY).map(|_| net.new_accumulator()))
                            .collect(),
                    },
                }
            }
            #[cfg(feature = "embedded-pst-search")]
            SearchWeights::EmbeddedPstFm(pst) => {
                let mut accumulators = Vec::with_capacity(MAX_PLY as usize + 1);
                accumulators.push(pst.refresh_accumulator(root));
                accumulators.resize(MAX_PLY as usize + 1, PstAccumulator::default());
                Self::EmbeddedPstFm { pst, accumulators }
            }
        }
    }
    pub(crate) fn update_after_move(&mut self, ply: u32, position: &Position, undo: &Undo) {
        let index = ply as usize;
        let refreshed = match self {
            Self::LayerStack { net, accumulators } => {
                let (parents, children) = accumulators.split_at_mut(index);
                net.update_after_move(&parents[index - 1], &mut children[0], position, undo)
            }
            Self::Direct { net, accumulators } => {
                let (parents, children) = accumulators.split_at_mut(index);
                net.update_after_move(&parents[index - 1], &mut children[0], position, undo)
            }
            Self::Simple { net, accumulators } => {
                let (parents, children) = accumulators.split_at_mut(index);
                net.update_after_move(&parents[index - 1], &mut children[0], position, undo)
            }
            #[cfg(feature = "embedded-pst-search")]
            Self::EmbeddedPstFm { pst, accumulators } => {
                let (parents, children) = accumulators.split_at_mut(index);
                pst.update_accumulator_after_move(
                    &parents[index - 1],
                    &mut children[0],
                    position,
                    undo,
                );
                return;
            }
        };
        stats::record(refreshed);
    }
    pub(crate) fn update_after_null(&mut self, ply: u32, lion_before: Option<Square>) {
        let index = ply as usize;
        match self {
            Self::LayerStack { net, accumulators } => {
                let (parents, children) = accumulators.split_at_mut(index);
                net.update_after_null(&parents[index - 1], &mut children[0], lion_before);
            }
            Self::Direct { net, accumulators } => {
                let (parents, children) = accumulators.split_at_mut(index);
                net.update_after_null(&parents[index - 1], &mut children[0], lion_before);
            }
            Self::Simple { net, accumulators } => {
                let (parents, children) = accumulators.split_at_mut(index);
                net.update_after_null(&parents[index - 1], &mut children[0], lion_before);
            }
            #[cfg(feature = "embedded-pst-search")]
            Self::EmbeddedPstFm { pst, accumulators } => {
                let (parents, children) = accumulators.split_at_mut(index);
                pst.update_accumulator_after_null(
                    &parents[index - 1],
                    &mut children[0],
                    lion_before,
                );
                return;
            }
        }
        stats::record(false);
    }
    pub(crate) fn evaluate(&self, ply: u32, side: Color) -> i32 {
        match self {
            Self::LayerStack { net, accumulators } => {
                net.evaluate_accumulator(&accumulators[ply as usize], side)
            }
            Self::Direct { net, accumulators } => {
                net.evaluate_accumulator(&accumulators[ply as usize], side)
            }
            Self::Simple { net, accumulators } => {
                net.evaluate_accumulator(&accumulators[ply as usize], side)
            }
            #[cfg(feature = "embedded-pst-search")]
            Self::EmbeddedPstFm { pst, accumulators } => {
                pst.evaluate_accumulator(&accumulators[ply as usize], side)
            }
        }
    }
    #[cfg(feature = "invariants")]
    pub(crate) fn assert_accumulator(&self, position: &Position, ply: u32) {
        fn check<T: PartialEq + std::fmt::Debug>(
            incremental: &T,
            recomputed: T,
            position: &Position,
            ply: u32,
        ) {
            use minase_core::notation::sfen::{SetupPosition, to_extended_sfen};
            use std::fmt::Write;
            if *incremental == recomputed {
                return;
            }
            let mut diagnostic = format!(
                "NNUE accumulator mismatch: zobrist={:#018x}, ply={ply}\nincremental: {incremental:?}\nrecomputed: {recomputed:?}",
                position.zobrist()
            );
            if let Ok(setup) =
                SetupPosition::new(position.clone(), position.lion_capture_square(), 1)
            {
                write!(diagnostic, "\nextended SFEN: {}", to_extended_sfen(&setup))
                    .expect("writing to a String cannot fail");
            }
            panic!("{diagnostic}");
        }
        match self {
            Self::LayerStack { net, accumulators } => check(
                &accumulators[ply as usize],
                net.refresh(position),
                position,
                ply,
            ),
            Self::Direct { net, accumulators } => check(
                &accumulators[ply as usize],
                net.refresh(position),
                position,
                ply,
            ),
            Self::Simple { net, accumulators } => check(
                &accumulators[ply as usize],
                net.refresh(position),
                position,
                ply,
            ),
            #[cfg(feature = "embedded-pst-search")]
            Self::EmbeddedPstFm { pst, accumulators } => {
                pst.assert_accumulator(position, &accumulators[ply as usize], ply);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval::nnue::network::test_util::{fixed_direct, fixed_layer_stack, fixed_simple};
    use minase_core::{MoveGenerator, MoveRules, rng::XorShift64};
    use std::num::NonZeroU64;

    #[test]
    fn move_shape_accumulator_updates_match_full_evaluation_including_article_15_lion_capture() {
        use minase_core::{
            PieceKind,
            test_util::{position, sq},
        };

        let root = position(
            Color::Black,
            &[
                (sq(0, 0), Color::Black, PieceKind::King),
                (sq(11, 11), Color::White, PieceKind::King),
                (sq(9, 5), Color::Black, PieceKind::Rook),
                (sq(9, 8), Color::White, PieceKind::Lion),
                (sq(6, 7), Color::Black, PieceKind::Pawn),
                (sq(3, 3), Color::Black, PieceKind::Lion),
                (sq(3, 4), Color::White, PieceKind::Pawn),
                (sq(3, 5), Color::White, PieceKind::Pawn),
            ],
        );
        let moves = [
            (
                "quiet",
                Move {
                    from: sq(9, 5),
                    mid: None,
                    to: sq(10, 5),
                    promote: false,
                },
                None,
            ),
            (
                "defer",
                Move {
                    from: sq(6, 7),
                    mid: None,
                    to: sq(6, 8),
                    promote: false,
                },
                None,
            ),
            (
                "promote",
                Move {
                    from: sq(6, 7),
                    mid: None,
                    to: sq(6, 8),
                    promote: true,
                },
                None,
            ),
            (
                "senjishi",
                Move {
                    from: sq(9, 5),
                    mid: None,
                    to: sq(9, 8),
                    promote: false,
                },
                Some(sq(9, 8)),
            ),
            (
                "two captures",
                Move {
                    from: sq(3, 3),
                    mid: Some(sq(3, 4)),
                    to: sq(3, 5),
                    promote: false,
                },
                None,
            ),
            (
                "igui",
                Move {
                    from: sq(3, 3),
                    mid: Some(sq(3, 4)),
                    to: sq(3, 3),
                    promote: false,
                },
                None,
            ),
            (
                "jitto",
                Move {
                    from: sq(3, 3),
                    mid: None,
                    to: sq(3, 3),
                    promote: false,
                },
                None,
            ),
        ];
        for network in [
            Network::LayerStack(fixed_layer_stack()),
            Network::Direct(fixed_direct()),
        ] {
            let mut evaluator = SearchEvaluator::new((&network).into(), &root);
            let mut child = root.clone();
            let mut moves_at_origin = Vec::new();
            let mut scratch = Vec::new();
            for name in [
                "JCSA",
                "lishogi",
                "lion-counter:unconditional-non-lion+per-step-protection+promotion:standard+deferred-pawn-last-rank-only+forced-last-rank-promotion+repetition:forbid-any+exhaustion:none+royal-capture-only",
                "lion-counter:protected+promotion:one-move-recovery+repetition:fourfold-draw+exhaustion:standard",
                "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:zone-with-entry-delay+lance-last-rank-rescue+go-between-last-rank-rescue+repetition:forbid-any+exhaustion:standard",
            ] {
                let rules = name.parse::<minase_core::Rules>().unwrap().moves;
                let generator = MoveGenerator::new(rules);
                let mut checked_lion_nulls = 0;
                for (shape, mv, expected_lion) in moves {
                    assert!(
                        generator.is_legal_move(&root, mv, &mut moves_at_origin, &mut scratch),
                        "{name}: {shape}"
                    );
                    let undo = child.make_move_unchecked(mv, rules);
                    let lion = child.lion_capture_square();
                    assert_eq!(lion, expected_lion, "{name}: {shape}");
                    evaluator.update_after_move(1, &child, &undo);
                    for side in Color::ALL {
                        assert_eq!(
                            evaluator.evaluate(1, side),
                            network.evaluate_for(&child, side).unwrap(),
                            "{name}: {shape}, {side:?}"
                        );
                    }
                    #[cfg(feature = "invariants")]
                    evaluator.assert_accumulator(&child, 1);
                    let pass = child.make_null_move();
                    evaluator.update_after_null(2, lion);
                    assert_eq!(
                        evaluator.evaluate(2, child.side_to_move()),
                        network.evaluate(&child).unwrap(),
                        "{name}: {shape} after null"
                    );
                    #[cfg(feature = "invariants")]
                    evaluator.assert_accumulator(&child, 2);
                    checked_lion_nulls += usize::from(lion.is_some());
                    child.unmake_null_move(pass);
                    child.unmake_move(undo);
                    assert_eq!(
                        evaluator.evaluate(0, Color::Black),
                        network.evaluate(&root).unwrap()
                    );
                }
                assert_eq!(checked_lion_nulls, 1, "{name}");
            }
        }
    }

    #[test]
    fn random_games_and_null_moves_match_full_evaluation() {
        for network in [
            Network::LayerStack(fixed_layer_stack()),
            Network::Simple(fixed_simple()),
            Network::Direct(fixed_direct()),
        ] {
            for seed in [0x1234, 0x5678, 0x9abc, 0xdef0] {
                let mut rng = XorShift64::new(NonZeroU64::new(seed).unwrap());
                let mut position = Position::initial();
                network.check_search_root(&position).unwrap();
                let mut evaluator = SearchEvaluator::new((&network).into(), &position);
                assert_eq!(
                    evaluator.evaluate(0, position.side_to_move()),
                    network.evaluate(&position).unwrap()
                );
                let mut checked = [0; 2];
                for ply in 1..=128.min(MAX_PLY) {
                    let is_null = ply % 7 == 0;
                    if is_null {
                        let lion = position.lion_capture_square();
                        position.make_null_move();
                        evaluator.update_after_null(ply, lion);
                    } else {
                        let mut moves = Vec::new();
                        MoveGenerator::standard().generate_moves(&position, &mut moves);
                        if moves.is_empty() {
                            break;
                        }
                        let undo = position.make_move_unchecked(
                            moves[rng.next() as usize % moves.len()],
                            MoveRules::standard(),
                        );
                        evaluator.update_after_move(ply, &position, &undo);
                    }
                    // 最後の王駒の捕獲は探索が詰みとして扱い、静的評価を呼ばない。
                    if Color::ALL
                        .into_iter()
                        .any(|side| position.royal_pieces(side).is_empty())
                    {
                        break;
                    }
                    assert_eq!(
                        evaluator.evaluate(ply, position.side_to_move()),
                        network.evaluate(&position).unwrap(),
                        "seed={seed} ply={ply}"
                    );
                    #[cfg(feature = "invariants")]
                    evaluator.assert_accumulator(&position, ply);
                    checked[usize::from(is_null)] += 1;
                }
                assert!(checked[0] > 0, "seed={seed}: no move was checked");
                assert!(checked[1] > 0, "seed={seed}: no null update was checked");
            }
        }
    }
    #[test]
    fn counts_distinguish_anchor_refresh_moves_and_null_updates() {
        use minase_core::{
            Move, PieceCode, PieceKind,
            test_util::{position_from_codes, sq},
        };
        for network in [
            Network::LayerStack(fixed_layer_stack()),
            Network::Simple(fixed_simple()),
            Network::Direct(fixed_direct()),
        ] {
            let mut position = position_from_codes(
                Color::Black,
                &[
                    (
                        sq(0, 0),
                        PieceCode::new(Color::Black, PieceKind::King).unwrap(),
                    ),
                    (
                        sq(11, 11),
                        PieceCode::new(Color::White, PieceKind::King).unwrap(),
                    ),
                    (
                        sq(5, 5),
                        PieceCode::new(Color::Black, PieceKind::Pawn).unwrap(),
                    ),
                ],
            );
            let mut evaluator = SearchEvaluator::new((&network).into(), &position);
            assert_eq!(
                network.take_accumulator_stats(),
                crate::eval::nnue::AccumulatorStats {
                    refreshes: 1,
                    incremental_updates: 0
                }
            );
            for (ply, from, to) in [(1, sq(5, 5), sq(5, 6)), (2, sq(11, 11), sq(10, 11))] {
                let mv = Move {
                    from,
                    to,
                    mid: None,
                    promote: false,
                };
                let mut moves = Vec::new();
                MoveGenerator::standard().generate_moves(&position, &mut moves);
                assert!(moves.contains(&mv));
                if matches!(network, Network::Simple(_)) {
                    assert_eq!(network.quiet_move_delta(&position, mv), 0);
                }
                let undo = position.make_move_unchecked(mv, MoveRules::standard());
                evaluator.update_after_move(ply, &position, &undo);
                let refreshed = ply == 2 && matches!(network, Network::Simple(_));
                assert_eq!(
                    network.take_accumulator_stats(),
                    crate::eval::nnue::AccumulatorStats {
                        refreshes: u64::from(refreshed),
                        incremental_updates: u64::from(!refreshed)
                    }
                );
            }
            position.make_null_move();
            evaluator.update_after_null(3, None);
            assert_eq!(
                network.take_accumulator_stats(),
                crate::eval::nnue::AccumulatorStats {
                    refreshes: 0,
                    incremental_updates: 1
                }
            );
            assert_eq!(network.take_accumulator_stats().updates(), 0);
            assert_eq!(
                evaluator.evaluate(3, position.side_to_move()),
                network.evaluate(&position).unwrap()
            );
        }
    }

    #[cfg(feature = "embedded-pst-search")]
    #[test]
    fn embedded_pst_search_updates_match_full_evaluation() {
        use crate::eval::pst;
        use minase_core::{
            PieceKind,
            test_util::{position, sq},
        };

        let embeddings: Vec<_> = (0..crate::eval::features::FEATURE_COUNT)
            .map(|feature| {
                let mut row = [0; pst::FM_RANK];
                row[0] = 4 + (feature % 7) as i16;
                row
            })
            .collect();
        let weights = pst::Pst::from_weights_with_fm(
            &vec![[0; 2]; embeddings.len()],
            std::array::from_fn(crate::eval::piece_values::piece_value_of_state),
            600.0,
            minase_core::Rules::JCSA,
            pst::FmWeights {
                embeddings: &embeddings,
                signs: &[1; pst::FM_RANK],
                exponent: 0,
            },
        )
        .unwrap();
        let mut board = position(
            Color::Black,
            &[
                (sq(0, 0), Color::Black, PieceKind::King),
                (sq(11, 11), Color::White, PieceKind::King),
                (sq(5, 8), Color::Black, PieceKind::Pawn),
                (sq(5, 9), Color::White, PieceKind::Pawn),
                (sq(8, 3), Color::Black, PieceKind::Lion),
                (sq(8, 4), Color::White, PieceKind::Pawn),
                (sq(8, 5), Color::White, PieceKind::Pawn),
                (sq(8, 8), Color::White, PieceKind::Rook),
            ],
        );
        assert_ne!(
            pst::evaluate(&weights, &board),
            pst::evaluate_pst(&weights, &board),
            "開始局面の評価にはFMの補正が現れる",
        );
        let mut evaluator = SearchEvaluator::new(SearchWeights::EmbeddedPstFm(&weights), &board);
        let assert_score = |evaluator: &SearchEvaluator<'_>, board: &Position, ply| {
            assert_eq!(
                evaluator.evaluate(ply, board.side_to_move()),
                pst::evaluate(&weights, board),
                "ply={ply}",
            );
            #[cfg(feature = "invariants")]
            evaluator.assert_accumulator(board, ply);
        };
        let mut legal = Vec::new();
        let mut play = |evaluator: &mut SearchEvaluator<'_>, board: &mut Position, ply, mv| {
            legal.clear();
            MoveGenerator::standard().generate_moves(board, &mut legal);
            assert!(legal.contains(&mv), "ply={ply}, move={mv:?}");
            let undo = board.make_move_unchecked(mv, MoveRules::standard());
            evaluator.update_after_move(ply, board, &undo);
            assert_score(evaluator, board, ply);
            undo
        };
        let quiet = |from, to| Move {
            from,
            mid: None,
            to,
            promote: false,
        };
        assert_score(&evaluator, &board, 0);
        for (ply, mv) in (1..).zip([
            quiet(sq(0, 0), sq(1, 0)),
            quiet(sq(11, 11), sq(10, 11)),
            Move {
                promote: true,
                ..quiet(sq(5, 8), sq(5, 9))
            },
            quiet(sq(10, 11), sq(11, 11)),
            Move {
                mid: Some(sq(8, 4)),
                ..quiet(sq(8, 3), sq(8, 5))
            },
        ]) {
            play(&mut evaluator, &mut board, ply, mv);
        }

        // 飛車で獅子を取ると、null moveで手番が変わり、先獅子特徴も消える。
        let capture = play(&mut evaluator, &mut board, 6, quiet(sq(8, 8), sq(8, 5)));
        let lion = board.lion_capture_square().unwrap();
        let null = board.make_null_move();
        evaluator.update_after_null(7, Some(lion));
        assert_score(&evaluator, &board, 7);

        board.unmake_null_move(null);
        assert_score(&evaluator, &board, 6);
        board.unmake_move(capture);
        assert_score(&evaluator, &board, 5);
        play(&mut evaluator, &mut board, 6, quiet(sq(11, 11), sq(10, 11)));
    }
}
