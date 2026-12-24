use super::*;
use crate::eval::nnue::input::Indexer;
use crate::eval::nnue::{decode_network_file, read_network_file};
use minase_core::test_util::position;
use sha2::{Digest, Sha256};

fn error(bytes: &[u8]) -> FormatError {
    match Network::decode(bytes) {
        Ok(_) => panic!("accepted invalid bytes"),
        Err(e) => e,
    }
}
fn layer_error(p: LayerStackParameters) -> FormatError {
    match LayerStackNetwork::new(p) {
        Ok(_) => panic!("accepted invalid parameters"),
        Err(e) => e,
    }
}
fn simple_error(p: SimpleParameters) -> FormatError {
    match SimpleNetwork::new(p) {
        Ok(_) => panic!("accepted invalid parameters"),
        Err(e) => e,
    }
}
fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}
fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}
fn replace_arch(bytes: &[u8], arch: &str) -> Vec<u8> {
    let mut result = bytes[..8].to_vec();
    result.extend((arch.len() as u32).to_le_bytes());
    result.extend(arch.as_bytes());
    result.extend(&bytes[12 + u32_at(bytes, 8) as usize..]);
    result
}

#[test]
fn roundtrips_and_dispatch_for_both_structures() {
    let square = sq(5, 7);
    let witness = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(11, 11), Color::White, PieceKind::King),
            (square, Color::Black, PieceKind::Pawn),
        ],
    );
    let pawn = PieceCode::new(Color::Black, PieceKind::Pawn).unwrap();
    let row = features::feature_index(Color::Black, pawn, square);
    let mirror = features::mirror_feature(row);

    let mut layer = small_layer();
    layer.fv_scale = 12;
    layer.ft_biases.fill(32);
    layer.psqt_weights.fill(0);
    for i in [row, mirror] {
        layer.ft_weights[2 * i..2 * i + 2].fill(64);
        layer.psqt_weights[i] = 24;
    }
    layer.l1_weights[..2].copy_from_slice(&[64, 32]);
    layer.l1_weights[30..].copy_from_slice(&[12, 0]);
    layer.l2_weights.fill(0);
    layer.l2_weights[15] = 64;
    layer.l2_biases[0] = 64;
    layer.output_weights.fill(0);
    layer.output_weights[0] = 12;
    layer.output_bias = 12;

    let mut simple = small_simple();
    let pawn_row = HalfKpVm::row(HalfKpVm::context(&witness, Color::Black).unwrap(), row).unwrap();
    simple.ft_biases[0] = 16;
    simple.ft_weights[2 * pawn_row] = 48;
    simple.l1_weights[..4].copy_from_slice(&[64, 0, 32, 0]);
    simple.l1_biases[0] = 64;
    simple.l2_weights[0] = 64;
    simple.l2_biases[0] = 64;
    simple.output_weights[0] = 12;
    simple.output_bias = 12;

    let directory = FixtureDirectory::new("roundtrip");
    let positions = specimens();
    assert!(!positions.is_empty());
    // LayerStack: 要素積は先後72と8。線形活性化は76と44、skipは864と96、PSQTは±12。
    // Simple: FTの先後64と16を連結し、L1は73と49。L2と出力のバイアスが1点ずつ足す。
    for (original, feature_set, scores) in [
        (
            Network::LayerStack(LayerStackNetwork::new(layer).unwrap()),
            FeatureSet::A,
            [151, 53],
        ),
        (
            Network::Simple(SimpleNetwork::new(simple).unwrap()),
            FeatureSet::HalfKpVm,
            [75, 51],
        ),
    ] {
        let bytes = original.encode();
        let path = directory.0.join(format!("{feature_set:?}.bin"));
        fs::write(&path, &bytes).unwrap();
        let expected: [u8; 32] = Sha256::digest(&bytes).into();
        for from_file in [true, false] {
            let file = if from_file {
                read_network_file(&path).unwrap()
            } else {
                decode_network_file(&bytes).unwrap()
            };
            assert_eq!(
                file.sha256(),
                &expected,
                "{feature_set:?}, from_file={from_file}"
            );
            let loaded = file.network();
            assert_eq!(loaded.feature_set(), feature_set);
            assert_eq!(
                std::mem::discriminant(loaded.as_ref()),
                std::mem::discriminant(&original)
            );
            assert_eq!(original.width(), loaded.width());
            assert_eq!(original.fv_scale(), loaded.fv_scale());
            for (side, score) in [(Color::Black, scores[0]), (Color::White, scores[1])] {
                assert_eq!(
                    loaded.evaluate_for(&witness, side),
                    Ok(score),
                    "{feature_set:?}, {side:?}, from_file={from_file}"
                );
            }
            let encoded = loaded.encode();
            assert_eq!(encoded.len(), bytes.len(), "{feature_set:?}");
            assert_eq!(
                encoded
                    .iter()
                    .zip(&bytes)
                    .position(|(actual, expected)| actual != expected),
                None,
                "{feature_set:?}: first differing byte"
            );
            for p in &positions {
                assert_eq!(original.evaluate(p), loaded.evaluate(p));
                for side in Color::ALL {
                    assert_eq!(original.evaluate_for(p, side), loaded.evaluate_for(p, side));
                }
            }
        }
    }

    let bytes = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/nets/test-layer-stack.bin"
    ));
    let file = decode_network_file(bytes).unwrap();
    assert_eq!(file.network().feature_set(), FeatureSet::A);
    let expected: [u8; 32] = Sha256::digest(bytes).into();
    assert_eq!(file.sha256(), &expected);
}

#[test]
fn header_only_rejections_distinguish_all_causes() {
    let width = 32;
    for features in [FeatureSet::A, FeatureSet::HalfKpVm] {
        let bytes = header(features, width, 128);
        let mutate = |offset, value| {
            let mut b = bytes.clone();
            put(&mut b, offset, value);
            error(&b)
        };
        assert!(matches!(mutate(0, 0), FormatError::Version { .. }));
        for length in [0, 16385, u32::MAX] {
            assert!(matches!(mutate(8, length), FormatError::ArchLength { .. }));
        }
        assert!(matches!(
            mutate(4, 0),
            FormatError::Hash {
                section: "network_hash",
                ..
            }
        ));
        let mut b = bytes.clone();
        b[12] = 255;
        assert_eq!(error(&b), FormatError::ArchUtf8);
        let a = arch(features, width, 128);
        for name in [
            "HalfKP",
            if features == FeatureSet::A {
                "HalfKPVm"
            } else {
                "A"
            },
        ] {
            let wrong = a.replacen(features.spec().arch_name(), name, 1);
            assert!(matches!(
                error(&replace_arch(&bytes, &wrong)),
                FormatError::FeatureName { .. }
            ));
        }
        for w in ["0", "1", "3", "1026", "-2", "184467440737095516160"] {
            let wrong = a.replace("->32x2", &format!("->{w}x2"));
            assert!(
                matches!(
                    error(&replace_arch(&bytes, &wrong)),
                    FormatError::Width { .. }
                ),
                "{w}"
            );
        }
        for w in ["2", "032", "+32"] {
            let wrong = a.replace("->32x2", &format!("->{w}x2"));
            assert!(
                matches!(
                    error(&replace_arch(&bytes, &wrong)),
                    FormatError::Architecture { .. }
                ),
                "{w}"
            );
        }
        for scale in ["0", "-1", "2147483648", "99999999999999999999999"] {
            let wrong = a.replace("fv_scale=128", &format!("fv_scale={scale}"));
            assert!(matches!(
                error(&replace_arch(&bytes, &wrong)),
                FormatError::FvScale { .. }
            ));
        }
        for wrong in [
            a.replace("fv_scale=128", "fv_scale=012"),
            a.replace("fv_scale=128", "fv_scale=+128"),
            a.replace(",fv_scale=128", ""),
            a.replace("Friend", "Enemy"),
            a.replace("Network=", "Net="),
            a.replace(&features.spec().dimensions().to_string(), "1"),
        ] {
            assert!(matches!(
                error(&replace_arch(&bytes, &wrong)),
                FormatError::Architecture { .. }
            ));
        }
    }
}

#[test]
fn full_body_rejects_three_trailing_bytes() {
    let mut bytes = LayerStackNetwork::new(small_layer()).unwrap().encode();
    bytes.extend([0, 1, 2]);
    assert_eq!(error(&bytes), FormatError::TrailingBytes { count: 3 });
}

pub(super) fn small_layer() -> LayerStackParameters {
    let mut p = layer_stack_parameters();
    p.width = 2;
    p.ft_biases = vec![0; 2];
    p.ft_weights = vec![0; FEATURE_COUNT * 2];
    p.l1_weights = vec![0; 32];
    p
}
pub(super) fn small_simple() -> SimpleParameters {
    SimpleParameters {
        width: 2,
        fv_scale: 12,
        ft_biases: vec![0; 2],
        ft_weights: vec![0; 964224 * 2],
        l1_biases: vec![0; 32],
        l1_weights: vec![0; 128],
        l2_biases: vec![0; 32],
        l2_weights: vec![0; 1024],
        output_bias: 0,
        output_weights: vec![0; 32],
    }
}

/// 形式の区画の始点と終点を指示書のバイト数から独立に数える。
pub(super) fn sections(
    bytes: &[u8],
    layer: bool,
    width: usize,
) -> Vec<(&'static str, usize, usize)> {
    let mut sections = vec![
        ("version", 0, 4),
        ("network_hash", 4, 8),
        ("architecture length", 8, 12),
    ];
    let mut offset = 12;
    let mut add = |name, length| {
        let start = offset;
        offset += length;
        sections.push((name, start, offset));
    };
    add("architecture", u32_at(bytes, 8) as usize);
    if layer {
        add("buckets", 4);
    }
    add("ft_hash", 4);
    if layer {
        for name in ["FT biases", "FT weights"] {
            let length_at = sections.last().unwrap().2 + 17;
            let start = sections.last().unwrap().2;
            let size = u32_at(bytes, length_at) as usize;
            sections.push((name, start, start + 17));
            sections.push((name, start + 17, start + 21));
            sections.push((name, start + 21, start + 21 + size));
        }
        offset = sections.last().unwrap().2;
    } else {
        add("FT biases", 2 * width);
        add("FT weights", 2 * 964224 * width);
    }
    let mut add = |name, length| {
        let start = offset;
        offset += length;
        sections.push((name, start, offset));
    };
    if layer {
        add("PSQT bias", 4);
        add("PSQT weights", 4 * FEATURE_COUNT);
    }
    add("fc_hash", 4);
    add("L1 biases", 4 * if layer { 16 } else { 32 });
    add(
        "L1 weights",
        if layer {
            16 * width.next_multiple_of(32)
        } else {
            32 * (2 * width).next_multiple_of(32)
        },
    );
    add("L2 biases", 128);
    add("L2 weights", 1024);
    add("output bias", 4);
    add("output weights", 32);
    assert_eq!(offset, bytes.len());
    sections
}

#[test]
fn truncation_at_every_section_and_hash_padding_psqt_rejections() {
    for (net, layer) in [
        (
            Network::LayerStack(LayerStackNetwork::new(small_layer()).unwrap()),
            true,
        ),
        (
            Network::Simple(SimpleNetwork::new(small_simple()).unwrap()),
            false,
        ),
    ] {
        let bytes = net.encode();
        let layout = sections(&bytes, layer, 2);
        for &(section, start, end) in &layout {
            for cut in [start, (start + end) / 2, end - 1] {
                assert_eq!(
                    error(&bytes[..cut]),
                    FormatError::Truncated { section },
                    "cut={cut}"
                );
            }
        }
        for &(name, start, _) in &layout {
            if ["ft_hash", "fc_hash"].contains(&name) {
                let mut b = bytes.clone();
                put(&mut b, start, 0);
                assert!(matches!(error(&b),FormatError::Hash { section, .. } if section==name));
            }
            if name == "buckets" {
                let mut b = bytes.clone();
                put(&mut b, start, 2);
                assert_eq!(error(&b), FormatError::Buckets { actual: 2 });
            }
            if name == "PSQT bias" {
                let mut b = bytes.clone();
                put(&mut b, start, 1);
                assert_eq!(error(&b), FormatError::PsqtBias { value: 1 });
            }
            if name == "PSQT weights" {
                let mut b = bytes.clone();
                put(&mut b, start, (1 << 22) + 1);
                assert_eq!(
                    error(&b),
                    FormatError::PsqtRange {
                        row: 0,
                        value: (1 << 22) + 1
                    }
                );
                let mut b = bytes.clone();
                put(&mut b, start, 1);
                assert_eq!(error(&b), FormatError::MirrorPsqt { row: 0 });
            }
            if ["L1 biases", "L2 biases", "output bias"].contains(&name) {
                for value in [(1 << 24) + 1, -(1 << 24) - 1, i32::MIN] {
                    let mut b = bytes.clone();
                    put(&mut b, start, value as u32);
                    assert!(matches!(error(&b),FormatError::BiasRange { value:v, .. } if v==value));
                }
            }
            if name == "L1 weights" || (name == "L2 weights" && layer) {
                let column = if name == "L2 weights" {
                    30
                } else if layer {
                    2
                } else {
                    4
                };
                let mut b = bytes.clone();
                b[start + column] = 1;
                assert_eq!(
                    error(&b),
                    FormatError::Padding {
                        layer: name,
                        row: 0,
                        column
                    }
                );
            }
        }
    }
}

fn leb_block(data: &[u8]) -> Vec<u8> {
    let mut bytes = b"COMPRESSED_LEB128".to_vec();
    bytes.extend((data.len() as u32).to_le_bytes());
    bytes.extend(data);
    bytes
}
#[test]
fn leb128_encodes_and_decodes_exact_signed_vectors() {
    let values = [0, 1, -1, 63, 64, -64, -65, 32767, -32768];
    let expected = [
        0, 1, 0x7f, 0x3f, 0xc0, 0, 0x40, 0xbf, 0x7f, 0xff, 0xff, 1, 0x80, 0x80, 0x7e,
    ];
    let mut bytes = Vec::new();
    leb128::encode(&mut bytes, &values);
    assert_eq!(bytes, leb_block(&expected));
    assert_eq!(
        leb128::decode(&mut Reader::new(&bytes), values.len(), "test").unwrap(),
        values
    );
}

#[test]
fn leb128_short_blocks_check_ranges_and_counts() {
    let section = "test";
    let cases: &[(&[u8], FormatError)] = &[
        (
            &[0x80, 0x80, 2, 0],
            FormatError::LebRange {
                section,
                value: 32_768,
            },
        ),
        (
            &[0xff, 0xff, 0x7d, 0],
            FormatError::LebRange {
                section,
                value: -32_769,
            },
        ),
        (
            &[0x80, 0],
            FormatError::LebCount {
                section,
                expected: 2,
                actual: 1,
            },
        ),
        (&[0, 0x80], FormatError::Truncated { section }),
        (&[0, 0, 0], FormatError::LebTrailing { section, count: 1 }),
        (
            &[0],
            FormatError::LebSize {
                section,
                actual: 1,
                count: 2,
            },
        ),
        (
            &[0; 7],
            FormatError::LebSize {
                section,
                actual: 7,
                count: 2,
            },
        ),
    ];
    for (data, expected) in cases {
        let bytes = leb_block(data);
        assert_eq!(
            &leb128::decode(&mut Reader::new(&bytes), 2, section).unwrap_err(),
            expected
        );
    }
}

#[test]
fn leb128_short_blocks_check_tenth_byte() {
    let section = "test";
    for last in [2, 0x80] {
        let mut data = [0x80; 10];
        data[9] = last;
        let bytes = leb_block(&data);
        assert_eq!(
            leb128::decode(&mut Reader::new(&bytes), 4, section),
            Err(FormatError::LebOverflow { section })
        );
    }
    let mut data = [0xff; 10];
    data[9] = 0;
    let bytes = leb_block(&data);
    assert_eq!(
        leb128::decode(&mut Reader::new(&bytes), 4, section),
        Err(FormatError::LebRange {
            section,
            value: i64::MAX
        })
    );
}

#[test]
fn width_and_scale_accept_their_scalar_boundaries() {
    for width in [2, 1024] {
        assert_eq!(check_width(width), Ok(()));
    }
    for width in [0, 1, 3, 1023, 1025, 1026, usize::MAX] {
        assert_eq!(
            check_width(width),
            Err(FormatError::Width {
                value: width.to_string()
            })
        );
    }
    for scale in [1, i32::MAX] {
        assert_eq!(check_scale(scale), Ok(()));
    }
    for scale in [0, -1, i32::MIN] {
        assert_eq!(
            check_scale(scale),
            Err(FormatError::FvScale {
                value: scale.to_string()
            })
        );
    }
}

#[test]
fn constructors_reject_invalid_scalars_before_reading_arrays() {
    for (width, fv_scale, expected) in [
        (3, 1, FormatError::Width { value: "3".into() }),
        (2, 0, FormatError::FvScale { value: "0".into() }),
    ] {
        let simple = SimpleParameters {
            width,
            fv_scale,
            ft_biases: vec![],
            ft_weights: vec![],
            l1_biases: vec![],
            l1_weights: vec![],
            l2_biases: vec![],
            l2_weights: vec![],
            output_bias: 0,
            output_weights: vec![],
        };
        assert_eq!(simple_error(simple), expected);
        let layer = LayerStackParameters {
            width,
            fv_scale,
            ft_biases: vec![],
            ft_weights: vec![],
            psqt_bias: 0,
            psqt_weights: vec![],
            l1_biases: vec![],
            l1_weights: vec![],
            l2_biases: vec![],
            l2_weights: vec![],
            output_bias: 0,
            output_weights: vec![],
        };
        assert_eq!(layer_error(layer), expected);
    }
}

#[test]
fn constructor_rejects_lengths_ranges_and_mirror_violations() {
    for field in [
        "ft_biases",
        "ft_weights",
        "psqt_weights",
        "l1_biases",
        "l1_weights",
        "l2_biases",
        "l2_weights",
        "output_weights",
    ] {
        let mut p = small_layer();
        match field {
            "ft_biases" => {
                p.ft_biases.pop();
            }
            "ft_weights" => {
                p.ft_weights.pop();
            }
            "psqt_weights" => {
                p.psqt_weights.pop();
            }
            "l1_biases" => {
                p.l1_biases.pop();
            }
            "l1_weights" => {
                p.l1_weights.pop();
            }
            "l2_biases" => {
                p.l2_biases.pop();
            }
            "l2_weights" => {
                p.l2_weights.pop();
            }
            "output_weights" => {
                p.output_weights.pop();
            }
            _ => unreachable!(),
        }
        assert!(matches!(layer_error(p),FormatError::ParameterLength {field:f,..} if f==field));
    }
    let mut p = small_layer();
    p.ft_biases[0] = 1;
    assert_eq!(layer_error(p), FormatError::MirrorBias { component: 0 });
    let mut p = small_layer();
    p.ft_weights[0] = 1;
    assert!(matches!(layer_error(p), FormatError::MirrorWeight { .. }));
    let mut p = small_layer();
    p.psqt_weights[0] = 1;
    assert_eq!(layer_error(p), FormatError::MirrorPsqt { row: 0 });
    let mut p = small_layer();
    p.psqt_bias = 1;
    assert_eq!(layer_error(p), FormatError::PsqtBias { value: 1 });
    let mut p = small_layer();
    p.psqt_weights[0] = i32::MIN;
    assert!(matches!(layer_error(p), FormatError::PsqtRange { .. }));
    let mut p = small_layer();
    p.ft_biases.fill(i16::MIN);
    assert_eq!(
        layer_error(p),
        FormatError::AccumulatorBound {
            bucket: 0,
            component: 0,
            bound: 32768
        }
    );
    // 各升で最大224、先獅子で224、バイアス287なら上限32767。1だけ増やすと拒否する。
    let mut p = small_layer();
    p.ft_weights.fill(224);
    p.ft_biases.fill(287);
    assert!(LayerStackNetwork::new(p).is_ok());
    let mut p = small_layer();
    p.ft_weights.fill(224);
    p.ft_biases.fill(288);
    assert_eq!(
        layer_error(p),
        FormatError::AccumulatorBound {
            bucket: 0,
            component: 0,
            bound: 32768
        }
    );
    let mut p = small_simple();
    p.ft_weights.fill(224);
    p.ft_biases.fill(287);
    assert!(SimpleNetwork::new(p).is_ok());
    let mut p = small_simple();
    p.ft_weights.fill(224);
    p.ft_biases.fill(288);
    assert_eq!(
        simple_error(p),
        FormatError::AccumulatorBound {
            bucket: 0,
            component: 0,
            bound: 32768
        }
    );
    // 最後の区分の先獅子も上限の検査に含む。
    let mut p = small_simple();
    p.ft_weights[964224 * 2 - 2] = i16::MIN;
    assert_eq!(
        simple_error(p),
        FormatError::AccumulatorBound {
            bucket: 71,
            component: 0,
            bound: 32768
        }
    );
    let mut p = small_simple();
    p.ft_weights.pop();
    assert!(matches!(
        simple_error(p),
        FormatError::ParameterLength {
            field: "ft_weights",
            ..
        }
    ));
}

/// 妥当なファイルのLEB128区画だけを置き換え、外側の並びを維持する。
fn replace_leb(bytes: &[u8], section: &str, payload: &[u8]) -> Vec<u8> {
    let layout = sections(bytes, true, 2);
    let start = layout
        .iter()
        .find(|&&(name, _, _)| name == section)
        .unwrap()
        .1;
    let old_end = start + 21 + u32_at(bytes, start + 17) as usize;
    let mut changed = bytes[..start].to_vec();
    changed.extend(leb_block(payload));
    changed.extend(&bytes[old_end..]);
    changed
}

#[test]
fn full_decode_preserves_ft_section_error_identity() {
    let mut bytes = LayerStackNetwork::new(small_layer()).unwrap().encode();
    let layout = sections(&bytes, true, 2);
    for section in ["FT biases", "FT weights"] {
        let start = layout
            .iter()
            .find(|&&(name, _, _)| name == section)
            .unwrap()
            .1;
        bytes[start] ^= 1;
        assert_eq!(error(&bytes), FormatError::LebMagic { section });
        bytes[start] ^= 1;
    }
}

#[test]
fn full_decode_rejects_mirror_mismatch() {
    let bytes = LayerStackNetwork::new(small_layer()).unwrap().encode();
    assert_eq!(
        error(&replace_leb(&bytes, "FT biases", &[1, 0])),
        FormatError::MirrorBias { component: 0 }
    );
}

#[test]
fn full_decode_rejects_accumulator_bound_violation() {
    let bytes = LayerStackNetwork::new(small_layer()).unwrap().encode();
    // 同じ−32768のバイアスを両方に置けば、ミラーには反せず、絶対値だけが上限を超える。
    assert_eq!(
        error(&replace_leb(
            &bytes,
            "FT biases",
            &[0x80, 0x80, 0x7e, 0x80, 0x80, 0x7e]
        )),
        FormatError::AccumulatorBound {
            bucket: 0,
            component: 0,
            bound: 32_768
        }
    );
}

#[test]
fn small_valid_network_checks_dense_array_dimensions() {
    for field in [
        "ft_biases",
        "ft_weights",
        "l1_biases",
        "l1_weights",
        "l2_biases",
        "l2_weights",
        "output_weights",
    ] {
        let mut p = small_simple();
        match field {
            "ft_biases" => {
                p.ft_biases.push(0);
            }
            "ft_weights" => {
                p.ft_weights.push(0);
            }
            "l1_biases" => {
                p.l1_biases.push(0);
            }
            "l1_weights" => {
                p.l1_weights.push(0);
            }
            "l2_biases" => {
                p.l2_biases.push(0);
            }
            "l2_weights" => {
                p.l2_weights.push(0);
            }
            "output_weights" => {
                p.output_weights.push(0);
            }
            _ => unreachable!(),
        }
        assert!(matches!(simple_error(p),FormatError::ParameterLength {field:f,..} if f==field));
    }
    for layer in ["L1", "L2", "output"] {
        let mut p = small_simple();
        match layer {
            "L1" => p.l1_biases[0] = (1 << 24) + 1,
            "L2" => p.l2_biases[0] = (1 << 24) + 1,
            "output" => p.output_bias = (1 << 24) + 1,
            _ => unreachable!(),
        }
        assert_eq!(
            simple_error(p),
            FormatError::BiasRange {
                layer,
                value: (1 << 24) + 1
            }
        );
    }
    // 有効な幅2の本体と、バイアス・PSQTの上限の受理を確かめる。
    let mut p = small_layer();
    p.fv_scale = i32::MAX;
    p.l1_biases.fill(1 << 24);
    p.l2_biases.fill(-(1 << 24));
    p.output_bias = 1 << 24;
    p.psqt_weights.fill(1 << 22);
    let net = LayerStackNetwork::new(p).unwrap();
    assert_eq!(net.evaluate(&Position::initial()), 0);
    let mut p = small_simple();
    p.fv_scale = i32::MAX;
    p.l1_biases.fill(-(1 << 24));
    p.l2_biases.fill(1 << 24);
    p.output_bias = -(1 << 24);
    let net = SimpleNetwork::new(p).unwrap();
    assert_eq!(net.evaluate(&Position::initial()).unwrap(), 0);
}

#[test]
fn malformed_arbitrary_bytes_never_panic() {
    let mut rng = XorShift64::new(NonZeroU64::new(0x1bad).unwrap());
    for length in 0..128 {
        let mut bytes: Vec<_> = (0..length).map(|_| rng.next() as u8).collect();
        assert!(Network::decode(&bytes).is_err());
        if length >= 12 {
            put(&mut bytes, 0, 0x7AF3_2F21);
            put(&mut bytes, 8, (length - 12) as u32);
            assert!(Network::decode(&bytes).is_err());
            put(&mut bytes, 0, 0x7AF3_2F16);
            assert!(Network::decode(&bytes).is_err());
        }
    }
}
