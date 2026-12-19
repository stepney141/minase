//! Replay each complete record and identify first material leads before each turn.
#[allow(dead_code)]
mod handcrafted;

use minase_core::{
    Color, Game, GameStatus, PieceKind, Rules, notation::usi, rules::parse_rule_set,
};
use serde_json::{Value, json};
use std::io::{self, BufRead};

fn tally(g: &Game, c: Color) -> i32 {
    let p = g.position();
    p.pieces_of(c)
        .into_iter()
        .map(|sq| {
            let k = p.piece_at(sq).unwrap().kind().unwrap();
            match k {
                PieceKind::King | PieceKind::CrownPrince => 0,
                _ => handcrafted::piece_value(k),
            }
        })
        .sum()
}

fn near(g: &Game, c: Color) -> usize {
    let p = g.position();
    let royal = |sq| {
        matches!(
            p.piece_at(sq).unwrap().kind().unwrap(),
            PieceKind::King | PieceKind::CrownPrince
        )
    };
    let targets = p
        .pieces_of(c.opposite())
        .into_iter()
        .filter(|&sq| royal(sq))
        .collect::<Vec<_>>();
    assert!(!targets.is_empty());
    p.pieces_of(c)
        .into_iter()
        .filter(|&sq| {
            !royal(sq)
                && targets.iter().any(|target| {
                    target.file().abs_diff(sq.file()) <= 3 && target.rank().abs_diff(sq.rank()) <= 3
                })
        })
        .count()
}

fn first_hits(item: &Value) -> Value {
    let rules =
        Rules::from_codes(&parse_rule_set(item["rules"].as_str().unwrap()).unwrap()).unwrap();
    let start = item["opening"].as_u64().unwrap() as usize;
    let mut g = Game::new(rules);
    let mut status = GameStatus::Ongoing;
    let mut base = None;
    let mut seen = [[false; 3]; 2];
    let mut hits = Vec::new();
    for (ply, name) in item["moves"].as_array().unwrap().iter().enumerate() {
        assert_eq!(status, GameStatus::Ongoing);
        if ply >= start {
            let b = tally(&g, Color::Black);
            let w = tally(&g, Color::White);
            let v = (b - w) - *base.get_or_insert(b - w);
            let (side, lead, enemy) = match g.position().side_to_move() {
                Color::Black => (0, v, w),
                Color::White => (1, -v, b),
            };
            for (i, limit) in [1500, 3000, 5000].into_iter().enumerate() {
                if lead >= limit && !seen[side][i] {
                    seen[side][i] = true;
                    let count = near(&g, g.position().side_to_move());
                    hits.push(json!([side, limit, ply, lead, enemy, count]));
                }
            }
        }
        let mv = usi::parse(g.position(), name.as_str().unwrap()).unwrap();
        status = g.play(mv).unwrap();
    }
    assert!(matches!(status, GameStatus::Finished(_)));
    json!(hits)
}
fn main() {
    for line in io::stdin().lock().lines() {
        let item: Value = serde_json::from_str(&line.unwrap()).unwrap();
        println!("{}", first_hits(&item));
    }
}
