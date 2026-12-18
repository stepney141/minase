//! 入力は教師の版3の対局番号とヘッダの種で分割する。局面は着手する直前の状態。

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
        rules.into(),
        "1".repeat(40),
        [checksum; 32],
        TeacherKind::AlphaBeta,
        20000,
        seed,
    )
    .unwrap()
}

#[test]
fn duplicate_seeds_and_mixed_sources_fail_at_the_header() {
    let mut inputs = Headers::default();
    let rules = "L0,P0,R1,E0";
    inputs.add(&header(rules, 3, 1)).unwrap();
    inputs.add(&header(rules, 4, 1)).unwrap();
    assert!(matches!(
        inputs.add(&header(rules, 3, 1)),
        Err(Error::DuplicateSeed(3))
    ));
    assert!(matches!(
        inputs.add(&header("L1,L2,P0,P3,R1,E1,E3", 5, 1)),
        Err(Error::MixedTeacher)
    ));
    assert!(matches!(
        inputs.add(&header(rules, 6, 9)),
        Err(Error::MixedTeacher)
    ));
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
    let mut w = Writer::new(Cursor::new(Vec::new()), header("L0,P0,R1,E0", 7_100_000, 1)).unwrap();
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
fn a_human_opening_or_empty_split_stops_the_fit() {
    for origin in [Origin::RandomSelfplay, Origin::HumanOpeningSelfplay] {
        let data = encode(&[record(
            1,
            60,
            origin,
            GameOutcome::MaxPlyDraw,
            Exclusion::None,
        )]);
        let mut ds = Dataset::default();
        let r = ds.ingest(&data, 20261103, Layout::Direct, |_| Ok(0));
        if origin == Origin::RandomSelfplay {
            r.unwrap();
            assert!(matches!(
                ds.require_splits(),
                Err(Error::EmptySplit("tau selection"))
            ));
        } else {
            assert!(matches!(r, Err(Error::Origin(1))));
        }
    }
}

#[test]
fn teacher_identity_uses_the_commit_value_and_the_search_budget() {
    let make = |hex: &str, kind, budget, seed| {
        Header::new(
            "L0,P0,R1,E0".into(),
            hex.repeat(40),
            [1; 32],
            kind,
            budget,
            seed,
        )
        .unwrap()
    };
    let mut group = Headers::default();
    group
        .add(&make("a", TeacherKind::AlphaBeta, 20000, 1))
        .unwrap();
    group
        .add(&make("A", TeacherKind::AlphaBeta, 20000, 2))
        .unwrap();
    for (hex, budget) in [("b", 20000), ("a", 20001)] {
        assert!(matches!(
            group.add(&make(hex, TeacherKind::AlphaBeta, budget, 3)),
            Err(Error::MixedTeacher)
        ));
    }
    assert!(matches!(
        group.add(&make("a", TeacherKind::Mcts, 20000, 4)),
        Err(Error::TeacherKind(TeacherKind::Mcts))
    ));
    let mut ds = Dataset::default();
    assert!(matches!(
        ds.ingest(&encode(&[]), 1, Layout::Direct, |_| Ok(0)),
        Err(Error::EmptyTeacher)
    ));
}

mod fit;
