//! Replay both full continuations with the game referee including the complete prefix.
use minase_core::{
    Color, Game, GameResult, GameStatus, Rules, notation::usi, rules::parse_rule_set,
};
use serde_json::Value;
use std::io::{self, BufRead};

fn main() {
    let mut n = 0;
    let mut turns = 0;
    for line in io::stdin().lock().lines() {
        let item: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let rules =
            Rules::from_codes(&parse_rule_set(item["rules"].as_str().unwrap()).unwrap()).unwrap();
        let mut g = Game::new(rules);
        let mut state = GameStatus::Ongoing;
        let text = item["status"].as_str().unwrap();
        let moves = item["moves"].as_array().unwrap();
        assert!(moves.len() <= 4096);
        for name in moves {
            assert_eq!(state, GameStatus::Ongoing);
            let m = usi::parse(g.position(), name.as_str().unwrap()).unwrap();
            state = g.play(m).unwrap();
        }
        let expected = text.replace('-', "").to_lowercase();
        let actual = match state {
            GameStatus::Ongoing => {
                assert_eq!(moves.len(), 4096);
                String::from("ongoing")
            }
            GameStatus::Finished(GameResult::Draw { reason }) => format!("draw {reason:?}"),
            GameStatus::Finished(GameResult::Win { winner, reason }) => {
                let name = if winner == Color::Black {
                    "black"
                } else {
                    "white"
                };
                format!("win {name} {reason:?}")
            }
        };
        assert_eq!(expected, actual.to_lowercase());
        n += 1;
        turns += moves.len();
    }
    println!("{n} {turns}");
}
