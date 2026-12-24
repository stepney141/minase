//! 期待値の根拠はフェーズ2a指示書の整数式、形式、および拒否条件。

use super::layer_stack::LayerStackDense;
use super::test_util::{
    fixed_layer_stack, fixed_simple, layer_stack_parameters, simple_parameters,
    write_layer_stack_fixture,
};
use super::*;
use crate::eval::features::{self, FEATURE_COUNT};
use crate::eval::nnue::input::{A, HalfKpVm, for_each_active_row};
use crate::eval::nnue::transformer::FtAccumulator;
use minase_core::rng::XorShift64;
use minase_core::test_util::{
    bench_positions, position, position_from_codes, reflect_ranks_and_swap_colors,
    sampled_random_positions, sq,
};
use minase_core::{Move, MoveGenerator, MoveRules, PieceCode, PieceKind, Square};
use std::num::NonZeroU64;
use std::{fs, io::ErrorKind, path::PathBuf};

mod correction;
mod direct;
mod format;

const DENSE_WIDTHS: [usize; 9] = [2, 30, 34, 62, 66, 254, 256, 258, 1024];

fn random_dense(width: usize, rng: &mut XorShift64) -> Dense {
    let mut bias = || (rng.next() % 8001) as i32 - 4000;
    let l1_biases = (0..16).map(|_| bias()).collect();
    let l2_biases = (0..32).map(|_| bias()).collect();
    let output_bias = bias();
    let mut weights = |len| (0..len).map(|_| rng.next() as i8).collect();
    Dense {
        l1_biases,
        l1_weights: weights(16 * width),
        l2_biases,
        l2_weights: weights(32 * 30),
        output_bias,
        output_weights: weights(32),
    }
}

/// 要素積をu8で保持し、後段とskipの和を独立に計算する参照。
fn reference_dense(d: &Dense, us: &[i16], them: &[i16]) -> i32 {
    let width = us.len();
    let half = width / 2;
    let mut x = vec![0_u8; width];
    for (part, row) in [us, them].into_iter().enumerate() {
        for i in 0..half {
            let a = i32::from(row[i]).clamp(0, 127);
            let b = i32::from(row[i + half]).clamp(0, 127);
            x[part * half + i] = (a * b / 128) as u8;
        }
    }

    let dot = |bias: i32, weights: &[i8], input: &[u8]| {
        let mut y = i64::from(bias);
        for (i, &x) in input.iter().enumerate() {
            y += i64::from(weights[i]) * i64::from(x);
        }
        y
    };
    let mut z = [0_u8; 30];
    for i in 0..15 {
        let y = dot(d.l1_biases[i], &d.l1_weights[i * width..][..width], &x);
        z[i] = ((y * y) / (1 << 19)).clamp(0, 127) as u8;
        z[15 + i] = (y / 64).clamp(0, 127) as u8;
    }
    let skip = dot(d.l1_biases[15], &d.l1_weights[15 * width..], &x);
    let mut out = i64::from(d.output_bias) + skip;
    for (k, &w) in d.output_weights.iter().enumerate() {
        let y = dot(d.l2_biases[k], &d.l2_weights[k * 30..][..30], &z);
        out += i64::from(w) * (y / 64).clamp(0, 127);
    }
    i32::try_from(out).unwrap()
}

#[test]
fn layer_stack_dense_matches_reference_at_varied_widths() {
    let mut rng = XorShift64::new(NonZeroU64::new(0x929c_1e87).unwrap());
    for width in DENSE_WIDTHS {
        let d = random_dense(width, &mut rng);
        let cases: Vec<_> = (0..64)
            .map(|sample| {
                let [us, them] = [(); 2].map(|()| {
                    (0..width)
                        .map(|_| {
                            if sample < 32 {
                                rng.next() as i16
                            } else {
                                (rng.next() % 160) as i16 - 16
                            }
                        })
                        .collect::<Vec<_>>()
                });
                let expected = reference_dense(&d, &us, &them);
                (us, them, expected)
            })
            .collect();
        let dense = LayerStackDense::new(d);
        for (sample, (us, them, expected)) in cases.into_iter().enumerate() {
            assert_eq!(
                dense.evaluate(&us, &them),
                expected,
                "H={width}, sample={sample}"
            );
        }
    }
}

#[test]
fn layer_stack_dense_preserves_tail_elements_and_perspectives() {
    let mut rng = XorShift64::new(NonZeroU64::new(0x2490_37be).unwrap());
    for width in DENSE_WIDTHS {
        let mut d = random_dense(width, &mut rng);
        let half = width / 2;
        // 末尾成分の変化はskipだけを通り、視点ごとに異なる重みで出力へ届く。
        for (i, row) in d.l1_weights.chunks_exact_mut(width).enumerate() {
            (row[half - 1], row[width - 1]) = if i == 15 { (-3, 5) } else { (0, 0) };
        }
        let zero = vec![0_i16; width];
        let mut both_halves = zero.clone();
        both_halves[half - 1] = 127;
        both_halves[width - 1] = 127;
        let mut smaller = both_halves.clone();
        smaller[width - 1] = 64;
        let cases = [
            (&zero, &zero, 0),
            (&both_halves, &both_halves, (5 - 3) * 126),
            (&smaller, &both_halves, 5 * 126 - 3 * 63),
            (&both_halves, &smaller, 5 * 63 - 3 * 126),
        ];
        let baseline = reference_dense(&d, &zero, &zero);
        let expected = cases.map(|(us, them, delta)| {
            let expected = reference_dense(&d, us, them);
            assert_eq!(expected - baseline, delta, "H={width}");
            expected
        });
        let dense = LayerStackDense::new(d);
        for ((us, them, _), expected) in cases.into_iter().zip(expected) {
            assert_eq!(dense.evaluate(us, them), expected, "H={width}");
        }
    }
}

#[test]
fn layer_stack_dense_matches_reference_at_pair_boundaries() {
    let us = [
        i16::MIN,
        i16::MAX,
        -1,
        0,
        1,
        126,
        127,
        128,
        128,
        127,
        127,
        i16::MAX,
        127,
        127,
        126,
        127,
    ];
    let mut them = us;
    them.rotate_left(us.len() / 2);
    let mut rng = XorShift64::new(NonZeroU64::new(0x5058_8127).unwrap());
    let d = random_dense(us.len(), &mut rng);
    let expected = reference_dense(&d, &us, &them);
    assert_eq!(LayerStackDense::new(d).evaluate(&us, &them), expected);
}

#[test]
fn layer_stack_dense_matches_reference_at_l2_pair_extrema() {
    let row = [0_i16; 2];
    let outputs = [(-128, 32_512 + 37 * 64), (127, -32_258 + 91 * 64)].map(|(weight, bias)| {
        let mut l1_biases = vec![0; 16];
        // 線形の活性化でL2の最後の対が (127, 127) になる。
        l1_biases[13..15].fill(127 * 64);
        let mut d = Dense {
            l1_biases,
            l1_weights: vec![0; 16 * row.len()],
            l2_biases: vec![0; 32],
            l2_weights: vec![0; 32 * 30],
            output_bias: 0,
            output_weights: vec![0; 32],
        };
        // 積和の両端を、L2の活性化が飽和しない出力へそれぞれ移す。
        d.l2_biases[31] = bias;
        d.l2_weights[31 * 30 + 28..].fill(weight);
        d.output_weights[31] = 1;
        let reference = reference_dense(&d, &row, &row);
        let actual = LayerStackDense::new(d).evaluate(&row, &row);
        (reference, actual)
    });
    assert_eq!(outputs, [(37, 37), (91, 91)]);
}

#[test]
fn architecture_and_hashes_match_tatara_formula() {
    let mut layer = format::small_layer();
    layer.fv_scale = 12;
    for (bytes, layer, arch, name, first) in [
        (
            LayerStackNetwork::new(layer).unwrap().encode(),
            true,
            "Features=A(Friend)[13680->2x2],PSQT=1,Network=AffineTransform[1<-32](ClippedReLU[32](AffineTransform[32<-30](SqrClippedReLU[30](AffineTransform[16<-4](InputSlice[4(0:4)]))))),fv_scale=12",
            b"A".as_slice(),
            2,
        ),
        (
            SimpleNetwork::new(format::small_simple()).unwrap().encode(),
            false,
            "Features=HalfKPVm(Friend)[964224->2x2],Network=AffineTransform[1<-32](ClippedReLU[32](AffineTransform[32<-32](ClippedReLU[32](AffineTransformSparseInput[32<-4](InputSlice[4(0:4)]))))),fv_scale=12",
            b"HalfKPVm".as_slice(),
            32,
        ),
    ] {
        let feature = name.iter().fold(0x811C_9DC5_u32, |h, &b| {
            (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
        });
        let ft = feature ^ 4;
        // 指示書の各層の式を、実装の関数を使わず3層分展開する。
        let input = 0xEC42_E90D_u32 ^ 4;
        let l1 = ((0xCC03_DAE4_u32.wrapping_add(first)) ^ (input >> 1) ^ (input << 31))
            .wrapping_add(0x538D_24C7);
        let l2 =
            ((0xCC03_DAE4_u32.wrapping_add(32)) ^ (l1 >> 1) ^ (l1 << 31)).wrapping_add(0x538D_24C7);
        let fc = (0xCC03_DAE4_u32.wrapping_add(1)) ^ (l2 >> 1) ^ (l2 << 31);
        let sections = format::sections(&bytes, layer, 2);
        let section = |key| {
            let &(_, start, end) = sections.iter().find(|&&(name, _, _)| name == key).unwrap();
            &bytes[start..end]
        };
        assert_eq!(section("architecture"), arch.as_bytes());
        assert_eq!(section("ft_hash"), ft.to_le_bytes());
        assert_eq!(section("fc_hash"), fc.to_le_bytes());
        assert_eq!(section("network_hash"), (fc ^ ft).to_le_bytes());
    }
}

fn specimens() -> Vec<Position> {
    bench_positions()
        .into_iter()
        .chain(sampled_random_positions(MoveRules::standard()))
        .collect()
}

/// 固定ネットは静かな局面を区別し、駒割との差を50 cp以内に保つ。
#[test]
fn fixed_layer_stack_dense_contribution_is_visible_and_bounded() {
    let net = fixed_layer_stack();
    let mut values = std::collections::BTreeSet::new();
    let mut max_difference = 0;
    for p in specimens() {
        let b = net.breakdown(&p);
        values.insert(b.dense / b.fv_scale);
        let material: i32 = Square::all()
            .filter_map(|s| p.piece_at(s))
            .map(|piece| {
                let sign = if piece.color().unwrap() == p.side_to_move() {
                    1
                } else {
                    -1
                };
                sign * crate::eval::handcrafted::piece_value(piece.kind().unwrap())
            })
            .sum();
        max_difference = max_difference.max((net.evaluate(&p) - material).abs());
    }
    let maximum = values.iter().map(|v| v.abs()).max().unwrap();
    eprintln!(
        "LayerStack: dense max={maximum} cp, distinct={}, material difference={max_difference} cp",
        values.len()
    );
    assert!((15..=50).contains(&maximum));
    assert!(values.len() >= 20);
    assert!(max_difference <= 50);
}

#[test]
fn fixed_networks_distinguish_initial_legal_moves() {
    let root = Position::initial();
    for net in [
        Network::LayerStack(fixed_layer_stack()),
        Network::Simple(fixed_simple()),
    ] {
        let values: std::collections::BTreeSet<_> = legal_moves(&root)
            .into_iter()
            .map(|mv| {
                let mut child = root.clone();
                child.make_move_unchecked(mv, MoveRules::standard());
                net.evaluate(&child).unwrap()
            })
            .collect();
        eprintln!(
            "{:?}: initial child distinct={}",
            net.feature_set(),
            values.len()
        );
        assert!(values.len() >= 10);
    }
}

#[test]
fn fixed_simple_bench_scores_are_visible() {
    let net = fixed_simple();
    let maximum = bench_positions()
        .iter()
        .map(|p| net.evaluate(p).unwrap().abs())
        .max()
        .unwrap();
    eprintln!("Simple: bench max={maximum} cp");
    assert!(maximum >= 15);
}

/// 第1層もi64で加算し、剰余演算や製品の活性化関数を用いない参照。
fn reference_ft<I: Indexer>(
    p: &Position,
    side: Color,
    width: usize,
    bias: &[i16],
    weights: &[i16],
) -> Vec<i64> {
    let context = I::context(p, side).unwrap();
    let mut rows = Vec::new();
    for_each_active_row::<I>(context, side, p, |row| rows.push(row));
    (0..width)
        .map(|j| {
            i64::from(bias[j])
                + rows
                    .iter()
                    .map(|r| i64::from(weights[r * width + j]))
                    .sum::<i64>()
        })
        .collect()
}
fn reference_layer(p: &Position, side: Color, n: &LayerStackParameters) -> i32 {
    let mut x = Vec::new();
    let mut sums = [0_i64; 2];
    for (part, perspective) in [side, side.opposite()].into_iter().enumerate() {
        let acc = reference_ft::<A>(p, perspective, n.width, &n.ft_biases, &n.ft_weights);
        for i in 0..n.width / 2 {
            x.push((acc[i].clamp(0, 127) * acc[i + n.width / 2].clamp(0, 127)) >> 7);
        }
        features::active_features_for(perspective, p, |r| {
            sums[part] += i64::from(n.psqt_weights[r])
        });
    }
    let mut y = [0_i64; 16];
    for (j, y) in y.iter_mut().enumerate() {
        *y = i64::from(n.l1_biases[j]);
        for (i, &x) in x.iter().enumerate() {
            *y += i64::from(n.l1_weights[j * n.width + i]) * x;
        }
    }
    let mut z = [0_i64; 30];
    for i in 0..15 {
        z[i] = ((y[i] * y[i]) >> 19).clamp(0, 127);
        z[15 + i] = (y[i] >> 6).clamp(0, 127);
    }
    let mut out = i64::from(n.output_bias);
    for k in 0..32 {
        let mut u = i64::from(n.l2_biases[k]);
        for (i, &z) in z.iter().enumerate() {
            u += i64::from(n.l2_weights[k * 30 + i]) * z;
        }
        out += i64::from(n.output_weights[k]) * (u >> 6).clamp(0, 127);
    }
    ((out + y[15] + (sums[0] - sums[1]) / 2) / i64::from(n.fv_scale)).clamp(-28_999, 28_999) as i32
}
fn reference_simple(p: &Position, side: Color, n: &SimpleParameters) -> i32 {
    let mut x = Vec::new();
    for perspective in [side, side.opposite()] {
        let acc = reference_ft::<HalfKpVm>(p, perspective, n.width, &n.ft_biases, &n.ft_weights);
        for a in acc {
            x.push(a.clamp(0, 127));
        }
    }
    let mut h1 = [0_i64; 32];
    for (j, h) in h1.iter_mut().enumerate() {
        *h = i64::from(n.l1_biases[j]);
        for (i, &x) in x.iter().enumerate() {
            *h += i64::from(n.l1_weights[j * 2 * n.width + i]) * x;
        }
        *h = (*h >> 6).clamp(0, 127);
    }
    let mut h2 = [0_i64; 32];
    for (k, h) in h2.iter_mut().enumerate() {
        *h = i64::from(n.l2_biases[k]);
        for (j, &h1) in h1.iter().enumerate() {
            *h += i64::from(n.l2_weights[k * 32 + j]) * h1;
        }
        *h = (*h >> 6).clamp(0, 127);
    }
    let mut out = i64::from(n.output_bias);
    for (k, &h) in h2.iter().enumerate() {
        out += i64::from(n.output_weights[k]) * h;
    }
    (out / i64::from(n.fv_scale)).clamp(-28_999, 28_999) as i32
}
fn mirrored(p: &Position) -> Position {
    let pieces: Vec<_> = p
        .occupied()
        .into_iter()
        .map(|s| (sq(11 - s.file(), s.rank()), p.piece_at(s).unwrap()))
        .collect();
    let mut result = position_from_codes(p.side_to_move(), &pieces);
    result
        .set_lion_capture(
            p.lion_capture_square()
                .map(|square| sq(11 - square.file(), square.rank())),
        )
        .unwrap();
    result
}
fn large_biases(rng: &mut XorShift64, values: &mut [i32]) {
    for value in values {
        let sign = if rng.next().is_multiple_of(2) { 1 } else { -1 };
        *value = sign * ((1 << 24) - (rng.next() % 128) as i32);
    }
}
fn large_layer() -> LayerStackParameters {
    let mut p = layer_stack_parameters();
    p.fv_scale = 4096;
    for v in &mut p.ft_weights {
        *v *= 28;
    }
    for v in &mut p.ft_biases {
        *v *= 3;
    }
    let mut rng = XorShift64::new(NonZeroU64::new(0x9911).unwrap());
    large_biases(&mut rng, &mut p.l1_biases);
    large_biases(&mut rng, &mut p.l2_biases);
    large_biases(&mut rng, std::slice::from_mut(&mut p.output_bias));
    for v in p
        .l1_weights
        .iter_mut()
        .chain(&mut p.l2_weights)
        .chain(&mut p.output_weights)
    {
        *v = rng.next() as i8;
    }
    for row in 0..FEATURE_COUNT {
        if row < features::mirror_feature(row) {
            let v = (rng.next() % (1 << 23)) as i32 - (1 << 22);
            p.psqt_weights[row] = v;
            p.psqt_weights[features::mirror_feature(row)] = v;
        }
    }
    p
}
fn large_simple() -> SimpleParameters {
    let mut p = simple_parameters();
    p.fv_scale = 4096;
    for v in &mut p.ft_weights {
        *v *= 28;
    }
    for v in &mut p.ft_biases {
        *v *= 3;
    }
    let mut rng = XorShift64::new(NonZeroU64::new(0x9922).unwrap());
    large_biases(&mut rng, &mut p.l1_biases);
    large_biases(&mut rng, &mut p.l2_biases);
    large_biases(&mut rng, std::slice::from_mut(&mut p.output_bias));
    for v in p
        .l1_weights
        .iter_mut()
        .chain(&mut p.l2_weights)
        .chain(&mut p.output_weights)
    {
        *v = rng.next() as i8;
    }
    p
}

// 製品の型を試験都合で変更せず、参照用パラメータとネットを同じ生成手順から別々に作る。
#[test]
fn layer_stack_matches_i64_reference_incrementally_and_under_symmetries() {
    for build in [layer_stack_parameters, interior_layer, large_layer] {
        let oracle = build();
        let net = LayerStackNetwork::new(build()).unwrap();
        for mut p in specimens() {
            for side in Color::ALL {
                assert_eq!(
                    net.evaluate_accumulator(&net.refresh(&p), side),
                    reference_layer(&p, side, &oracle)
                );
            }
            assert_eq!(net.evaluate(&p), net.evaluate(&mirrored(&p)));
            assert_eq!(
                net.evaluate(&p),
                net.evaluate(&reflect_ranks_and_swap_colors(&p))
            );
            let before = net.refresh(&p);
            let mut after = net.new_accumulator();
            let moves = legal_moves(&p);
            if let Some(&mv) = moves.first() {
                let undo = p.make_move_unchecked(mv, MoveRules::standard());
                net.update_after_move(&before, &mut after, &p, &undo);
                assert_eq!(after, net.refresh(&p));
                assert_eq!(
                    net.evaluate_accumulator(&after, p.side_to_move()),
                    reference_layer(&p, p.side_to_move(), &oracle)
                );
            }
        }
        for seed in [0x1234, 0x5678, 0x9abc, 0xdef0] {
            let mut rng = XorShift64::new(NonZeroU64::new(seed).unwrap());
            let mut p = Position::initial();
            let mut acc = net.refresh(&p);
            let mut next = net.new_accumulator();
            let assert_position = |p: &Position, acc: &LayerStackAccumulator, ply| {
                let expected = reference_layer(p, p.side_to_move(), &oracle);
                assert_eq!(net.evaluate(p), expected, "seed={seed} ply={ply}");
                assert_eq!(net.evaluate_accumulator(acc, p.side_to_move()), expected);
                assert_eq!(net.evaluate(&mirrored(p)), expected);
                assert_eq!(net.evaluate(&reflect_ranks_and_swap_colors(p)), expected);
            };
            assert_position(&p, &acc, 0);
            let (mut checked_moves, mut checked_nulls) = (0, 0);
            for ply in 1..=128 {
                if !has_royals(&p) {
                    break;
                }
                let moves = legal_moves(&p);
                if moves.is_empty() {
                    break;
                }
                let mv = moves[rng.next() as usize % moves.len()];
                let undo = p.make_move_unchecked(mv, MoveRules::standard());
                net.update_after_move(&acc, &mut next, &p, &undo);
                std::mem::swap(&mut acc, &mut next);
                assert_eq!(acc, net.refresh(&p));
                assert_position(&p, &acc, ply);
                checked_moves += 1;
                let mut nulled = p.clone();
                let lion = p.lion_capture_square();
                nulled.make_null_move();
                net.update_after_null(&acc, &mut next, lion);
                assert_eq!(next, net.refresh(&nulled));
                assert_eq!(
                    net.evaluate_accumulator(&next, nulled.side_to_move()),
                    reference_layer(&nulled, nulled.side_to_move(), &oracle)
                );
                checked_nulls += 1;
            }
            assert!(checked_moves > 0, "seed={seed}: no move was checked");
            assert!(checked_nulls > 0, "seed={seed}: no null update was checked");
        }
    }
}
fn legal_moves(p: &Position) -> Vec<Move> {
    let mut moves = Vec::new();
    MoveGenerator::new(MoveRules::standard()).generate_moves(p, &mut moves);
    moves
}
fn has_royals(p: &Position) -> bool {
    Color::ALL
        .into_iter()
        .all(|s| !p.royal_pieces(s).is_empty())
}

#[test]
fn simple_matches_i64_reference_incrementally_and_under_symmetries() {
    for build in [simple_parameters, interior_simple, large_simple] {
        let oracle = build();
        let net = SimpleNetwork::new(build()).unwrap();
        for mut p in specimens() {
            if !has_royals(&p) {
                assert_missing_royal(&net, &p);
                continue;
            }
            for side in Color::ALL {
                assert_eq!(
                    net.evaluate_for(&p, side).unwrap(),
                    reference_simple(&p, side, &oracle)
                );
            }
            assert_eq!(net.evaluate(&p), net.evaluate(&mirrored(&p)));
            assert_eq!(
                net.evaluate(&p),
                net.evaluate(&reflect_ranks_and_swap_colors(&p))
            );
            let before = net.refresh(&p);
            let mut after = net.new_accumulator();
            if let Some(&mv) = legal_moves(&p).first() {
                let undo = p.make_move_unchecked(mv, MoveRules::standard());
                net.update_after_move(&before, &mut after, &p, &undo);
                assert_eq!(after, net.refresh(&p));
                if has_royals(&p) {
                    assert_eq!(
                        net.evaluate_accumulator(&after, p.side_to_move()),
                        reference_simple(&p, p.side_to_move(), &oracle)
                    );
                }
            }
        }
        for seed in [0x1234, 0x5678, 0x9abc, 0xdef0] {
            let mut rng = XorShift64::new(NonZeroU64::new(seed).unwrap());
            let mut p = Position::initial();
            let mut acc = net.refresh(&p);
            let mut next = net.new_accumulator();
            let assert_position = |p: &Position, acc: &FtAccumulator<HalfKpVm>, ply| {
                let expected = reference_simple(p, p.side_to_move(), &oracle);
                assert_eq!(net.evaluate(p), Ok(expected), "seed={seed} ply={ply}");
                assert_eq!(net.evaluate_accumulator(acc, p.side_to_move()), expected);
                assert_eq!(net.evaluate(&mirrored(p)), Ok(expected));
                assert_eq!(
                    net.evaluate(&reflect_ranks_and_swap_colors(p)),
                    Ok(expected)
                );
            };
            assert_position(&p, &acc, 0);
            let (mut checked_moves, mut checked_nulls) = (0, 0);
            for ply in 1..=128 {
                if !has_royals(&p) {
                    break;
                }
                let moves = legal_moves(&p);
                if moves.is_empty() {
                    break;
                }
                let undo = p.make_move_unchecked(
                    moves[rng.next() as usize % moves.len()],
                    MoveRules::standard(),
                );
                net.update_after_move(&acc, &mut next, &p, &undo);
                std::mem::swap(&mut acc, &mut next);
                assert_eq!(acc, net.refresh(&p));
                if has_royals(&p) {
                    assert_position(&p, &acc, ply);
                } else {
                    assert_missing_royal(&net, &p);
                }
                checked_moves += 1;
                let mut nulled = p.clone();
                let lion = p.lion_capture_square();
                nulled.make_null_move();
                net.update_after_null(&acc, &mut next, lion);
                assert_eq!(next, net.refresh(&nulled));
                if has_royals(&nulled) {
                    assert_eq!(
                        net.evaluate_accumulator(&next, nulled.side_to_move()),
                        reference_simple(&nulled, nulled.side_to_move(), &oracle)
                    );
                }
                checked_nulls += 1;
            }
            assert!(checked_moves > 0, "seed={seed}: no move was checked");
            assert!(checked_nulls > 0, "seed={seed}: no null update was checked");
        }
    }
}

#[test]
fn psqt_reproduces_material_at_all_specified_scales() {
    for scale in [1, 8, 12, 128] {
        let mut p = layer_stack_parameters();
        p.fv_scale = scale;
        p.ft_biases.fill(0);
        p.ft_weights.fill(0);
        p.l1_weights.fill(0);
        p.l2_weights.fill(0);
        p.output_weights.fill(0);
        for w in &mut p.psqt_weights {
            *w = *w / 128 * scale;
        }
        let net = LayerStackNetwork::new(p).unwrap();
        for position in specimens() {
            let expected: i32 = position
                .occupied()
                .into_iter()
                .map(|s| {
                    let piece = position.piece_at(s).unwrap();
                    let sign = if piece.color().unwrap() == position.side_to_move() {
                        1
                    } else {
                        -1
                    };
                    sign * crate::eval::handcrafted::piece_value(piece.kind().unwrap())
                })
                .sum();
            assert_eq!(net.evaluate(&position), expected);
            let b = net.breakdown(&position);
            assert_eq!(b.value, expected);
            assert_eq!(b.fv_scale, scale);
            assert_eq!(b.dense, 0);
            assert_eq!(b.psqt, b.squares.iter().sum::<i32>() / 2);
        }
    }
}

#[test]
fn quiet_delta_and_breakdowns_obey_perspective_and_promotion() {
    use crate::eval::nnue::input::Indexer;

    let mut p = format::small_layer();
    p.psqt_weights.fill(0);
    // 両視点で非対称の値を持たせる。file=5では不成で正、成りで負、file=3では変化なし。
    let cases = [
        (5, false, [8, 3], [18, 4], 9),
        (5, true, [8, 3], [-2, 5], -12),
        (3, false, [8, 3], [1, -4], 0),
    ];
    let squares = |side, file| {
        if side == Color::Black {
            (sq(file, 7), sq(file, 8))
        } else {
            (sq(file, 4), sq(file, 3))
        }
    };
    for side in Color::ALL {
        let pawn = PieceCode::new(side, PieceKind::Pawn).unwrap();
        for (file, promote, start, end, _) in cases {
            let (from, to) = squares(side, file);
            let moved = if promote {
                pawn.promote().unwrap()
            } else {
                pawn
            };
            for (square, piece, weights) in [(from, pawn, start), (to, moved, end)] {
                for (view, weight) in [side, side.opposite()].into_iter().zip(weights) {
                    let row = features::feature_index(view, piece, square);
                    p.psqt_weights[row] = weight;
                    p.psqt_weights[features::mirror_feature(row)] = weight;
                }
            }
        }
    }
    let layer = Network::LayerStack(LayerStackNetwork::new(p).unwrap());
    let Network::LayerStack(net) = &layer else {
        unreachable!()
    };
    let pawn_position = |side, from| {
        let black = PieceCode::new(Color::Black, PieceKind::King).unwrap();
        let white = PieceCode::new(Color::White, PieceKind::King).unwrap();
        let pawn = PieceCode::new(side, PieceKind::Pawn).unwrap();
        position_from_codes(
            side,
            &[(sq(0, 0), black), (sq(11, 11), white), (from, pawn)],
        )
    };
    // 静かな手で評価値が変わっても、Simpleの同点破りは常に0。
    let (from, _) = squares(Color::Black, 5);
    let witness = pawn_position(Color::Black, from);
    let base = features::feature_index(Color::Black, witness.piece_at(from).unwrap(), from);
    let row = HalfKpVm::row(HalfKpVm::context(&witness, Color::Black).unwrap(), base).unwrap();
    let mut simple = format::small_simple();
    simple.ft_weights[2 * row] = 64;
    simple.l1_weights[0] = 64;
    simple.l2_weights[0] = 64;
    simple.output_weights[0] = 12;
    let simple = Network::Simple(SimpleNetwork::new(simple).unwrap());

    for side in Color::ALL {
        for (file, promote, _, _, expected) in cases {
            let (from, to) = squares(side, file);
            let mut p = pawn_position(side, from);
            let mv = Move {
                from,
                to,
                mid: None,
                promote,
            };
            assert!(legal_moves(&p).contains(&mv));
            let before = net.breakdown(&p);
            let delta = layer.quiet_move_delta(&p, mv);
            assert_eq!(delta, expected, "{side:?}: {mv:?}");
            assert_eq!(simple.quiet_move_delta(&p, mv), 0);
            p.make_move_unchecked(mv, MoveRules::standard());
            let after = net.breakdown(&p);
            assert_eq!(before.lion, 0);
            assert_eq!(after.lion, 0);
            // 着手後のbreakdownは手番が逆なので、前の手番の視点に戻す。
            assert_eq!(
                delta,
                -after.squares.iter().map(|&v| i64::from(v)).sum::<i64>()
                    - before.squares.iter().map(|&v| i64::from(v)).sum::<i64>()
            );
        }
    }
}

#[test]
fn simple_breakdown_reports_unscaled_output_across_specimens() {
    let mut params = format::small_simple();
    // 重みは全零なので出力はバイアスのみ。−31 / 12は0方向に切り捨てて−2。
    params.output_bias = -31;
    let simple = SimpleNetwork::new(params).unwrap();
    let positions = specimens();
    assert!(!positions.is_empty());
    for (index, p) in positions.into_iter().enumerate() {
        let missing = Color::ALL
            .into_iter()
            .find(|&side| p.royal_pieces(side).is_empty());
        let expected = missing.map_or(Ok((-31, 12, -2)), |color| {
            Err(AnchorError::MissingRoyal { color })
        });
        assert_eq!(
            simple.breakdown(&p).map(|b| (b.out, b.fv_scale, b.value)),
            expected,
            "specimen={index}"
        );
        let value = expected.map(|(_, _, value)| value);
        assert_eq!(simple.evaluate(&p), value, "specimen={index}");
        for side in Color::ALL {
            assert_eq!(
                simple.evaluate_for(&p, side),
                value,
                "specimen={index}, side={side:?}"
            );
        }
    }
}

#[test]
fn simple_evaluation_reports_which_side_has_no_royal() {
    let simple = SimpleNetwork::new(format::small_simple()).unwrap();
    for (color, king) in [
        (Color::Black, (sq(11, 0), Color::White, PieceKind::King)),
        (Color::White, (sq(0, 11), Color::Black, PieceKind::King)),
    ] {
        let pos = position(Color::Black, &[king]);
        let expected = AnchorError::MissingRoyal { color };
        assert_eq!(
            simple.breakdown(&pos).map(|b| b.value),
            Err(expected),
            "missing {color:?}"
        );
        assert_eq!(simple.evaluate(&pos), Err(expected), "missing {color:?}");
        for side in Color::ALL {
            assert_eq!(
                simple.evaluate_for(&pos, side),
                Err(expected),
                "missing {color:?}, perspective {side:?}"
            );
        }
    }
}

#[test]
fn fixed_layer_stack_file_matches_generator() {
    const REGENERATE: &str = "regenerate with: cargo run -p minase --example regenerate_layer_stack_fixture -- <new file>";
    let bytes = fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/nets/test-layer-stack.bin"
    ))
    .expect(REGENERATE);
    assert!(
        bytes == fixed_layer_stack().encode(),
        "fixed LayerStack fixture differs from the generator; {REGENERATE}"
    );
}

struct FixtureDirectory(PathBuf);

impl FixtureDirectory {
    fn new(test_name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "minase-layer-stack-fixture-{}-{test_name}",
            std::process::id()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for FixtureDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn write_layer_stack_fixture_creates_file_matching_generator() {
    let directory = FixtureDirectory::new("create");
    let path = directory.0.join("fixture.bin");

    write_layer_stack_fixture(&path).unwrap();

    assert!(
        fs::read(path).unwrap() == fixed_layer_stack().encode(),
        "written fixture differs from the generator"
    );
}

#[test]
fn write_layer_stack_fixture_refuses_to_overwrite_existing_file() {
    let directory = FixtureDirectory::new("existing");
    let path = directory.0.join("fixture.bin");
    let original = b"existing contents";
    fs::write(&path, original).unwrap();

    let result = write_layer_stack_fixture(&path);

    assert!(
        fs::read(path).unwrap() == original,
        "existing fixture contents changed"
    );
    assert_eq!(result.unwrap_err().kind(), ErrorKind::AlreadyExists);
}

fn assert_missing_royal(net: &SimpleNetwork, p: &Position) {
    let color = Color::ALL
        .into_iter()
        .find(|&s| p.royal_pieces(s).is_empty())
        .unwrap();
    assert_eq!(net.evaluate(p), Err(AnchorError::MissingRoyal { color }));
    for side in Color::ALL {
        assert_eq!(
            net.evaluate_for(p, side),
            Err(AnchorError::MissingRoyal { color })
        );
    }
}

#[test]
fn lion_capture_expiration_and_null_update_nonzero_psqt() {
    let oracle = large_layer();
    let net = LayerStackNetwork::new(large_layer()).unwrap();
    let simple_oracle = large_simple();
    let simple = SimpleNetwork::new(large_simple()).unwrap();
    let piece = |side, kind| PieceCode::new(side, kind).unwrap();
    let original = position_from_codes(
        Color::Black,
        &[
            (sq(0, 11), piece(Color::Black, PieceKind::King)),
            (sq(11, 0), piece(Color::White, PieceKind::King)),
            (sq(5, 5), piece(Color::Black, PieceKind::Rook)),
            (sq(5, 3), piece(Color::White, PieceKind::Lion)),
            (sq(9, 3), piece(Color::White, PieceKind::Pawn)),
        ],
    );
    for swapped in [false, true] {
        let mut p = if swapped {
            reflect_ranks_and_swap_colors(&original)
        } else {
            original.clone()
        };
        let reflect = |s: minase_core::Square| {
            if swapped {
                sq(s.file(), 11 - s.rank())
            } else {
                s
            }
        };
        let mut before = net.refresh(&p);
        let mut after = net.new_accumulator();
        let mut simple_before = simple.refresh(&p);
        let mut simple_after = simple.new_accumulator();
        for (from, to) in [(sq(5, 5), sq(5, 3)), (sq(9, 3), sq(9, 2))] {
            let mv = Move {
                from: reflect(from),
                to: reflect(to),
                mid: None,
                promote: false,
            };
            assert!(legal_moves(&p).contains(&mv));
            let undo = p.make_move_unchecked(mv, MoveRules::standard());
            net.update_after_move(&before, &mut after, &p, &undo);
            simple.update_after_move(&simple_before, &mut simple_after, &p, &undo);
            assert_eq!(after, net.refresh(&p));
            assert_eq!(simple_after, simple.refresh(&p));
            assert_eq!(
                net.evaluate_accumulator(&after, p.side_to_move()),
                reference_layer(&p, p.side_to_move(), &oracle)
            );
            assert_eq!(
                simple.evaluate_accumulator(&simple_after, p.side_to_move()),
                reference_simple(&p, p.side_to_move(), &simple_oracle)
            );
            let b = net.breakdown(&p);
            let expected_lion = match p.lion_capture_square() {
                Some(lion_square) => {
                    oracle.psqt_weights[features::lion_feature_index(p.side_to_move(), lion_square)]
                        - oracle.psqt_weights
                            [features::lion_feature_index(p.side_to_move().opposite(), lion_square)]
                }
                None => 0,
            };
            assert_eq!(b.lion, expected_lion);
            assert_eq!(b.psqt, (b.squares.iter().sum::<i32>() + expected_lion) / 2);
            let mut nulled = p.clone();
            let lion = p.lion_capture_square();
            nulled.make_null_move();
            let mut null_acc = net.new_accumulator();
            net.update_after_null(&after, &mut null_acc, lion);
            assert_eq!(null_acc, net.refresh(&nulled));
            assert_eq!(
                net.evaluate_accumulator(&null_acc, nulled.side_to_move()),
                reference_layer(&nulled, nulled.side_to_move(), &oracle)
            );
            let mut simple_null = simple.new_accumulator();
            simple.update_after_null(&simple_after, &mut simple_null, lion);
            assert_eq!(simple_null, simple.refresh(&nulled));
            assert_eq!(
                simple.evaluate_accumulator(&simple_null, nulled.side_to_move()),
                reference_simple(&nulled, nulled.side_to_move(), &simple_oracle)
            );
            std::mem::swap(&mut before, &mut after);
            std::mem::swap(&mut simple_before, &mut simple_after);
        }
    }
}

#[test]
fn full_forward_has_specified_skip_psqt_and_truncation_order() {
    let blank_layer = || {
        let mut p = format::small_layer();
        p.l2_weights.fill(0);
        p.output_weights.fill(0);
        p
    };
    let pawn = PieceCode::new(Color::Black, PieceKind::Pawn).unwrap();
    let square = sq(5, 5);
    let position = position_from_codes(Color::Black, &[(square, pawn)]);
    let row = features::feature_index(Color::Black, pawn, square);
    let mirror = features::mirror_feature(row);
    for (a, b, expected) in [
        (127, 100, 99),
        (-5, 100, 0),
        (127, 127, 126),
        (200, 100, 99),
        (i16::MIN, i16::MAX, 0),
        (i16::MAX, i16::MIN, 0),
        (i16::MAX, i16::MAX, 126),
        (0, 128, 0),
        (128, 127, 126),
        (127, 128, 126),
    ] {
        // 構築時の累算上限により、i16::MINだけは実ネットへ入力できない。
        if a == i16::MIN || b == i16::MIN {
            assert_eq!(i32::from(pair(a, b)), expected);
            continue;
        }
        let mut p = blank_layer();
        if a == b {
            p.ft_biases.fill(a);
        } else {
            p.ft_weights[row * 2..row * 2 + 2].copy_from_slice(&[a, b]);
            p.ft_weights[mirror * 2..mirror * 2 + 2].copy_from_slice(&[b, a]);
        }
        // 手番側の要素積だけをskipの出力として観測する。
        p.l1_weights[15 * 2] = 1;
        let net = LayerStackNetwork::new(p).unwrap();
        assert_eq!(net.breakdown(&position).dense, expected, "pair=({a},{b})");
    }
    for (activation, input, expected) in [
        (0, 3000, 17),
        (0, -3000, 17),
        (0, 5000, 47),
        (0, 40_000, 127),
        (15, 3000, 46),
        (15, -1, 0),
        (15, 8200, 127),
    ] {
        let mut p = blank_layer();
        p.l1_biases[0] = input;
        // L2の除数64を打ち消し、L1の平方側または通常側の1成分だけを観測する。
        p.l2_weights[activation] = 64;
        p.output_weights[0] = 1;
        let net = LayerStackNetwork::new(p).unwrap();
        assert_eq!(
            net.breakdown(&position).dense,
            expected,
            "activation={activation}, input={input}"
        );
    }
    for (output, expected) in [(40_000 * 8, 28_999), (-40_000 * 8, -28_999)] {
        let mut p = blank_layer();
        p.fv_scale = 8;
        p.output_bias = output;
        let net = LayerStackNetwork::new(p).unwrap();
        assert_eq!(net.evaluate(&Position::empty(Color::Black)), expected);
    }

    let mut p = layer_stack_parameters();
    p.ft_weights.fill(0);
    p.ft_biases.fill(127);
    p.l1_weights.fill(0);
    p.l2_weights.fill(0);
    p.output_weights.fill(0);
    p.psqt_weights.fill(0);
    p.fv_scale = 8;
    // L1のy0=-3000は平方側17、通常側0。L2のu0=17*64、出力は17*2。
    // skip=-51、PSQT=-3を足して-20、8で割って-2となる。
    p.l1_biases[0] = -3000;
    p.l1_biases[15] = -51;
    p.l2_weights[0] = 64;
    p.output_weights[0] = 2;
    let pawn = PieceCode::new(Color::Black, PieceKind::Pawn).unwrap();
    let square = sq(5, 5);
    let row = features::feature_index(Color::White, pawn, square);
    p.psqt_weights[row] = 7;
    p.psqt_weights[features::mirror_feature(row)] = 7;
    let net = LayerStackNetwork::new(p).unwrap();
    let position = position_from_codes(Color::Black, &[(square, pawn)]);
    let b = net.breakdown(&position);
    assert_eq!(b.dense, -17);
    assert_eq!(b.psqt, -3);
    assert_eq!(b.value, -2);
    assert_eq!(net.evaluate(&position), -2);

    let mut p = simple_parameters();
    p.ft_weights.fill(0);
    p.ft_biases.fill(100);
    p.l1_weights.fill(0);
    p.l2_weights.fill(0);
    p.output_weights.fill(0);
    p.fv_scale = 8;
    // x0=100、L1=(100*64-3200)>>6=50、L2=(50*64)>>6=50。
    // 出力は50*2-117=-17で、除算の結果は-2。
    p.l1_weights[0] = 64;
    p.l1_biases[0] = -3200;
    p.l2_weights[0] = 64;
    p.output_weights[0] = 2;
    p.output_bias = -117;
    let net = SimpleNetwork::new(p).unwrap();
    let b = net.breakdown(&Position::initial()).unwrap();
    assert_eq!(b.out, -17);
    assert_eq!(b.value, -2);
}

#[test]
fn simple_evaluation_propagates_a_typed_anchor_error() {
    let net = Network::Simple(SimpleNetwork::new(format::small_simple()).unwrap());
    let position = position_from_codes(
        Color::Black,
        &[
            (
                sq(11, 11),
                PieceCode::new(Color::White, PieceKind::King).unwrap(),
            ),
            (
                sq(1, 1),
                PieceCode::new(Color::Black, PieceKind::King).unwrap(),
            ),
            (
                sq(2, 2),
                PieceCode::new(Color::Black, PieceKind::King).unwrap(),
            ),
        ],
    );
    let expected = Err(AnchorError::MultipleKings {
        color: Color::Black,
    });
    assert_eq!(net.evaluate(&position), expected);
    for side in Color::ALL {
        assert_eq!(net.evaluate_for(&position, side), expected);
    }
}

// 上限近くのバイアスだけでは活性化が飽和し続けるため、中間の範囲も照合する。
fn interior_biases(values: &mut [i32]) {
    for value in values {
        *value %= 4001;
    }
}
fn interior_layer() -> LayerStackParameters {
    let mut p = large_layer();
    p.fv_scale = 128;
    interior_biases(&mut p.l1_biases);
    interior_biases(&mut p.l2_biases);
    p.output_bias %= 4001;
    // 大きなPSQTだけで最終値が飽和することを避ける。
    for q in &mut p.psqt_weights {
        *q %= 1001;
    }
    p
}
fn interior_simple() -> SimpleParameters {
    let mut p = large_simple();
    p.fv_scale = 128;
    interior_biases(&mut p.l1_biases);
    interior_biases(&mut p.l2_biases);
    p.output_bias %= 4001;
    p
}
