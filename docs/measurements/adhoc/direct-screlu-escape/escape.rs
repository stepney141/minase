//! Test a direct move and protection by another piece against every immediate reply.
#[allow(dead_code)]
mod handcrafted;
use handcrafted::piece_value;
use minase_core::{
    Color, Game, GameResult, GameStatus, Move, PieceKind, Rules, Square, notation::usi,
    rules::parse_rule_set,
};
use serde_json::{Value, json};
use std::io::{self, BufRead};

fn loses(st: GameStatus, own: Color) -> bool {
    matches!(st,GameStatus::Finished(GameResult::Win{winner,..}) if winner!=own)
}

fn covers(root: &Game, mv: Move, from: Square) -> bool {
    let own = root.position().side_to_move();
    let mut next = root.clone();
    let sq = if mv.from == from { mv.to } else { from };
    match next.play(mv).unwrap() {
        GameStatus::Ongoing => {}
        end => return !loses(end, own),
    }
    assert_eq!(next.position().piece_at(sq).unwrap().color(), Some(own));
    for reply in next.legal_moves() {
        if next.position().captured_squares(reply).contains(&Some(sq)) {
            return false;
        }
        if loses(next.clone().play(reply).unwrap(), own) {
            return false;
        }
    }
    true
}

fn gain(g: &Game, m: Move) -> i32 {
    let p = g.position();
    let kind = |sq| p.piece_at(sq).unwrap().kind().unwrap();
    let mut gain = p
        .captured_squares(m)
        .into_iter()
        .flatten()
        .map(|sq| piece_value(kind(sq)))
        .sum::<i32>();
    if usi::text_generated(p, m).ends_with('+') {
        let k = kind(m.from);
        gain += piece_value(k.promoted().unwrap()) - piece_value(k);
    }
    gain
}

fn test(row: &Value) -> Value {
    let rules =
        Rules::from_codes(&parse_rule_set(row["rules"].as_str().unwrap()).unwrap()).unwrap();
    let mut g = Game::new(rules);
    let own = match row["own"].as_str().unwrap() {
        "black" => Color::Black,
        "white" => Color::White,
        _ => panic!(),
    };
    let kind = match row["kind"].as_str().unwrap() {
        "r" => PieceKind::Rook,
        "b" => PieceKind::Bishop,
        _ => panic!(),
    };
    let sq = g
        .position()
        .pieces_of_kind(own, kind)
        .into_iter()
        .find(|s| row["file"] == 12 - s.file())
        .unwrap();
    let text = row["moves"].as_array().unwrap();
    let ply = row["ply"].as_u64().unwrap() as usize;
    assert!(ply >= 2 && (ply..=ply + 1).contains(&text.len()));
    for cmd in &text[..ply - 2] {
        let m = usi::parse(g.position(), cmd.as_str().unwrap()).unwrap();
        assert_ne!(m.from, sq);
        assert!(!g.position().captured_squares(m).contains(&Some(sq)));
        assert_eq!(g.play(m).unwrap(), GameStatus::Ongoing);
    }
    let p = g.position();
    assert_eq!(p.side_to_move(), own);
    assert_eq!(p.piece_at(sq).unwrap().kind(), Some(kind));
    let legal = g.legal_moves();
    let played = usi::parse(p, text[ply - 2].as_str().unwrap()).unwrap();
    assert_ne!(played.from, sq);
    assert!(legal.contains(&played));
    let open = legal.iter().any(|m| m.from == sq);
    let safe: Vec<_> = legal
        .iter()
        .copied()
        .filter(|&m| m.from == sq && covers(&g, m, sq))
        .map(|m| usi::text_generated(p, m))
        .collect();
    let escape = safe.first();
    let other = legal
        .iter()
        .copied()
        .find(|&m| m.from != sq && covers(&g, m, sq))
        .map(|m| usi::text_generated(p, m));
    let prior_gain = gain(&g, played);
    let prior = p.captured_squares(played).iter().flatten().count();
    let attacked = !p
        .attackers_to_by(own.opposite(), sq, p.occupied())
        .is_empty();
    assert_eq!(g.play(played).unwrap(), GameStatus::Ongoing);
    let capture = usi::parse(g.position(), text[ply - 1].as_str().unwrap()).unwrap();
    assert!(g.position().captured_squares(capture).contains(&Some(sq)));
    let actor = g.position().piece_at(capture.from).unwrap();
    let before = actor.kind().unwrap();
    let companions = g
        .position()
        .captured_squares(capture)
        .into_iter()
        .flatten()
        .count()
        - 1;
    let loss = gain(&g, capture);
    let status = g.play(capture).unwrap();
    let after = g.position().piece_at(capture.to).unwrap().kind().unwrap();
    assert_eq!(
        after,
        if text[ply - 1].as_str().unwrap().ends_with('+') {
            before.promoted().unwrap()
        } else {
            before
        }
    );
    let takes = |m| g.position().captured_squares(m).contains(&Some(capture.to));
    let can = status == GameStatus::Ongoing && g.legal_moves().into_iter().any(takes);
    let (recaptured, obtained, reply_gain) = if text.len() > ply {
        assert_eq!(status, GameStatus::Ongoing);
        let m = usi::parse(g.position(), text[ply].as_str().unwrap()).unwrap();
        assert!(g.legal_moves().contains(&m));
        (
            takes(m),
            g.position().captured_squares(m).iter().flatten().count(),
            gain(&g, m),
        )
    } else {
        (false, 0, 0)
    };
    assert!(!recaptured || can);
    json!({"safe":safe,"open":open,"escape":escape,"other":other,"attacked":attacked,
           "actor":format!("{before:?}"),"promoted":actor.is_promoted(),"after":format!("{after:?}"),
           "companions":companions,"prior_gain":prior_gain,"loss":loss,"reply_gain":reply_gain,
           "actor_margin":piece_value(before)-piece_value(kind),
           "can":can,"recaptured":recaptured,"prior":prior,"obtained":obtained})
}

fn main() {
    for line in io::stdin().lock().lines() {
        let row: Value = serde_json::from_str(&line.unwrap()).unwrap();
        println!("{}", test(&row));
    }
}
