//! Count one-move results before the bot's recorded moves, including quiet moves.
use minase_core::{
    Color, Game, GameResult, GameStatus, Rules, notation::usi, rules::parse_rule_set,
};
use serde_json::{Value, json};
use std::io::{self, BufRead};

fn main() {
    let rules = Rules::from_codes(&parse_rule_set("L1,L2,P0,P3,R1,E1,E3").unwrap()).unwrap();
    for line in io::stdin().lock().lines() {
        let item: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let bot = match item["bot"].as_str().unwrap() {
            "sente" => Color::Black,
            "gote" => Color::White,
            side => panic!("unknown side {side}"),
        };
        let moves = item["moves"].as_array().unwrap();
        let mut game = Game::new(rules);
        let mut events = Vec::new();
        let mut turns = 0;
        let mut choices = 0;
        let mut actual = GameStatus::Ongoing;
        for (i, text) in moves.iter().enumerate() {
            assert_eq!(
                actual,
                GameStatus::Ongoing,
                "line {}, ply {}",
                item["line"],
                i + 1
            );
            let played = usi::parse(game.position(), text.as_str().unwrap())
                .unwrap_or_else(|e| panic!("line {}, ply {}: {text} {e:?}", item["line"], i + 1));
            let mut wins = Vec::new();
            let mut draw = None;
            let own = game.position().side_to_move() == bot;
            if own {
                turns += 1;
                let legal = game.legal_moves();
                assert!(legal.contains(&played));
                choices += legal.len();
                for mv in legal {
                    let next = game.clone().play(mv).unwrap();
                    let notation = || usi::text_generated(game.position(), mv);
                    match next {
                        GameStatus::Finished(GameResult::Win { winner, reason })
                            if winner == bot =>
                        {
                            wins.push((notation(), format!("{reason:?}")))
                        }
                        GameStatus::Finished(GameResult::Draw { reason }) if draw.is_none() => {
                            draw = Some((notation(), format!("{reason:?}")))
                        }
                        _ => {}
                    }
                }
            }
            actual = game
                .play(played)
                .unwrap_or_else(|e| panic!("line {}, ply {}: {text} {e:?}", item["line"], i + 1));
            if own && (!wins.is_empty() || draw.is_some()) {
                let won = matches!(actual, GameStatus::Finished(GameResult::Win{winner,..}) if winner==bot);
                events.push(json!({"ply":i+1,"wins":wins,"draw":draw,"won":won}));
            }
        }
        let end = match actual {
            GameStatus::Ongoing => "ongoing".to_owned(),
            GameStatus::Finished(GameResult::Draw { reason }) => format!("draw {reason:?}"),
            GameStatus::Finished(GameResult::Win { winner, reason }) => {
                let outcome = if winner == bot { "win" } else { "loss" };
                format!("{outcome} {reason:?}")
            }
        };
        println!(
            "{}",
            json!({"line":item["line"],"turns":turns,"choices":choices,"end":end,"events":events})
        );
    }
}
