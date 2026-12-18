//! 駒位置表の単位と範囲は各ネットの書式、変更対象は補正コマンドの設計による。

use super::super::test_util::DirectFixture;
use super::*;

fn direct(f: &DirectFixture) -> DirectNetwork {
    let Network::Direct(n) = Network::decode(&f.bytes()).unwrap() else {
        unreachable!()
    };
    n
}

#[test]
fn direct_adds_only_to_the_midgame_column() {
    let mut f = DirectFixture::empty();
    f.bias = 25;
    let mut delta = [0; FEATURE_COUNT];
    // 先手の自陣最下段の両端。鏡映対以外の行と終盤の列は同じまま。
    for i in [0, 11] {
        f.linear[i] = [-13, 101];
        delta[i] = 8;
    }
    let changed = direct(&f).with_midgame_deltas(&delta).unwrap();
    for i in [0, 11] {
        f.linear[i][0] = -5;
    }
    assert_eq!(changed.encode(), f.bytes());
}

#[test]
fn direct_midgame_delta_is_interpolated_for_each_perspective() {
    // 玉2枚と麒麟1枚なら q = 1。序中盤に8×90×13を加えた差は13点。
    let kirin = PieceCode::new(Color::Black, PieceKind::Kirin).unwrap();
    let square = sq(0, 3);
    let start = position_from_codes(
        Color::Black,
        &[
            (square, kirin),
            (
                sq(5, 0),
                PieceCode::new(Color::Black, PieceKind::King).unwrap(),
            ),
            (
                sq(6, 11),
                PieceCode::new(Color::White, PieceKind::King).unwrap(),
            ),
        ],
    );
    let mut delta = [0; FEATURE_COUNT];
    for (side, sign) in [(Color::Black, 1), (Color::White, -1)] {
        let row = features::feature_index(side, kirin, square);
        for i in [row, features::mirror_feature(row)] {
            delta[i] = sign * 8 * 90 * 13;
        }
    }
    let net = direct(&DirectFixture::empty())
        .with_midgame_deltas(&delta)
        .unwrap();
    let decoded = Network::decode(&net.encode()).unwrap();
    assert_eq!(decoded.evaluate_for(&start, Color::Black), Ok(13));
    assert_eq!(decoded.evaluate_for(&start, Color::White), Ok(-13));
}

#[test]
fn direct_checks_both_limits_and_mirroring() {
    let f = DirectFixture::empty();
    let mut delta = [0; FEATURE_COUNT];
    for limit in [i16::MIN, i16::MAX] {
        let value = i32::from(limit);
        delta[0] = value;
        delta[11] = value;
        let net = direct(&f).with_midgame_deltas(&delta).unwrap();
        delta[0] = value.signum();
        delta[11] = value.signum();
        assert!(matches!(
            net.with_midgame_deltas(&delta),
            Err(FormatError::TableOverflow { row: 0 })
        ));
    }
    delta[11] = 0;
    assert!(matches!(
        direct(&f).with_midgame_deltas(&delta),
        Err(FormatError::MirrorPsqt { .. })
    ));
}

#[test]
fn layer_stack_adds_in_stored_units_on_both_views() {
    let mut p = layer_stack_parameters();
    p.psqt_weights.fill(0);
    p.output_bias = 0;
    p.output_weights.fill(0);
    p.l1_weights.fill(0);
    p.l1_biases.fill(0);
    let mut delta = [0; FEATURE_COUNT];
    // 持ち主から見て同じ段と筋の麒麟が両軍にあると、左右対称の表で相殺する。
    // 先手の1枚だけを置き、13点分の両視点の行を変える。
    let piece = PieceCode::new(Color::Black, PieceKind::Kirin).unwrap();
    let sq = sq(0, 3);
    let start = position_from_codes(Color::Black, &[(sq, piece)]);
    for (side, sign) in [(Color::Black, 1), (Color::White, -1)] {
        let row = features::feature_index(side, piece, sq);
        for i in [row, features::mirror_feature(row)] {
            delta[i] = sign * 13 * p.fv_scale;
        }
    }
    let net = LayerStackNetwork::new(p)
        .unwrap()
        .with_psqt_deltas(&delta)
        .unwrap();
    let decoded = Network::decode(&net.encode()).unwrap();
    assert_eq!(decoded.evaluate_for(&start, Color::Black), Ok(13));
    assert_eq!(decoded.evaluate_for(&start, Color::White), Ok(-13));
}

#[test]
fn layer_stack_checks_the_sum_and_mirroring() {
    let mut delta = [0; FEATURE_COUNT];
    delta[0] = 1;
    assert!(matches!(
        fixed_layer_stack().with_psqt_deltas(&delta),
        Err(FormatError::MirrorPsqt { .. })
    ));
    for sign in [-1, 1] {
        let mut p = layer_stack_parameters();
        let original = p.psqt_weights[0];
        delta[0] = sign * (1 << 22) - original;
        delta[11] = delta[0];
        let changed = fixed_layer_stack().with_psqt_deltas(&delta).unwrap();
        // 書式化したネット全体で、変更は面対称な2行に限られる。
        p.psqt_weights[0] += delta[0];
        p.psqt_weights[11] += delta[11];
        assert_eq!(
            changed.encode(),
            LayerStackNetwork::new(p).unwrap().encode()
        );
        delta[0] = sign;
        delta[11] = sign;
        assert!(matches!(
            changed.with_psqt_deltas(&delta),
            Err(FormatError::PsqtRange { row: 0, .. })
        ));
    }
    let mut p = layer_stack_parameters();
    p.psqt_weights[0] = 1;
    p.psqt_weights[11] = 1;
    delta[0] = i32::MAX;
    assert!(matches!(
        LayerStackNetwork::new(p).unwrap().with_psqt_deltas(&delta),
        Err(FormatError::TableOverflow { row: 0 })
    ));
}
