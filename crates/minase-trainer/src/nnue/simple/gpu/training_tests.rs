//! Simple training-loop contracts, exercised at small widths to bound host memory.
use crate::nnue::simple::{Checkpoint, Parameter, trainer};
use crate::nnue::train::Args;
use crate::test_support::TempDir;
use clap::Parser;
use minase::training::records::{
    Entry, Exclusion, GameRecord, Header, Origin, Outcome, Policy, TeacherKind, Value, Writer,
};
use minase_core::{
    Color,
    PieceKind::{King, Pawn},
    Position,
    test_util::{position, sq},
};
use std::fs;

fn board(game: u32) -> Position {
    let rank = u8::try_from(game % 12).unwrap();
    position(
        Color::Black,
        &[
            (sq(0, rank), Color::Black, King),
            (sq(11, 11 - rank), Color::White, King),
            (sq(4, 3 + rank % 5), Color::Black, Pawn),
        ],
    )
}
#[derive(Parser)]
struct Parsed {
    #[command(flatten)]
    args: Args,
}
struct Fixture(TempDir);
impl Fixture {
    fn new(games: impl IntoIterator<Item = u32>) -> Self {
        let root = TempDir::new();
        let header = Header::new(
            minase_core::Rules::JCSA,
            "1".repeat(40),
            [2; 32],
            TeacherKind::AlphaBeta,
            200,
            11,
        )
        .unwrap();
        let path = root.join("data.mnsd");
        let mut writer = Writer::new(std::fs::File::create(&path).unwrap(), header).unwrap();
        for game in games {
            let record = GameRecord::new(
                game,
                Origin::RandomSelfplay,
                Outcome::Game(minase_core::GameResult::Win {
                    winner: Color::Black,
                    reason: minase_core::WinReason::Resignation,
                }),
                0,
                board(game),
                vec![
                    Entry::new(
                        None,
                        Value::AlphaBeta(120 + i16::try_from(game).unwrap()),
                        Exclusion::None,
                        Policy::None,
                        None,
                    )
                    .unwrap(),
                ],
            )
            .unwrap();
            writer.write_game(&record).unwrap();
        }
        writer.finish().unwrap();
        Self(root)
    }
    fn args(&self, output: &str, superbatches: u64) -> Args {
        let mut args = Parsed::parse_from([
            "train",
            "--data",
            "unused",
            "--output-dir",
            "unused",
            "--rules",
            "JCSA",
            "--teacher-cp-per-logit",
            "1072.65",
            "--lambda",
            "0.75",
            "--superbatches",
            "2",
            "--batches-per-superbatch",
            "2",
            "--validation-superbatches",
            "1",
            "--lr-schedule",
            "cosine:3:0.027",
            "--device",
            "cuda",
            "--batch",
            "17",
            "--threads",
            "1",
            "--validation-sample",
            "3",
        ])
        .args;
        args.data = vec![self.0.join("data.mnsd")];
        args.output_dir = self.0.join(output);
        args.superbatches = superbatches.try_into().unwrap();
        args
    }
    fn checkpoint(&self, output: &str) -> Checkpoint {
        Checkpoint::read(self.0.join(output).join("latest.npz")).unwrap()
    }
}
fn bits(a: &Checkpoint, b: &Checkpoint) {
    assert_eq!(a.optimizer.step, b.optimizer.step);
    for (a, b) in [
        (&a.parameters, &b.parameters),
        (&a.optimizer.m, &b.optimizer.m),
        (&a.optimizer.v, &b.optimizer.v),
    ] {
        for p in Parameter::ALL {
            assert_eq!(a[p].len(), b[p].len());
            let mismatch = a[p]
                .iter()
                .zip(&b[p])
                .position(|(a, b)| a.to_bits() != b.to_bits())
                .map(|i| (i, a[p][i], b[p][i]));
            assert_eq!(
                mismatch, None,
                "{p:?}: first unequal (index, full, resumed)"
            );
        }
    }
}
#[test]
#[ignore = "requires a CUDA GPU and NVRTC"]
fn gpu_resume_inside_epoch_is_bit_identical() {
    let f = Fixture::new(0..240);
    trainer::run_width(f.args("full", 3), 16).unwrap();
    let mut args = f.args("resume", 1);
    trainer::run_width(args.clone(), 16).unwrap();
    let before = f.checkpoint("resume");
    assert_eq!(before.progress.completed_steps, 2);
    // 240 single-position games supply far more than 34 training positions.
    assert!(before.progress.completed_steps * (args.batch as u64) < 200);
    drop(before);
    args.superbatches = 3.try_into().unwrap();
    args.resume = Some(args.output_dir.clone());
    args.threads = Some(2);
    args.time_limit_hours = 23.0;
    trainer::run_width(args, 16).unwrap();
    bits(&f.checkpoint("full"), &f.checkpoint("resume"));
    assert_eq!(
        fs::read(f.0.join("full/nnue.bin")).unwrap(),
        fs::read(f.0.join("resume/nnue.bin")).unwrap()
    );
}
#[test]
#[ignore = "requires a CUDA GPU and NVRTC"]
fn gpu_validation_interval_does_not_change_training() {
    let f = Fixture::new(0..240);
    trainer::run_width(f.args("frequent", 3), 16).unwrap();
    let mut args = f.args("sparse", 3);
    args.validation_superbatches = 2.try_into().unwrap();
    trainer::run_width(args, 16).unwrap();
    for (run, expected) in [
        ("frequent", [true, true, true, true]),
        ("sparse", [true, false, true, true]),
    ] {
        let rows: Vec<serde_json::Value> = fs::read_to_string(f.0.join(run).join("training.jsonl"))
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(rows.len(), expected.len(), "{run}");
        let actual: [bool; 4] = std::array::from_fn(|i| {
            let value = rows[i].get("validation_loss").unwrap();
            assert!(
                value.is_number() || value.is_null(),
                "{run} row {i}: {value}"
            );
            value.is_number()
        });
        assert_eq!(actual, expected, "{run}");
    }
    let frequent = f.checkpoint("frequent");
    let sparse = f.checkpoint("sparse");
    assert_eq!(frequent.optimizer.step, 6);
    assert_eq!(sparse.optimizer.step, 6);
    bits(&frequent, &sparse);
}

#[test]
fn cpu_marked_and_legacy_resume_match_uninterrupted_training() {
    use crate::{
        nnue::{options::DeviceKind, simple::Features},
        test_support::write_npz_members,
    };
    use std::collections::BTreeSet;

    // With the teacher file seed 11, game 4 is validation and games 0..4
    // each use distinct king buckets. Two batches exhaust the training set.
    let fixture = Fixture::new(0..5);
    let args = |name, budget| {
        let mut args = fixture.args(name, budget);
        args.device = DeviceKind::Cpu;
        args.batch = 2;
        args.batches_per_superbatch = 1.try_into().unwrap();
        args.validation_sample = 1;
        args
    };
    let all_games = [0, 1, 2, 3];
    let full_args = args("cpu-full", 2);
    let order = crate::data::epoch_permutation(&all_games, full_args.seed, 1);
    let feature_rows = |games: &[u64]| {
        let mut rows = BTreeSet::new();
        for &game in games {
            let features =
                Features::from_position(&board(u32::try_from(game).unwrap()), Color::Black)
                    .unwrap();
            rows.extend(features.views().iter().flatten().copied());
        }
        rows
    };
    let marked_rows = |checkpoint: &Checkpoint| -> BTreeSet<_> {
        checkpoint
            .ft_update_marks
            .iter()
            .enumerate()
            .filter_map(|(row, &marked)| marked.then_some(row))
            .collect()
    };
    let first_rows = feature_rows(&order[..2]);
    let next_rows = feature_rows(&order[2..]);
    let all_rows = feature_rows(&all_games);
    assert_eq!((first_rows.len(), all_rows.len()), (4, 8));
    trainer::run_width(full_args, 2).unwrap();
    let full = fixture.checkpoint("cpu-full");
    assert_eq!(full.optimizer.step, 2);
    assert_eq!(marked_rows(&full), all_rows);
    for (name, legacy) in [("cpu-marked", false), ("cpu-legacy", true)] {
        let mut args = args(name, 1);
        trainer::run_width(args.clone(), 2).unwrap();
        let first = fixture.checkpoint(name);
        assert_eq!(first.optimizer.step, 1);
        assert_eq!(marked_rows(&first), first_rows, "{name}");
        let expected_rows = if legacy {
            // The legacy reader must restore rows with a non-+0.0 moment or an
            // out-of-range weight (±112/127 for the real Simple FT weights).
            let ft = Parameter::FtWeights;
            let weights = &first.parameters[ft];
            let width = first.settings.width;
            let limit = 112.0_f32 / 127.0;
            let mut restored = weights
                .chunks_exact(width)
                .enumerate()
                .filter_map(|(row, weights)| {
                    let span = row * width..(row + 1) * width;
                    let has_moment = [&first.optimizer.m[ft], &first.optimizer.v[ft]]
                        .iter()
                        .any(|moment| moment[span.clone()].iter().any(|m| m.to_bits() != 0));
                    (has_moment || weights.iter().any(|w| w.abs() > limit)).then_some(row)
                })
                .collect::<BTreeSet<_>>();
            restored.extend(&next_rows);
            restored
        } else {
            all_rows.clone()
        };
        drop(first);
        if legacy {
            let path = args.output_dir.join("latest.npz");
            let input = fs::File::open(&path).unwrap();
            let mut members = crate::nn::npz::read(std::io::BufReader::new(input)).unwrap();
            members.remove("ft_update_marks").unwrap();
            let output = fs::File::create(path).unwrap();
            write_npz_members(std::io::BufWriter::new(output), &members);
        }
        args.resume = Some(args.output_dir.clone());
        args.superbatches = 2.try_into().unwrap();
        trainer::run_width(args, 2).unwrap();
        let resumed = fixture.checkpoint(name);
        bits(&full, &resumed);
        assert_eq!(marked_rows(&resumed), expected_rows, "{name}");
    }
}
