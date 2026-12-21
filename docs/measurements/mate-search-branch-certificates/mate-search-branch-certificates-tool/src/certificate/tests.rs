use super::*;

fn upper_bytes() -> Vec<u8> {
    let mv = decode_move([0, 13, 144, 1]).unwrap();
    let mut output = Vec::new();
    UpperHeader::write(&mut output, 3, &[mv]).unwrap();
    output
}

#[test]
fn upper_height_count_and_move_use_the_v1_little_endian_layout() {
    let fixture = b"MSBCUPPR\x01\0\0\0\x03\0\0\0\0\0\0\0\x01\0\0\0\0\0\0\0\0\x0d\x90\x01";
    let (header, mut moves) = UpperHeader::read(fixture.as_slice(), fixture.len() as u64).unwrap();
    assert_eq!(header.height, 3);
    assert_eq!(header.attacks, 1);
    assert_eq!(encode_move(moves.take().unwrap().unwrap()), [0, 13, 144, 1]);
    moves.finish().unwrap();
    assert_eq!(upper_bytes(), fixture);
}

#[test]
fn upper_rejects_unknown_version_identifier_and_wrong_length() {
    let original = upper_bytes();
    let mut invalid = original.clone();
    invalid[8] = 2;
    assert!(matches!(UpperHeader::read(invalid.as_slice(), invalid.len() as u64), Err(FormatError::Version(2))));
    invalid[0] = b'X';
    assert!(matches!(UpperHeader::read(invalid.as_slice(), invalid.len() as u64), Err(FormatError::Magic)));
    for length in [original.len() - 1, original.len() + 1] {
        assert!(matches!(UpperHeader::read(original.as_slice(), length as u64), Err(FormatError::Length)));
    }
}

#[test]
fn upper_rejects_a_move_with_off_board_coordinates() {
    let mut invalid = upper_bytes();
    invalid[28] = 144;
    let (_, mut moves) = UpperHeader::read(invalid.as_slice(), invalid.len() as u64).unwrap();
    assert!(matches!(moves.take(), Err(FormatError::Move([144, 13, 144, 1]))));
}

fn branch_bytes(references: &[u64]) -> Vec<u8> {
    let mv = decode_move([10, 23, 144, 0]).unwrap();
    let header = BranchHeader { number: 4, problem: [42; 32], branch: BranchId::new(3, mv), kind: Kind::Timed,
        limit: 8, vertices: 2, replies: 1, references: references.to_vec() };
    let mut output = Vec::new();
    header.write(&mut output, &[mv]).unwrap();
    output
}

#[test]
fn branch_rejects_forward_self_and_reversed_references() {
    for (invalid, offending) in [(&[5][..], 5), (&[4][..], 4), (&[3, 1][..], 1)] {
        let bytes = branch_bytes(invalid);
        assert!(matches!(BranchHeader::read(bytes.as_slice(), bytes.len() as u64, 4), Err(FormatError::Reference(number)) if number == offending));
    }
}

#[test]
fn branch_rejects_missing_extra_and_unconsumed_reply_data() {
    let mut bytes = branch_bytes(&[1, 3]);
    assert!(matches!(BranchHeader::read(&bytes[..bytes.len() - 4], bytes.len() as u64 - 4, 4), Err(FormatError::Length)));
    let (_, moves) = BranchHeader::read(bytes.as_slice(), bytes.len() as u64, 4).unwrap();
    assert!(matches!(moves.finish(), Err(FormatError::Inconsistent("unused moves"))));
    bytes.extend_from_slice(&[1, 2, 144, 0]);
    assert!(matches!(BranchHeader::read(bytes.as_slice(), bytes.len() as u64, 4), Err(FormatError::Length)));
}

#[test]
fn kind_two_is_representable_but_a_kind_outside_the_format_is_not() {
    let mut bytes = branch_bytes(&[]);
    bytes[64] = 2;
    let (header, _) = BranchHeader::read(bytes.as_slice(), bytes.len() as u64, 4).unwrap();
    assert_eq!(header.kind, Kind::Bounded);
    bytes[64] = 3;
    assert!(matches!(BranchHeader::read(bytes.as_slice(), bytes.len() as u64, 4), Err(FormatError::Kind(3))));
}
