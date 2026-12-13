//! 初期配置の先手から同じ種類の駒をすべて除き、実戦局面からは両軍の駒を1枚ずつ除く。
use minase::eval::{features::piece_state, nnue::read_network_file};
use minase_core::{
    Color, MoveGenerator, Position, PositionBuilder, Rules, Square, notation::usi,
    rules::parse_rule_set,
};
use std::{collections::BTreeMap, env, fs, path::Path};

fn without(before: &Position, removed: &[Square]) -> Position {
    let mut builder = PositionBuilder::new(before.side_to_move());
    for sq in Square::all() {
        if let Some(piece) = before.piece_at(sq)
            && !removed.contains(&sq)
        {
            builder.put(sq, piece).unwrap();
        }
    }
    let mut after = builder.finish().unwrap();
    after
        .set_lion_capture(before.lion_capture_square())
        .unwrap();
    after
}

#[derive(Default)]
struct Counts {
    n: usize,
    sum: i64,
    reversed: usize,
    largest: i32,
    stm_reversed: usize,
    zero: usize,
}

fn main() {
    let [positions, gen3, corrected, v260]: [String; 4] =
        env::args().skip(1).collect::<Vec<_>>().try_into().unwrap();
    let networks = [gen3, corrected, v260].map(|path| read_network_file(Path::new(&path)).unwrap());
    let scores = |pos: &Position, side| {
        networks
            .each_ref()
            .map(|n| n.network().evaluate_for(pos, side).unwrap())
    };
    let initial = Position::initial();
    let base = scores(&initial, Color::Black);
    println!("initial,all,0,{},{},{}", base[0], base[1], base[2]);
    let mut kinds = BTreeMap::new();
    for sq in Square::all() {
        if let Some(p) = initial.piece_at(sq)
            && p.color() == Some(Color::Black)
            && !matches!(piece_state(p), 11 | 21)
        {
            kinds
                .entry(piece_state(p))
                .or_insert_with(Vec::new)
                .push(sq);
        }
    }
    assert_eq!(kinds.len(), 20);
    for (k, group) in kinds {
        let now = scores(&without(&initial, &group), Color::Black);
        println!(
            "initial,{k},{},{},{},{}",
            group.len(),
            now[0] - base[0],
            now[1] - base[1],
            now[2] - base[2]
        );
    }
    // 棋譜の採取時と同じ、HaChuと対局した際の規則を使う。
    let rules = Rules::from_codes(&parse_rule_set("L1,L3,P0,P5,P6,R2,E1,E2").unwrap()).unwrap();
    let generator = MoveGenerator::new(rules.moves);
    let records: Vec<serde_json::Value> =
        serde_json::from_reader(fs::File::open(positions).unwrap()).unwrap();
    assert_eq!(records.len(), 12127);
    let mut results: BTreeMap<usize, [Counts; 3]> = BTreeMap::new();
    for row in records {
        let mut pos = Position::initial();
        for mv in row["moves"].as_array().unwrap() {
            let m = usi::parse(&pos, mv.as_str().unwrap()).unwrap();
            pos.try_make_move(m, &generator).unwrap();
        }
        let before = Color::ALL.map(|side| scores(&pos, side));
        for sq in Square::all() {
            let Some(piece) = pos.piece_at(sq) else {
                continue;
            };
            let state = piece_state(piece);
            if matches!(state, 11 | 21) {
                continue;
            }
            let owner = piece.color().unwrap();
            let stm = pos.side_to_move();
            let after = without(&pos, &[sq]);
            let a = scores(&after, owner);
            let b = if stm == owner { a } else { scores(&after, stm) };
            let index = |side| Color::ALL.iter().position(|s| *s == side).unwrap();
            for (i, c) in results.entry(state).or_default().iter_mut().enumerate() {
                let delta = a[i] - before[index(owner)][i];
                let stm_delta = (b[i] - before[index(stm)][i]) * if stm == owner { 1 } else { -1 };
                c.n += 1;
                c.sum += i64::from(delta);
                c.reversed += usize::from(delta > 0);
                c.stm_reversed += usize::from(stm_delta > 0);
                c.zero += usize::from(delta == 0);
                c.largest = c.largest.max(delta);
            }
        }
    }
    for (k, rows) in results {
        for (i, c) in rows.iter().enumerate() {
            println!(
                "sample,{k},{i},{},{},{},{},{},{}",
                c.n, c.sum, c.reversed, c.largest, c.stm_reversed, c.zero
            );
        }
    }
}
