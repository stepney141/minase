//! 入力はMNSD版4の対局番号とヘッダの種で分割する。局面は着手する直前の状態。

use super::*;
use minase::training::records::{Entry, GameRecord, Policy, Writer};
use std::io::Cursor;

fn entry(score: Value, exclusion: Exclusion) -> Entry {
    Entry::new(None, score, exclusion, Policy::None, None).unwrap()
}

#[test]
fn validation_games_do_not_depend_on_the_correction_seed() {
    // hash64 の二段のビット混合を別に計算した既知の値。
    let split = |seed, id| assignment(seed, 7_100_000, id);
    assert_eq!(
        split(20261103, 1),
        (Split::Training, 7_509_874_127_733_818_534)
    );
    assert_eq!(split(20261103, 2).0, Split::Selection);
    assert_eq!(split(1, 2).0, Split::Training);
    for seed in [1, 20261103] {
        assert_eq!(split(seed, 79).0, Split::Decision);
    }
}

#[test]
fn selection_filters_before_taking_five_then_sorts_by_ply() {
    // 種20261103、第1局。60〜73手の優先順は66,60,72,64,63,71,73,69,68,65,67,70,61,62。
    let mut entries = vec![entry(Value::AlphaBeta(32000), Exclusion::None); 15];
    entries[66 - 59] = entry(Value::None, Exclusion::None);
    entries[72 - 59] = entry(Value::AlphaBeta(0), Exclusion::Check);
    let selected = select(&entries, 59, 7_509_874_127_733_818_534, |i| {
        Ok(match i + 59 {
            59 | 66 | 72 => panic!("ineligible ply"),
            60 => 2999,
            64 => -3000,
            63 => 3000,
            73 => -2999,
            _ => 1,
        })
    })
    .unwrap();
    assert_eq!(selected, [(1, 2999), (9, 1), (10, 1), (12, 1), (14, -2999)]);
    let last = select(&entries[..3], 158, 0, |i| Ok(i as i32)).unwrap();
    assert_eq!(last, [(0, 0), (1, 1)]);
    assert!(
        select(&entries[..2], 60, 0, |_| Ok(3000))
            .unwrap()
            .is_empty()
    );
}

fn header(rules: &str, seed: u64, checksum: u8) -> Header {
    Header::new(
        rules.parse::<minase_core::Rules>().unwrap(),
        "1".repeat(40),
        [checksum; 32],
        TeacherKind::AlphaBeta,
        20000,
        seed,
    )
    .unwrap()
}

#[test]
fn ingest_rejects_duplicate_seeds_and_mismatched_teacher_identity() {
    let ingest = |inputs: &mut Dataset, header: Header| {
        let sample = match header.teacher_kind() {
            TeacherKind::AlphaBeta => entry(Value::AlphaBeta(0), Exclusion::None),
            TeacherKind::Mcts => Entry::new(
                None,
                Value::Mcts(32768),
                Exclusion::None,
                Policy::None,
                Some(1),
            )
            .unwrap(),
            TeacherKind::NoSearch => entry(Value::None, Exclusion::None),
        };
        let game = GameRecord::new(
            1,
            Origin::RandomSelfplay,
            GameOutcome::MaxPlyDraw,
            60,
            Position::initial(),
            vec![sample],
        )
        .unwrap();
        inputs.ingest(
            &encode_with_header(header, &[game]),
            1,
            Layout::Direct,
            |_| Ok(0),
        )
    };
    let rules =
        "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard";
    let make = |rules: &str, hex: &str, checksum, kind, budget, seed| {
        Header::new(
            rules.parse::<minase_core::Rules>().unwrap(),
            hex.repeat(40),
            [checksum; 32],
            kind,
            budget,
            seed,
        )
        .unwrap()
    };
    let ab = TeacherKind::AlphaBeta;
    let mcts = TeacherKind::Mcts;
    let mut inputs = Dataset::default();
    ingest(&mut inputs, make(rules, "a", 1, ab, 20000, 3)).unwrap();
    ingest(&mut inputs, make(rules, "A", 1, ab, 20000, 4)).unwrap();

    for (field, header) in [
        (
            "rules",
            make(
                "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only",
                "a",
                1,
                ab,
                20000,
                5,
            ),
        ),
        ("checksum", make(rules, "a", 9, ab, 20000, 6)),
        ("commit", make(rules, "b", 1, ab, 20000, 7)),
        ("budget", make(rules, "a", 1, ab, 20001, 8)),
    ] {
        let result = ingest(&mut inputs, header);
        assert!(
            matches!(result, Err(Error::MixedTeacher)),
            "{field}: {result:?}"
        );
    }
    let result = ingest(&mut inputs, make(rules, "a", 1, mcts, 20000, 9));
    assert!(
        matches!(result, Err(Error::TeacherKind(TeacherKind::Mcts))),
        "{result:?}"
    );
    let result = ingest(&mut inputs, make(rules, "a", 1, ab, 20000, 3));
    assert!(matches!(result, Err(Error::DuplicateSeed(3))), "{result:?}");
}

fn record(
    id: u32,
    ply: u16,
    origin: Origin,
    outcome: GameOutcome,
    exclusion: Exclusion,
) -> GameRecord {
    GameRecord::new(
        id,
        origin,
        outcome,
        ply,
        Position::initial(),
        vec![entry(Value::AlphaBeta(-13), exclusion)],
    )
    .unwrap()
}

fn encode(games: &[GameRecord]) -> Vec<u8> {
    encode_with_header(
        header(
            "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard",
            7_100_000,
            1,
        ),
        games,
    )
}

fn encode_with_header(header: Header, games: &[GameRecord]) -> Vec<u8> {
    let mut w = Writer::new(Cursor::new(Vec::new()), header).unwrap();
    for game in games {
        w.write_game(game).unwrap();
    }
    w.finish().unwrap().into_inner()
}

#[test]
fn raw_occupancy_includes_excluded_training_games_but_never_other_splits() {
    let data = encode(&[
        record(
            1,
            20,
            Origin::RandomSelfplay,
            GameOutcome::MaxPlyDraw,
            Exclusion::Tactical,
        ),
        record(
            2,
            60,
            Origin::RandomSelfplay,
            GameOutcome::MaxPlyDraw,
            Exclusion::None,
        ),
        record(
            4,
            61,
            Origin::RandomSelfplay,
            GameOutcome::EvaluationAdjudication {
                winner: Color::White,
            },
            Exclusion::None,
        ),
        record(
            79,
            60,
            Origin::RandomSelfplay,
            GameOutcome::MateInThree {
                winner: Color::Black,
            },
            Exclusion::None,
        ),
    ]);
    let mut ds = Dataset::default();
    ds.ingest(&data, 20261103, Layout::Direct, |_| Ok(72))
        .unwrap();
    ds.require_splits().unwrap();
    assert_eq!(ds.horses.iter().sum::<u64>(), 4);
    assert_eq!(ds.training.len(), 1);
    assert_eq!(ds.training[0][0].evaluation, 72);
    assert_eq!(ds.training[0][0].target(), 0.0);
    assert_eq!(ds.selection[0][0].target(), 0.5);
    assert_eq!(ds.decision[0][0].target(), 1.0);
    assert_eq!(ds.endings["evaluation"], 1);
}

#[test]
fn ingest_rejects_a_human_opening() {
    let data = encode(&[record(
        1,
        60,
        Origin::HumanOpeningSelfplay,
        GameOutcome::MaxPlyDraw,
        Exclusion::None,
    )]);
    let result = Dataset::default().ingest(&data, 20261103, Layout::Direct, |_| Ok(0));
    assert!(matches!(result, Err(Error::Origin(1))), "{result:?}");
}

#[test]
fn fitting_requires_each_of_the_three_splits_to_be_nonempty() {
    // 種20261103では教師の第1局が訓練用、第2局が選択用、第79局が判定用。
    let dataset = |ids: &[u32]| {
        let games: Vec<_> = ids
            .iter()
            .map(|&id| {
                record(
                    id,
                    60,
                    Origin::RandomSelfplay,
                    GameOutcome::MaxPlyDraw,
                    Exclusion::None,
                )
            })
            .collect();
        let mut ds = Dataset::default();
        ds.ingest(&encode(&games), 20261103, Layout::Direct, |_| Ok(0))
            .unwrap();
        ds
    };
    dataset(&[1, 2, 79]).require_splits().unwrap();
    for (missing, ids) in [
        ("training", [2, 79]),
        ("tau selection", [1, 79]),
        ("decision", [1, 2]),
    ] {
        let result = dataset(&ids).require_splits();
        assert!(
            matches!(result, Err(Error::EmptySplit(actual)) if actual == missing),
            "{missing}: {result:?}"
        );
    }
}

#[test]
fn ingest_rejects_a_teacher_without_games() {
    let result = Dataset::default().ingest(&encode(&[]), 1, Layout::Direct, |_| Ok(0));
    assert!(matches!(result, Err(Error::EmptyTeacher)), "{result:?}");
}

mod fit;
