// Classify the position at handover without consulting later moves.
use minase_core::{rules::parse_rule_set, to_sfen};
use std::io::{self, BufRead};

fn main() {
    for line in io::stdin().lock().lines() {
        let r: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let rules =
            Rules::from_codes(&parse_rule_set(r["rules"].as_str().unwrap()).unwrap()).unwrap();
        let mut game = Game::new(rules);
        for token in r["moves"].as_array().unwrap() {
            let mv = usi::parse(game.position(), token.as_str().unwrap()).unwrap();
            assert_eq!(game.play(mv).unwrap(), GameStatus::Ongoing);
        }
        let mut count = 0;
        let proof = forced(&game, &mut count);
        let pos = game.position();
        let side = if pos.side_to_move() == Color::Black {
            0
        } else {
            1
        };
        println!(
            "{}",
            json!({"position":to_sfen(pos),"side":side,"win":proof})
        );
    }
}
