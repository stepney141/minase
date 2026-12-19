//! Classify each move using up to three plies of referee adjudication.
use minase_core::{Color, Game, GameResult, GameStatus, Rules, notation::usi, to_sfen};
use serde_json::{Value, json};
use std::io::{self, BufRead};

fn forces(g: &Game, target: Color, depth: u32, count: &mut u64) -> bool {
    *count += 1;
    match g.status() {
        GameStatus::Finished(GameResult::Win { winner, .. }) => return winner == target,
        GameStatus::Finished(GameResult::Draw { .. }) => return false,
        GameStatus::Ongoing => {}
    }
    if depth == 0 {
        return false;
    }
    let turn = g.position().side_to_move() == target;
    let moves = g.legal_moves();
    assert!(!moves.is_empty());
    for mv in moves {
        let mut next = g.clone();
        next.play(mv).unwrap();
        if forces(&next, target, depth - 1, count) == turn {
            return turn;
        }
    }
    !turn
}

fn main() {
    for line in io::stdin().lock().lines() {
        let item: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let mut game = Game::new(Rules::LISHOGI);
        for m in item["moves"].as_str().unwrap().split_whitespace() {
            let mv = usi::parse(game.position(), m).unwrap();
            assert_eq!(game.play(mv).unwrap(), GameStatus::Ongoing);
        }
        let side = game.position().side_to_move();
        assert_eq!(item["player"], usize::from(side == Color::White));
        assert_eq!(
            to_sfen(game.position()),
            format!(
                "{} {}",
                item["board"].as_str().unwrap(),
                if side == Color::Black { "b" } else { "w" }
            )
        );
        let mut one = Vec::new();
        let mut three = Vec::new();
        let mut lost = Vec::new();
        let mut seen = 0;
        let mut played = false;
        let moves = game.legal_moves();
        let n = moves.len();
        for mv in moves {
            let mut next = game.clone();
            let status = next.play(mv).unwrap();
            let text = usi::text_generated(game.position(), mv);
            played |= item["move"] == text;
            if forces(&next, side.opposite(), 1, &mut seen) {
                lost.push(text);
            } else if forces(&next, side, 2, &mut seen) {
                if status == GameStatus::Ongoing {
                    three.push(text);
                } else {
                    one.push(text);
                }
            }
        }
        assert!(played);
        println!(
            "{}",
            json!({"stage":item["stage"],"game":item["game"],"legal":n,
                            "one":one,"three":three,"lost":lost,"visits":seen})
        );
    }
}
