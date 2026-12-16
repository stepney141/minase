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

#[test]
fn direct_checks_header_lengths_mirrors_and_arithmetic_bounds() {
    let mut data = DirectFixture::empty();
    let bytes = data.bytes();
    let reject = |bytes: &[u8]| Network::decode(bytes).err().expect("malformed DSA1");
    let mut bad = bytes.clone();
    bad[4] = 3;
    assert!(matches!(reject(&bad), FormatError::Width { .. }));
    let mut bad = bytes.clone();
    bad[12] ^= 1;
    assert!(matches!(
        reject(&bad),
        FormatError::Hash {
            section: "ft_hash",
            ..
        }
    ));
    assert!(matches!(
        reject(&bytes[..bytes.len() - 1]),
        FormatError::Truncated { .. }
    ));
    let mut bad = bytes;
    bad.push(0);
    assert_eq!(reject(&bad), FormatError::TrailingBytes { count: 1 });

    for value in [i32::MIN, -1, 0] {
        data.scale = value;
        assert_eq!(
            reject(&data.bytes()),
            FormatError::DirectMultiplier { value }
        );
    }
    data.scale = 1;
    Network::decode(&data.bytes()).unwrap();
    data.scale = i32::MAX;
    data.biases[0] = 1;
    assert_eq!(
        reject(&data.bytes()),
        FormatError::MirrorBias { component: 0 }
    );
    data.biases[0] = 0;
    data.features[0] = i16::MIN;
    assert!(matches!(
        reject(&data.bytes()),
        FormatError::AccumulatorBound { .. }
    ));
    data.features[0] = 1;
    assert!(matches!(
        reject(&data.bytes()),
        FormatError::MirrorWeight { .. }
    ));
    data.features[0] = 0;
    data.linear[0][1] = 1;
    assert_eq!(reject(&data.bytes()), FormatError::MirrorPsqt { row: 0 });
    data.linear[0][1] = 0;
    for index in [1, 3] {
        let original = data.output[index];
        data.output[index] += 1;
        assert_eq!(
            reject(&data.bytes()),
            FormatError::MirrorOutput { view: index / 2 }
        );
        data.output[index] = original;
    }
    for sign in [-1, 1] {
        data.output.fill(8192 * sign);
        data.bias = 4_161_536 * i32::from(sign);
        Network::decode(&data.bytes()).unwrap();
        data.bias += i32::from(sign);
        assert_eq!(
            reject(&data.bytes()),
            FormatError::DirectBias { value: data.bias }
        );
        data.bias = 0;
        data.output[0] += sign;
        assert_eq!(
            reject(&data.bytes()),
            FormatError::DirectWeight {
                index: 0,
                value: data.output[0]
            }
        );
    }
}

#[test]
fn interpolates_all_piece_counts_and_saturates_both_endpoints() {
    use super::super::direct::interpolate;
    // 終盤の1×90から始まり、3枚目以降は駒が1枚増えるたびに4ずつ下がる。
    for pieces in 2..=92 {
        assert_eq!(interpolate(pieces, [-3, 1]), 90 - 4 * i64::from(pieces - 2));
    }
    assert_eq!(interpolate(0, [-3, 1]), 90);
    assert_eq!(interpolate(1, [-3, 1]), 90);
    assert_eq!(interpolate(144, [-3, 1]), -270);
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
    data.scale = 32_768;
    for (bias, expected) in [(-3, -1), (-1, 0), (1, 1), (3, 2)] {
        data.bias = bias;
        assert_eq!(
            Network::decode(&data.bytes()).unwrap().evaluate(&pos),
            Ok(expected)
        );
    }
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
    // q = 1なので不成は10 + 89、成りは−10 + 2×89。720で割ると区別を失う。
    for (promote, expected) in [(false, 99), (true, 168)] {
        let mv = Move {
            from,
            mid: None,
            to,
            promote,
        };
        assert!(legal_moves(&pos).contains(&mv));
        assert_eq!(net.quiet_move_delta(&pos, mv), expected);
    }
}
