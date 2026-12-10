use super::super::tests::mirrored;
use super::*;
use minase_core::{
    MoveGenerator, MoveRules, PieceCode, PieceKind, test_util::position_from_codes, test_util::sq,
};

#[test]
fn bucket_boundaries_use_the_board_piece_count() {
    assert_eq!(
        [0, 1, 2, 25, 26, 50, 51, 75, 76, 92, 144].map(piece_count_bucket),
        [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 3]
    );
}

fn with_piece_count(
    initial: &[(Square, Color, PieceKind)],
    filler: impl Iterator<Item = Square>,
    count: usize,
) -> Position {
    let mut pieces: Vec<_> = initial
        .iter()
        .map(|&(square, side, kind)| (square, PieceCode::new(side, kind).unwrap()))
        .collect();
    let pawn = PieceCode::new(Color::Black, PieceKind::Pawn).unwrap();
    pieces.extend(
        filler
            .filter(|s| !initial.iter().any(|&(square, _, _)| square == *s))
            .take(count - initial.len())
            .map(|s| (s, pawn)),
    );
    let position = position_from_codes(Color::Black, &pieces);
    assert_eq!(position.occupied().popcount() as usize, count);
    position
}

#[test]
fn minimum_width_network_selects_four_mirror_symmetric_heads_and_psqts() {
    let mut p = LayerStackParameters {
        width: 2,
        fv_scale: 1,
        ft_biases: vec![0; 2],
        ft_weights: vec![0; FEATURE_COUNT * 2],
        psqt_biases: [0; LAYER_STACK_BUCKETS],
        psqt_weights: vec![0; FEATURE_COUNT * LAYER_STACK_BUCKETS],
        dense: std::array::from_fn(|_| DenseParameters {
            l1_biases: vec![0; 16],
            l1_weights: vec![0; 32],
            l2_biases: vec![0; 32],
            l2_weights: vec![0; 32 * 30],
            output_bias: 0,
            output_weights: vec![0; 32],
        }),
    };
    // The rook produces the first view's pairwise product 126. Only the skip and output bias are used.
    for (bucket, dense) in p.dense.iter_mut().enumerate() {
        dense.l1_weights[30] = (bucket + 1) as i8;
        dense.l1_biases[15] = 3 * bucket as i32;
        dense.output_bias = 40 * bucket as i32;
    }
    let rook_square = sq(3, 4);
    let lion_square = sq(9, 11);
    let rook = PieceCode::new(Color::Black, PieceKind::Rook).unwrap();
    let rook_row = features::feature_index(Color::Black, rook, rook_square);
    let ft = p.ft_weights.as_chunks_mut::<2>().0;
    ft[rook_row] = [127, 128];
    ft[mirror_feature(rook_row)] = [128, 127];
    for (row, values) in [
        (rook_row, [12, 24, 36, 48]),
        (
            features::lion_feature_index(Color::Black, lion_square),
            [18, 36, 54, 72],
        ),
        (
            features::lion_feature_index(Color::White, lion_square),
            [4, 8, 12, 16],
        ),
    ] {
        let psqt = p.psqt_weights.as_chunks_mut::<4>().0;
        psqt[row] = values;
        psqt[mirror_feature(row)] = values;
    }
    let bytes = LayerStackNetwork::new(p).unwrap().encode();
    let sections = super::super::tests::format::sections(&bytes, true, 2);
    let &(_, psqt_start, _) = sections
        .iter()
        .find(|&&(name, _, _)| name == "PSQT weights")
        .unwrap();
    let rook_start = psqt_start + 16 * rook_row;
    assert_eq!(
        bytes[rook_start..rook_start + 16],
        [12_i32, 24, 36, 48].map(i32::to_le_bytes).as_flattened()[..]
    );
    let mut head_l1_bias_starts = sections
        .iter()
        .filter(|&&(name, _, _)| name == "L1 biases")
        .map(|&(_, start, _)| start);
    let mut head_output_bias_starts = sections
        .iter()
        .filter(|&&(name, _, _)| name == "output bias")
        .map(|&(_, start, _)| start);
    for bucket in 0..LAYER_STACK_BUCKETS {
        let l1_skip_start = head_l1_bias_starts.next().unwrap() + 15 * 4;
        assert_eq!(
            bytes[l1_skip_start..l1_skip_start + 4],
            (3 * bucket as i32).to_le_bytes()
        );
        let out_bias_start = head_output_bias_starts.next().unwrap();
        assert_eq!(
            bytes[out_bias_start..out_bias_start + 4],
            (40 * bucket as i32).to_le_bytes()
        );
    }
    let net = LayerStackNetwork::decode(&bytes).unwrap();
    for (bucket, (count, without_lion, with_lion)) in [
        (25, 132, 139),
        (26, 307, 321),
        (60, 482, 503),
        (76, 657, 685),
    ]
    .into_iter()
    .enumerate()
    {
        let mut position = with_piece_count(
            &[
                (sq(0, 0), Color::Black, PieceKind::King),
                (lion_square, Color::White, PieceKind::King),
                (rook_square, Color::Black, PieceKind::Rook),
            ],
            Square::all(),
            count,
        );
        for (lion, expected) in [(None, without_lion), (Some(lion_square), with_lion)] {
            position.set_lion_capture(lion).unwrap();
            let mirror = mirrored(&position);
            assert_ne!(position.piece_at(rook_square), mirror.piece_at(rook_square));
            let acc = net.refresh(&position);
            assert_eq!(
                usize::from(acc.bucket),
                bucket,
                "{count} pieces, lion={lion:?}"
            );
            let expected_psqts = if lion.is_some() {
                [[30, 60, 90, 120], [4, 8, 12, 16]]
            } else {
                [[12, 24, 36, 48], [0; 4]]
            };
            assert_eq!(acc.psqt, expected_psqts);
            assert_eq!(net.evaluate_accumulator(&acc, Color::Black), expected);
            assert_eq!(net.evaluate(&position), expected);
            assert_eq!(net.evaluate(&mirror), expected);
            assert_eq!(net.breakdown(&position).value, expected);
        }
    }
}

#[test]
fn accumulator_updates_all_psqts_across_captures_promotions_and_null_moves() {
    let mut p = super::super::test_util::layer_stack_parameters();
    p.fv_scale = 1;
    for (row, weights) in p.psqt_weights.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let representative = row.min(mirror_feature(row));
        let q = ((representative * 67 + 19) % 211) as i32 - 105;
        *weights = [q, 2 * q, 3 * q, 4 * q];
    }
    for (bucket, head) in p.dense.iter_mut().enumerate() {
        head.output_bias = 101 * bucket as i32;
    }
    let net = LayerStackNetwork::new(p).unwrap();
    let line_start = |count| {
        with_piece_count(
            &[
                (sq(0, 0), Color::Black, PieceKind::King),
                (sq(11, 11), Color::White, PieceKind::King),
                (sq(6, 4), Color::Black, PieceKind::Pawn),
                (sq(5, 7), Color::Black, PieceKind::Pawn),
                (sq(9, 7), Color::Black, PieceKind::Lion),
                (sq(9, 9), Color::White, PieceKind::Rook),
                (sq(5, 3), Color::Black, PieceKind::Lion),
                (sq(5, 4), Color::White, PieceKind::Pawn),
                (sq(5, 5), Color::White, PieceKind::Pawn),
            ],
            Square::all().filter(|s| s.rank() <= 2 && s.file() <= 8),
            count,
        )
    };
    let normal = |from, to| Move {
        from,
        mid: None,
        to,
        promote: false,
    };
    let assert_acc = |pos: &Position, acc: &LayerStackAccumulator, expected_bucket| {
        let full = net.refresh(pos);
        assert_eq!(acc.bucket, expected_bucket);
        assert_eq!(acc.psqt, full.psqt);
        assert_eq!(acc, &full);
        assert_eq!(
            net.evaluate_accumulator(acc, pos.side_to_move()),
            net.evaluate(pos)
        );
    };
    let check_null = |pos: &Position, acc: &LayerStackAccumulator, bucket| {
        let lion = pos
            .lion_capture_square()
            .expect("null must expire the lion feature");
        let mut nulled = pos.clone();
        nulled.make_null_move();
        let mut next = net.new_accumulator();
        net.update_after_null(acc, &mut next, Some(lion));
        assert_ne!(next.psqt, acc.psqt);
        assert_acc(&nulled, &next, bucket);
    };
    let play =
        |pos: &mut Position, acc: &LayerStackAccumulator, mv, capture_count, count, bucket| {
            let mut legal = Vec::new();
            MoveGenerator::standard().generate_moves(pos, &mut legal);
            assert!(
                legal.contains(&mv),
                "{mv:?} in {}",
                minase_core::to_sfen(pos)
            );
            assert_eq!(
                pos.captured_squares(mv).into_iter().flatten().count(),
                capture_count
            );
            let side = pos.side_to_move();
            let quiet_delta = (capture_count == 0).then(|| net.quiet_move_psqt_delta(pos, mv));
            let expired_lion = net.breakdown(pos).lion;
            let undo = pos.make_move_unchecked(mv, MoveRules::standard());
            assert_eq!(pos.occupied().popcount(), count);
            let mut after = net.new_accumulator();
            net.update_after_move(acc, &mut after, pos, &undo);
            assert_acc(pos, &after, bucket);
            if let Some(delta) = quiet_delta {
                let difference = |sums: &LayerStackAccumulator| {
                    let b = usize::from(acc.bucket);
                    i64::from(sums.psqt[side.index()][b] - sums.psqt[side.opposite().index()][b])
                };
                assert!(pos.lion_capture_square().is_none());
                assert_eq!(
                    delta,
                    difference(&after) - difference(acc) + i64::from(expired_lion)
                );
            }
            after
        };

    let mut position = line_start(26);
    position.set_lion_capture(Some(sq(9, 9))).unwrap();
    let mut acc = net.refresh(&position);
    check_null(&position, &acc, 1);
    for (mv, captures, count, bucket) in [
        (normal(sq(6, 4), sq(6, 5)), 0, 26, 1),
        (normal(sq(9, 9), sq(9, 7)), 1, 25, 0),
        (
            Move {
                promote: true,
                ..normal(sq(5, 7), sq(5, 8))
            },
            0,
            25,
            0,
        ),
        (normal(sq(11, 11), sq(10, 11)), 0, 25, 0),
        (
            Move {
                mid: Some(sq(5, 4)),
                ..normal(sq(5, 3), sq(5, 3))
            },
            1,
            24,
            0,
        ),
    ] {
        acc = play(&mut position, &acc, mv, captures, count, bucket);
        if captures == 1 && count == 25 {
            check_null(&position, &acc, 0);
        }
    }

    let mut position = line_start(27);
    let before = net.refresh(&position);
    assert_eq!(before.bucket, 1);
    let double_capture = Move {
        mid: Some(sq(5, 4)),
        ..normal(sq(5, 3), sq(5, 5))
    };
    play(&mut position, &before, double_capture, 2, 25, 0);
}
