//! フェーズ0の局面と期待を公開APIで確認する、一時実行専用のテスト。
use std::collections::BTreeMap;

use minase_core::{
    Bitboard, LionRule, Move, MoveGenerator, MoveRules, Position, PositionBuilder, PromotionRule,
    RuleCode, Rules, Square, parse_sfen, to_sfen,
};

#[path = "phase0/promotion.rs"]
mod promotion;
#[path = "phase0/sample_count.rs"]
mod sample_count;

struct Fixture<'a> {
    turn: &'a str,
    extra: &'a str,
    prefix: &'a str,
    pawn_mark: &'a str,
    record: &'a str,
}

fn swap_square(square: Square) -> Square {
    Square::new(square.file(), 11 - square.rank()).unwrap()
}

fn parse_square(text: &str, swap: bool) -> Square {
    let (file, rank) = text.split_at(text.len() - 1);
    let position = Square::new(
        12 - file.parse::<u8>().unwrap(),
        11 - (rank.as_bytes()[0] - b'a'),
    )
    .unwrap();
    if swap {
        swap_square(position)
    } else {
        position
    }
}

fn named_move(text: &str, swap: bool) -> Move {
    let (text, promote) = text.strip_suffix('+').map_or((text, false), |s| (s, true));
    let mut squares = text
        .split_inclusive(|ch: char| ch.is_ascii_lowercase())
        .map(|text| parse_square(text, swap));
    let from = squares.next().unwrap();
    let second = squares.next().unwrap();
    let (mid, to) = squares
        .next()
        .map_or((None, second), |to| (Some(second), to));
    assert!(squares.next().is_none(), "{text}");
    Move {
        from,
        mid,
        to,
        promote,
    }
}

fn assembled(turn: &str, extra: &str) -> Position {
    let mut cells = [[None; 12]; 12];
    let default_black_king =
        (!extra.split_whitespace().any(|piece| piece.starts_with('K'))).then_some("K12l");
    let pieces = std::iter::once("k12a")
        .chain(default_black_king)
        .chain(extra.split_whitespace());
    for placement in pieces {
        let n = if placement.starts_with('+') { 2 } else { 1 };
        let (piece, square) = placement.split_at(n);
        let square = parse_square(square, false);
        let cell = &mut cells[usize::from(11 - square.rank())][usize::from(square.file())];
        assert!(
            cell.replace(piece).is_none(),
            "{placement} collides in {extra}"
        );
    }
    let rows: Vec<_> = cells
        .iter()
        .map(|row| {
            let mut text = String::new();
            let mut empty = 0;
            for cell in row.iter().copied().chain([Some("")]) {
                if let Some(piece) = cell {
                    if empty > 0 {
                        text.push_str(&empty.to_string());
                        empty = 0;
                    }
                    text.push_str(piece);
                } else {
                    empty += 1;
                }
            }
            text
        })
        .collect();
    parse_sfen(&format!("{} {turn}", rows.join("/"))).unwrap()
}

fn rebuilt(
    position: &Position,
    skip: Option<Square>,
    mark: Option<Square>,
    swap: bool,
) -> Position {
    let turn = position.side_to_move();
    let mut builder = PositionBuilder::new(if swap { turn.opposite() } else { turn });
    for square in Square::all().filter(|sq| Some(*sq) != skip) {
        if let Some(piece) = position.piece_at(square) {
            let deferred = position.promotion_deferred().contains(square);
            let (square, piece) = if swap {
                let color = piece.color().unwrap().opposite();
                let kind = piece.kind().unwrap();
                let code = if piece.is_promoted() {
                    minase_core::PieceCode::new_promoted(color, kind)
                } else {
                    minase_core::PieceCode::new(color, kind)
                };
                (swap_square(square), code.unwrap())
            } else {
                (square, piece)
            };
            builder.put(square, piece).unwrap();
            if deferred {
                builder.mark_promotion_deferred(square).unwrap();
            }
        }
    }
    if let Some(square) = mark {
        builder.mark_promotion_deferred(square).unwrap();
    }
    let mut position_after = builder.finish().unwrap();
    let record = position.lion_capture_square();
    position_after
        .set_lion_capture(if swap {
            record.map(swap_square)
        } else {
            record
        })
        .unwrap();
    position_after
}

fn starting_position(fixture: &Fixture<'_>, swap: bool) -> Position {
    let d0 = assembled(fixture.turn, fixture.extra);
    let mark = (fixture.pawn_mark != "-").then(|| parse_square(fixture.pawn_mark, swap));
    if swap || mark.is_some() {
        rebuilt(&d0, None, mark, swap)
    } else {
        d0
    }
}

fn all_rules() -> Vec<MoveRules> {
    let mut rules = Vec::new();
    for lion in [
        LionRule::L0 { l4: false },
        LionRule::L0 { l4: true },
        LionRule::L1,
    ] {
        for lm in 0..4 {
            for promotion in [PromotionRule::P0, PromotionRule::P1, PromotionRule::P2] {
                for pm in 0..16 {
                    rules.push(MoveRules {
                        lion,
                        l2: lm & 1 != 0,
                        l3: lm & 2 != 0,
                        promotion,
                        p3: pm & 1 != 0,
                        p4: pm & 2 != 0,
                        p5: pm & 4 != 0,
                        p6: pm & 8 != 0,
                    });
                }
            }
        }
    }
    rules
}

fn explicit_rules(text: &str) -> MoveRules {
    let mut codes: Vec<RuleCode> = text.split('+').map(|code| code.parse().unwrap()).collect();
    if !codes
        .iter()
        .any(|code| matches!(code, RuleCode::L0 | RuleCode::L1))
    {
        codes.push(RuleCode::L0);
    }
    if !codes
        .iter()
        .any(|code| matches!(code, RuleCode::P0 | RuleCode::P1 | RuleCode::P2))
    {
        codes.push(RuleCode::P0);
    }
    codes.extend([RuleCode::R1, RuleCode::E0]);
    Rules::from_codes(&codes).unwrap().moves
}

fn checks(all: &[MoveRules], relation: &str, fixture: &str, label: &str) -> Vec<MoveRules> {
    match label {
        "all" => all.to_vec(),
        "l3off" | "l3on" => all
            .iter()
            .copied()
            .filter(|rules| rules.l3 == (label == "l3on"))
            .collect(),
        _ if relation == "T-B" => {
            let base = explicit_rules(label);
            all.iter()
                .copied()
                .filter(|rules| rules.promotion == base.promotion && rules.p5 == base.p5)
                .collect()
        }
        _ if relation == "T-C" => {
            let base = explicit_rules(label);
            all.iter()
                .copied()
                .filter(|rules| {
                    rules.promotion == base.promotion
                        && (!fixture.starts_with("TC4") || rules.p4 == base.p4)
                })
                .collect()
        }
        _ => vec![explicit_rules(label)],
    }
}

fn run_prefix(
    mut position: Position,
    prefix: &str,
    swap: bool,
    generator: &MoveGenerator,
) -> Result<Position, String> {
    for step in prefix.split_whitespace().filter(|s| *s != "-") {
        position
            .try_make_move(named_move(step, swap), generator)
            .map_err(|_| format!("prefix move {step} rejected in {}", to_sfen(&position)))?;
    }
    Ok(position)
}

fn expected_versions(text: &str) -> (bool, bool) {
    match text {
        "0" => (false, false),
        "n" => (true, false),
        "b" => (true, true),
        "y" => (false, true),
        _ => panic!("unknown expected version mask {text}"),
    }
}

fn fixtures() -> BTreeMap<&'static str, Fixture<'static>> {
    include_str!("phase0/positions.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let [name, turn, extra, prefix, pawn_mark, record] =
                line.split('|').collect::<Vec<_>>().try_into().unwrap();
            (
                name,
                Fixture {
                    turn,
                    extra,
                    prefix,
                    pawn_mark,
                    record,
                },
            )
        })
        .collect()
}

#[test]
fn phase0_witnesses_and_trajectories() {
    let fixtures = fixtures();
    let all = all_rules();
    assert_eq!(all.len(), 576);
    let mut failures = 0;
    for (index, row) in include_str!("phase0/expectations.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .enumerate()
    {
        let [relation, name, transform, query, expectations, _article] =
            row.split('|').collect::<Vec<_>>().try_into().unwrap();
        let fixture = &fixtures[name];
        for swap in [false, true] {
            let start = starting_position(fixture, swap);
            let mut total = 0;
            let mut failed = 0;
            for (label, versions) in expectations
                .split_whitespace()
                .map(|pair| pair.split_once('=').unwrap())
            {
                for rules in checks(&all, relation, name, label) {
                    total += 1;
                    let generator = MoveGenerator::new(rules);
                    let mut position =
                        match run_prefix(start.clone(), fixture.prefix, swap, &generator) {
                            Ok(position) => position,
                            Err(error) => {
                                println!("DIFF\t{name}\t{swap}\t{rules:?}\t{error}");
                                failed += 1;
                                continue;
                            }
                        };
                    let expected_record =
                        (fixture.record != "-").then(|| parse_square(fixture.record, swap));
                    if position.lion_capture_square() != expected_record {
                        println!(
                            "DIFF\t{name}\t{swap}\t{rules:?}\trecord expected {expected_record:?}, actual {:?}",
                            position.lion_capture_square()
                        );
                        failed += 1;
                        continue;
                    }
                    match transform {
                        "p" => {}
                        "p-" => position.set_lion_capture(None).unwrap(),
                        drop_square => {
                            let square =
                                parse_square(drop_square.strip_prefix("drop:").unwrap(), swap);
                            position = rebuilt(&position, Some(square), None, false);
                            position.set_lion_capture(None).unwrap();
                        }
                    }
                    let plain = named_move(query, swap);
                    let promoted = Move {
                        promote: true,
                        ..plain
                    };
                    let actual = if relation.split(',').any(|r| matches!(r, "L-G" | "L-H")) {
                        let mut base = Vec::new();
                        let mut moves = Vec::new();
                        (
                            generator.is_legal_move(&position, plain, &mut base, &mut moves),
                            generator.is_legal_move(&position, promoted, &mut base, &mut moves),
                        )
                    } else {
                        let mut moves = Vec::new();
                        generator.generate_moves(&position, &mut moves);
                        (moves.contains(&plain), moves.contains(&promoted))
                    };
                    let expected = expected_versions(versions);
                    if actual != expected {
                        println!(
                            "DIFF\t{name}\t{swap}\t{rules:?}\t{transform}\t{query}\texpected {expected:?}\tactual {actual:?}\t{}",
                            to_sfen(&position)
                        );
                        failed += 1;
                    }
                }
            }
            failures += failed;
            println!(
                "ROW\t{:02}\t{name}\t{transform}\t{query}\t{}\t{total}\t{failed}",
                index + 1,
                if swap { 'w' } else { 'b' }
            );
        }
    }
    let fixture = &fixtures["TA"];
    for swap in [false, true] {
        let mut reference = [None, None, None];
        let mut failed = 0;
        for &rules in &all {
            let mut position = starting_position(fixture, swap);
            let generator = MoveGenerator::new(rules);
            for (index, step) in fixture.prefix.split_whitespace().enumerate() {
                if let Err(error) = position.try_make_move(named_move(step, swap), &generator) {
                    println!("DIFF\tTA\t{swap}\t{rules:?}\t{step} rejected: {error}");
                    failed += 1;
                    break;
                }
                let board_and_turn = to_sfen(&position);
                let expected_board = reference[index].get_or_insert_with(|| board_and_turn.clone());
                let record = (index == 0).then(|| parse_square("10f", swap));
                let mark = if index == 2 && (rules.p5 || rules.promotion != PromotionRule::P0) {
                    Bitboard::from_square(parse_square("6d", swap))
                } else {
                    Bitboard::EMPTY
                };
                if board_and_turn != *expected_board
                    || position.lion_capture_square() != record
                    || position.promotion_deferred() != mark
                {
                    println!(
                        "DIFF\tTA\t{swap}\t{rules:?}\t{step}\texpected {expected_board}, {record:?}, {mark:?}\tactual {board_and_turn}, {:?}, {:?}",
                        position.lion_capture_square(),
                        position.promotion_deferred()
                    );
                    failed += 1;
                }
            }
        }
        failures += failed;
        println!(
            "TRACE\tTA\t{}\t{}\t{failed}",
            if swap { 'w' } else { 'b' },
            all.len()
        );
    }
    assert_eq!(failures, 0, "see DIFF lines for discrepancies");
}
