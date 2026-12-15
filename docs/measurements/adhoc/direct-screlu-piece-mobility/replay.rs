//! Check each observation with the engine's own move parser, position and attacks.
use minase_core::{
    Color, Game, PieceKind, Position, Rules, Square, notation::usi, rules::parse_rule_set,
};
use serde_json::Value;
use std::io::{self, BufRead};

// All three indicators are geometric. Neither material exchanges nor the
// consequences for a royal piece are assigned a value.
#[derive(Default)]
struct Stats {
    n: u32,
    blocked: u32,
    support: u32,
    blocked_support: u32,
    reach: u32,
    target: u32,
    run: [u32; 3],
    longest: [u32; 3],
}

impl Stats {
    fn update(&mut self, p: &Position, from: Square) {
        let us = p.side_to_move();
        let them = match us {
            Color::Black => Color::White,
            Color::White => Color::Black,
        };
        let occupied = p.occupied();
        let controlled = p.piece_control(from);
        let to = controlled & !p.pieces_of(us);
        let target = !(to & p.pieces_of(them)).is_empty();
        let mut defended = false;
        for ally in controlled & p.pieces_of(us) {
            if !p.attackers_to_by(them, ally, occupied).is_empty() {
                defended = true;
                break;
            }
        }
        let mut cleared = occupied;
        cleared.clear(from);
        let mut free = false;
        for dest in to {
            // A captured enemy no longer attacks. The target square is not
            // traversed when tracing rays backwards to find the attackers.
            let mut remaining = cleared;
            remaining.clear(dest);
            let attacks = p.attackers_to_by(them, dest, remaining);
            if self.n == 0 {
                let mut after = remaining;
                after.set(dest);
                let mut forward = minase_core::Bitboard::EMPTY;
                for origin in p.pieces_of(them) & remaining {
                    let kind = p.piece_at(origin).unwrap().kind().unwrap();
                    if Position::piece_control_with_occupancy(after, them, kind, origin)
                        .contains(dest)
                    {
                        forward.set(origin);
                    }
                }
                assert_eq!(attacks, forward);
            }
            if attacks.is_empty() {
                free = true;
                if self.n > 0 {
                    break;
                }
            }
        }
        let blocked = to.is_empty();
        self.n += 1;
        self.blocked += u32::from(blocked);
        self.support += u32::from(defended);
        self.blocked_support += u32::from(blocked && defended);
        self.reach += u32::from(free);
        self.target += u32::from(target);
        for (i, test) in [blocked, !free, !free && !target && !defended]
            .into_iter()
            .enumerate()
        {
            self.run[i] = if test { self.run[i] + 1 } else { 0 };
            self.longest[i] = self.longest[i].max(self.run[i]);
        }
    }
}

struct Piece<'a> {
    owner: Color,
    stats: Stats,
    kind: PieceKind,
    square: Option<Square>,
    record: &'a Value,
    moved: Option<usize>,
    taken: Option<usize>,
    promoted: Option<usize>,
    count: usize,
}

fn replay(entry: &Value, rules: Rules) -> usize {
    let mut game = Game::new(rules);
    let mut tracked = Vec::new();
    let first = if entry["side"] == 0 {
        Color::Black
    } else {
        assert_eq!(entry["side"], 1);
        Color::White
    };
    for owner in [Color::Black, Color::White] {
        let data = &entry[if owner == first { "first" } else { "second" }];
        if data.is_null() {
            continue;
        }
        for (symbol, kind) in [
            ("r", PieceKind::Rook),
            ("b", PieceKind::Bishop),
            ("h", PieceKind::DragonHorse),
            ("d", PieceKind::DragonKing),
            ("q", PieceKind::FreeKing),
            ("o", PieceKind::Kirin),
        ] {
            for square in game.position().pieces_of_kind(owner, kind) {
                let file = if owner == Color::Black {
                    12 - square.file()
                } else {
                    1 + square.file()
                };
                let record = &data[format!("{symbol}{file}")];
                assert_eq!(record["file"], file);
                tracked.push(Piece {
                    owner,
                    stats: Stats::default(),
                    kind,
                    square: Some(square),
                    record,
                    moved: None,
                    taken: None,
                    promoted: None,
                    count: 0,
                });
            }
        }
    }
    assert_eq!(
        tracked.len(),
        if entry["second"].is_null() { 10 } else { 20 }
    );
    let moves = entry["moves"].as_array().unwrap();
    assert!(moves.len() <= 160);
    for (i, text) in moves.iter().enumerate() {
        let p = game.position();
        let side = p.side_to_move();
        let m = usi::parse(p, text.as_str().unwrap()).unwrap();
        for t in &mut tracked {
            if let Some(s) = t.square {
                let pc = p.piece_at(s).unwrap();
                assert_eq!(pc.kind(), Some(t.kind));
                assert_eq!(pc.color(), Some(t.owner));
                assert!(!pc.is_promoted());
                if i >= 20 && side == t.owner {
                    let destinations = (p.piece_control(s) & !p.pieces_of(side)).popcount();
                    assert_eq!(t.record["destinations"][t.count], destinations);
                    if i < 100 {
                        t.stats.update(p, s);
                    }
                    t.count += 1;
                }
                if s == m.from {
                    t.moved.get_or_insert(i + 1);
                    if m.promote {
                        t.promoted = Some(i + 1);
                        t.square = None;
                    } else {
                        t.square = Some(m.to);
                    }
                } else if Some(s) == m.mid || s == m.to {
                    t.taken = Some(i + 1);
                    t.square = None;
                }
            }
        }
        game.play(m).unwrap();
    }
    for t in &tracked {
        for (k, v) in [
            ("moved", t.moved),
            ("taken", t.taken),
            ("promoted", t.promoted),
        ] {
            assert_eq!(t.record[k], serde_json::json!(v));
        }
        assert_eq!(t.count, t.record["destinations"].as_array().unwrap().len());
    }
    let mut out = Vec::new();
    for t in &tracked {
        let z = &t.stats;
        out.push(serde_json::json!([
            t.owner != first,
            t.record["kind"],
            t.record["file"],
            z.n,
            z.blocked,
            z.support,
            z.blocked_support,
            z.reach,
            z.target,
            z.longest
        ]));
    }
    println!("{}", serde_json::Value::Array(out));
    tracked.iter().map(|t| t.count).sum()
}

fn main() {
    let mut games = 0;
    let mut observed = 0;
    let mut turns = 0;
    let rules =
        Rules::from_codes(&parse_rule_set(&std::env::args().nth(1).unwrap()).unwrap()).unwrap();
    for line in io::stdin().lock().lines() {
        let row: Value = serde_json::from_str(&line.unwrap()).unwrap();
        games += 1;
        turns += row["moves"].as_array().unwrap().len();
        observed += replay(&row, rules);
    }
    assert!(games > 0);
    println!("{games} {turns} {observed}");
}
