use crate::data::Dataset;
use minase::training::records::{
    Entry, Exclusion, GameRecord, Header, Origin, Outcome, Policy, TeacherKind, Value, Writer,
};
use minase_core::Position;
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

pub(crate) struct TempDir(PathBuf);

impl TempDir {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "minase-trainer-unit-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    pub(crate) fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(crate) const JCSA_CODES: &str = "L0,P0,R1,E0";

pub(crate) fn write_teacher(path: &Path, rules: &str, seed: u64, positions: &[(u32, &Position)]) {
    let header = Header::new(
        rules.into(),
        "1".repeat(40),
        [2; 32],
        TeacherKind::AlphaBeta,
        200,
        seed,
    )
    .unwrap();
    let mut writer = Writer::new(File::create(path).unwrap(), header).unwrap();
    for &(number, position) in positions {
        let entry = Entry::new(
            None,
            Value::AlphaBeta(120),
            Exclusion::None,
            Policy::None,
            None,
        )
        .unwrap();
        let game = GameRecord::new(
            number,
            Origin::RandomSelfplay,
            Outcome::MaxPlyDraw,
            0,
            position.clone(),
            vec![entry],
        )
        .unwrap();
        writer.write_game(&game).unwrap();
    }
    writer.finish().unwrap();
}

pub(crate) fn dataset(paths: &[PathBuf], lambda: f64) -> Dataset {
    Dataset::open(paths, None, 1.try_into().unwrap())
        .unwrap()
        .with_lambda(lambda)
        .unwrap()
}

// Seed 11 sends game 0 to training and game 4 to validation.
pub(crate) fn two_games(path: &Path) {
    let position = Position::initial();
    write_teacher(path, JCSA_CODES, 11, &[(0, &position), (4, &position)]);
}

pub(crate) fn nnue_args() -> crate::nnue::train::Args {
    use clap::Parser;
    #[derive(Parser)]
    struct Parsed {
        #[command(flatten)]
        args: crate::nnue::train::Args,
    }
    Parsed::parse_from([
        "train",
        "--data",
        "teacher.mnsd",
        "--output-dir",
        "unused",
        "--rules",
        "JCSA",
        "--teacher-cp-per-logit",
        "1016",
        "--lambda",
        "0.75",
        "--device",
        "cpu",
        "--superbatches",
        "1",
        "--batches-per-superbatch",
        "1",
        "--validation-superbatches",
        "1",
        "--lr-schedule",
        "constant:1",
        "--batch",
        "1",
        "--threads",
        "1",
    ])
    .args
}

pub(crate) fn write_npz_members(
    output: impl std::io::Write,
    members: &std::collections::BTreeMap<String, crate::nn::npz::Array>,
) {
    let mut writer = crate::nn::npz::Writer::new(output);
    for (key, array) in members {
        writer
            .member(key, &array.dtype, &array.shape, array.data.len(), |out| {
                out.write_all(&array.data)
            })
            .unwrap();
    }
    writer.finish().unwrap();
}
