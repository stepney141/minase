//! MNSD and MNPT persistence and bundled asset decoding.

use std::fs::{self, File, OpenOptions};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use minase::eval::pst::Pst;
use minase::training::records::{
    Entry, Exclusion, GameRecord, Header, Origin, Outcome, Policy, Reader, TeacherKind, Value,
    Writer,
};
use minase_core::{Position, Rules};

struct TempFile(PathBuf);

impl TempFile {
    fn new() -> (Self, File) {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "minase-binary-formats-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        (Self(path), file)
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[test]
fn mnsd_v4_one_record_round_trips_through_a_file() {
    let (path, file) = TempFile::new();
    let header = Header::new(
        Rules::LISHOGI,
        "a".repeat(40),
        [0; 32],
        TeacherKind::NoSearch,
        0,
        13,
    )
    .unwrap();
    let record = GameRecord::new(
        1,
        Origin::Synthetic,
        Outcome::NotFromGame,
        0,
        Position::initial(),
        vec![Entry::new(None, Value::None, Exclusion::None, Policy::None, None).unwrap()],
    )
    .unwrap();
    let mut writer = Writer::new(file, header).unwrap();
    writer.write_game(&record).unwrap();
    drop(writer.finish().unwrap());

    let mut reader = Reader::new(File::open(&path.0).unwrap()).unwrap();
    assert_eq!(reader.header().rules(), Rules::LISHOGI);
    assert_eq!(reader.header().game_count(), 1);
    assert_eq!(reader.header().entry_count(), 1);
    assert_eq!(reader.read_game().unwrap().unwrap().record(), &record);
    assert!(reader.read_game().unwrap().is_none());
}

#[test]
fn mnpt_v4_without_fm_round_trips_through_a_file() {
    use std::io::Write;

    let (path, mut file) = TempFile::new();
    let seed = Pst::decode(include_bytes!("../nets/pst-init.bin")).unwrap();
    let values = std::array::from_fn(|index| seed.piece_value_of_state(index));
    let weights = vec![[1, -2]; seed.weights().len()];
    let written = Pst::from_weights(&weights, values, 100.0, Rules::LISHOGI).unwrap();
    file.write_all(&written.encode()).unwrap();
    drop(file);
    let loaded = Pst::decode(&fs::read(&path.0).unwrap()).unwrap();
    assert_eq!(loaded.rules(), Rules::LISHOGI);
    assert_eq!(loaded.weights().as_slice(), weights);
    assert_eq!(loaded.cp_per_logit(), 100.0);
}

#[test]
fn legacy_mnpt_header_is_rejected_before_rule_or_payload_decoding() {
    let mut bytes = [0; 80];
    bytes[..5].copy_from_slice(b"MNPT\x03");
    assert!(matches!(
        Pst::decode(&bytes),
        Err(minase::eval::pst::Error::UnsupportedVersion { actual: 3 })
    ));
}

#[test]
fn bundled_assets_decode_with_their_expected_rules() {
    for bytes in [
        &include_bytes!("../nets/pst.bin")[..],
        &include_bytes!("../nets/pst-init.bin")[..],
        &include_bytes!("../nets/nnue-epoch0-pst.bin")[..],
    ] {
        assert_eq!(Pst::decode(bytes).unwrap().rules(), Rules::JCSA);
    }
    let bytes = include_bytes!("../../../tools/train/zero/fixtures/zero-selfplay-small.mnsd");
    let reader = Reader::new(bytes.as_slice()).unwrap();
    assert_eq!(reader.header().rules(), Rules::LISHOGI);
    assert_eq!(reader.header().game_count(), 32);
    assert_eq!(reader.header().entry_count(), 4_433);
}
