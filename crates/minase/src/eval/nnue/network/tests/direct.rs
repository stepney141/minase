//! DSA1の書式と直接出力SCReLUの仕様から手計算した期待値を使う。

use super::super::test_util::DirectFixture;
use super::*;

#[test]
fn decodes_and_round_trips_the_direct_format() {
    let mut fixture = DirectFixture::empty();
    fixture.biases = [16, 16];
    // 初期配置にはない先獅子の144行の値を分け、同じ長さの2区画の取り違えも検出する。
    let first_lion = fixture.linear.len() - 144;
    fixture.features[first_lion * 2..].fill(-2);
    fixture.linear[first_lion..].fill([3, 4]);
    fixture.bias = -7;
    let bytes = fixture.bytes();
    let network = Network::decode(&bytes).unwrap();
    assert_eq!(network.encode(), bytes);
    assert_eq!(network.feature_set(), FeatureSet::A);
    assert_eq!(network.width(), 2);
    assert_eq!(network.fv_scale(), 1);
    // c = 16 → 2。手番側は2×2、相手側は2×(−2)×2、バイアスは−7。
    assert_eq!(network.evaluate(&Position::initial()), Ok(-11));
}

fn direct_error(bytes: &[u8]) -> FormatError {
    let result = Network::decode(bytes);
    assert!(result.is_err(), "accepted malformed DSA1");
    result.err().unwrap()
}

#[test]
fn direct_rejects_invalid_headers_without_a_body() {
    let mut header = *b"DSA1\x02\0\0\0\x01\0\0\0\xc8\xf6\x0b\xc4";
    header[4] = 3;
    assert_eq!(
        direct_error(&header),
        FormatError::Width { value: "3".into() }
    );
    header[4] = 2;
    header[12] ^= 1;
    assert_eq!(
        direct_error(&header),
        FormatError::Hash {
            section: "ft_hash",
            expected: 0xc40b_f6c8,
            actual: 0xc40b_f6c9,
        }
    );
    header[12] ^= 1;
    for value in [i32::MIN, -1, 0] {
        header[8..12].copy_from_slice(&value.to_le_bytes());
        assert_eq!(
            direct_error(&header),
            FormatError::DirectMultiplier { value }
        );
    }
}

#[test]
fn direct_reports_the_section_of_length_and_marker_errors() {
    let mut bytes = DirectFixture::empty().bytes();
    // DSA1のヘッダは16バイト。合成値はすべて1バイトのLEB128に収まる。
    let mut start = 16;
    for (section, count) in [
        ("FT biases", 2),
        ("FT weights", 27_360),
        ("linear weights", 27_360),
        ("output weights", 4),
    ] {
        let end = start + b"COMPRESSED_LEB128".len() + 4 + count;
        assert_eq!(
            direct_error(&bytes[..end - 1]),
            FormatError::Truncated { section }
        );
        bytes[start] ^= 1;
        assert_eq!(
            direct_error(&bytes[..end]),
            FormatError::LebMagic { section }
        );
        bytes[start] ^= 1;
        start = end;
    }
    assert_eq!(
        direct_error(&bytes[..bytes.len() - 1]),
        FormatError::Truncated {
            section: "output bias"
        }
    );
    bytes.push(0);
    assert_eq!(
        direct_error(&bytes),
        FormatError::TrailingBytes { count: 1 }
    );
}

#[test]
fn direct_rejects_asymmetry_within_arithmetic_bounds() {
    let mut data = DirectFixture::empty();
    data.scale = i32::MAX;
    data.biases[0] = 1;
    assert_eq!(
        direct_error(&data.bytes()),
        FormatError::MirrorBias { component: 0 }
    );
    data.biases[0] = 0;
    data.features[0] = 1;
    assert!(matches!(
        direct_error(&data.bytes()),
        FormatError::MirrorWeight { .. }
    ));
    data.features[0] = 0;
    data.linear[0][1] = 1;
    assert_eq!(
        direct_error(&data.bytes()),
        FormatError::MirrorPsqt { row: 0 }
    );
    data.linear[0][1] = 0;
    for (index, view) in [(1, 0), (3, 1)] {
        data.output[index] += 1;
        assert_eq!(
            direct_error(&data.bytes()),
            FormatError::MirrorOutput { view }
        );
        data.output[index] -= 1;
    }
}

#[test]
fn direct_checks_arithmetic_bounds_with_symmetric_weights() {
    let mut data = DirectFixture::empty();
    data.scale = 1;
    assert!(matches!(
        Network::decode(&data.bytes()),
        Ok(Network::Direct(_))
    ));
    data.scale = i32::MAX;
    // 0行の成分0と、その鏡映先である11行の成分1。
    data.features[0] = i16::MIN;
    data.features[23] = i16::MIN;
    assert!(matches!(
        direct_error(&data.bytes()),
        FormatError::AccumulatorBound { .. }
    ));
    data.features[0] = 0;
    data.features[23] = 0;
    for sign in [-1, 1] {
        data.output.fill(8192 * sign);
        data.bias = 4_161_536 * i32::from(sign);
        let boundary = Network::decode(&data.bytes());
        assert!(boundary.is_ok(), "sign={sign}: {:?}", boundary.err());
        data.bias += i32::from(sign);
        assert_eq!(
            direct_error(&data.bytes()),
            FormatError::DirectBias { value: data.bias }
        );
        data.bias = 0;
        data.output[..2].fill(8193 * sign);
        let error = direct_error(&data.bytes());
        let FormatError::DirectWeight { index, value } = error else {
            panic!("sign={sign}: expected DirectWeight, got {error:?}");
        };
        assert!([0, 1].contains(&index), "invalid weight index: {index}");
        assert_eq!(value, 8193 * sign);
    }
}

#[test]
fn interpolates_all_piece_counts_and_saturates_both_endpoints() {
    let trigger = sq(0, 0);
    let mut fixture = DirectFixture::empty();
    let line = features::lion_feature_index(Color::Black, trigger);
    for row in [line, features::mirror_feature(line)] {
        fixture.linear[row] = [-2160, 720];
    }
    let net = Network::decode(&fixture.bytes()).unwrap();
    let pieces: Vec<_> = Square::all()
        .map(|square| (square, Color::White, PieceKind::Pawn))
        .collect();
    // 線形の項だけを使う。終盤90点から3枚目以降は1枚につき4点下がり、序中盤は−270点。
    for (count, expected) in [(0, 90), (1, 90)]
        .into_iter()
        .chain((0..=90).map(|n| (2 + n as usize, 90 - 4 * n)))
        .chain([(144, -270)])
    {
        let mut p = minase_core::test_util::position(Color::Black, &pieces[..count]);
        p.set_lion_capture(Some(trigger)).unwrap();
        assert_eq!(
            net.evaluate_for(&p, Color::Black),
            Ok(expected),
            "{count} pieces"
        );
    }
}

#[test]
fn applies_clipped_squares_per_view_and_only_its_own_linear_term() {
    let square = sq(5, 7);
    let pawn = PieceCode::new(Color::Black, PieceKind::Pawn).unwrap();
    let pos = minase_core::test_util::position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(11, 11), Color::White, PieceKind::King),
            (square, Color::Black, PieceKind::Pawn),
        ],
    );
    let mut data = DirectFixture::empty();
    for (side, [a, b], linear) in [
        (Color::Black, [128, -1], [720, -18]),
        (Color::White, [16, 32], [0, 720]),
    ] {
        let row = features::feature_index(side, pawn, square);
        let mirror = features::mirror_feature(row);
        data.linear[row] = linear;
        data.linear[mirror] = linear;
        data.features[2 * row..2 * row + 2].copy_from_slice(&[a, b]);
        data.features[2 * mirror..2 * mirror + 2].copy_from_slice(&[b, a]);
    }
    let net = Network::decode(&data.bytes()).unwrap();
    // 先手は126 + 0、後手は2 + 8。q = 1。−882 / 720は0方向に切り捨てる。
    for p in [pos.clone(), mirrored(&pos)] {
        assert_eq!(net.evaluate_for(&p, Color::Black), Ok(126 - 2 * 10 - 1));
        assert_eq!(net.evaluate_for(&p, Color::White), Ok(10 - 2 * 126 + 89));
    }
}

#[test]
fn rounds_ties_towards_positive_infinity_and_clamps_only_the_sum() {
    let mut data = DirectFixture::empty();
    let pos = Position::initial();
    for (scale, cases) in [
        (32_768, [(-3, -1), (-1, 0), (1, 1), (3, 2)]),
        (16_384, [(-3, -1), (-1, 0), (1, 0), (3, 1)]),
    ] {
        data.scale = scale;
        for (bias, expected) in cases {
            data.bias = bias;
            assert_eq!(
                Network::decode(&data.bytes()).unwrap().evaluate(&pos),
                Ok(expected),
                "scale={scale}, bias={bias}"
            );
        }
    }
    data.scale = 32_768;
    // 初期配置の先手玉とその鏡映位置だけに重みを与え、線形の項を±2,000点にする。
    let square = pos.royal_pieces(Color::Black).into_iter().next().unwrap();
    let row = features::feature_index(Color::Black, pos.piece_at(square).unwrap(), square);
    for sign in [-1, 1] {
        for feature in [row, features::mirror_feature(row)] {
            data.linear[feature] = [-16_000 * sign, 0];
        }
        for (bias, expected) in [(60_000, 28_000), (62_000, 28_999)] {
            data.bias = bias * i32::from(sign);
            let net = Network::decode(&data.bytes()).unwrap();
            assert_eq!(net.evaluate(&pos), Ok(expected * i32::from(sign)));
        }
    }
}

#[test]
fn quiet_order_uses_unrounded_own_delta_and_promotion() {
    let mut data = DirectFixture::empty();
    let from = sq(5, 7);
    let to = sq(5, 8);
    let pawn = PieceCode::new(Color::Black, PieceKind::Pawn).unwrap();
    let pos = minase_core::test_util::position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(11, 11), Color::White, PieceKind::King),
            (from, Color::Black, PieceKind::Pawn),
        ],
    );
    for (view, piece, square, weight) in [
        (Color::Black, pawn, from, [8, 3]),
        (Color::Black, pawn, to, [18, 4]),
        (Color::Black, pawn.promote().unwrap(), to, [-2, 5]),
        (Color::White, pawn, from, [100, 100]),
    ] {
        let row = features::feature_index(view, piece, square);
        data.linear[row] = weight;
        data.linear[features::mirror_feature(row)] = weight;
    }
    let net = Network::decode(&data.bytes()).unwrap();
    let white = reflect_ranks_and_swap_colors(&pos);
    // q = 1なので不成は10 + 89、成りは−10 + 2×89。720で割ると区別を失う。
    for (position, from, to) in [(&pos, from, to), (&white, sq(5, 4), sq(5, 3))] {
        let side = position.side_to_move();
        let legal = legal_moves(position);
        for (promote, expected) in [(false, 99), (true, 168)] {
            let mv = Move {
                from,
                mid: None,
                to,
                promote,
            };
            assert!(legal.contains(&mv), "{side:?}: {mv:?}");
            assert_eq!(
                net.quiet_move_delta(position, mv),
                expected,
                "{side:?}: {mv:?}"
            );
        }
    }
}
