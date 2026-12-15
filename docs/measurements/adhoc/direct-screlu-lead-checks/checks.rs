//! Inspect checks in the first 100 plies following a material lead.
use minase_core::{
    Color, Game, GameResult, GameStatus, Move, MoveGenerator, Rules, notation::usi,
    rules::parse_rule_set,
};
use serde_json::{Value, json};
use std::io::{self, BufRead};

fn wins(status: GameStatus, side: Color) -> bool {
    matches!(status, GameStatus::Finished(GameResult::Win{winner,..}) if winner==side)
}

// A check can leave the mover's own last royal exposed. A non-capture can also win.
fn qualifies(g: &Game, mv: Move) -> bool {
    let side = g.position().side_to_move();
    let mut reply = g.clone();
    let status = reply.play(mv).unwrap();
    if status != GameStatus::Ongoing {
        return wins(status, side);
    }
    let defender = side.opposite();
    !reply
        .legal_moves()
        .into_iter()
        .any(|r| wins(reply.clone().play(r).unwrap(), defender))
}

fn inspect(item: &Value) -> Value {
    let rules =
        Rules::from_codes(&parse_rule_set(item["rules"].as_str().unwrap()).unwrap()).unwrap();
    let generator = MoveGenerator::new(rules.moves);
    let mut g = Game::new(rules);
    let moves = item["moves"].as_array().unwrap();
    let start = item["start"].as_u64().unwrap() as usize;
    assert!(start < moves.len() && moves.len() <= 4096);
    let mut turns = Vec::new();
    for (i, t) in moves.iter().enumerate() {
        assert_eq!(g.status(), GameStatus::Ongoing);
        let p = g.position();
        let mv = usi::parse(p, t.as_str().unwrap()).unwrap();
        if (start..start + 100).contains(&i) {
            let check = p.gives_check(&generator, mv);
            let chosen = check && qualifies(&g, mv);
            let available = chosen
                || g.legal_moves()
                    .into_iter()
                    .any(|a| a != mv && p.gives_check(&generator, a) && qualifies(&g, a));
            let capture = p.captured_squares(mv).iter().flatten().count();
            turns.push(json!([t, available, chosen, check, capture, mv.promote]));
            let side = p.side_to_move();
            let status = g.play(mv).unwrap();
            assert_eq!(check, g.position().is_in_check(&generator));
            if check && status != GameStatus::Ongoing {
                assert_eq!(chosen, wins(status, side))
            }
        } else {
            g.play(mv).unwrap();
        }
    }
    let expected = item["status"].as_str().unwrap().replace('-', "");
    let actual = match g.status() {
        GameStatus::Ongoing => {
            assert_eq!(moves.len(), 4096);
            "ongoing".to_string()
        }
        GameStatus::Finished(GameResult::Draw { reason }) => format!("draw {reason:?}"),
        GameStatus::Finished(GameResult::Win { winner, reason }) => {
            format!("win {winner:?} {reason:?}")
        }
    };
    assert_eq!(expected, actual.to_lowercase());
    json!({"key":item["key"],"turns":turns})
}

fn main() {
    for line in io::stdin().lock().lines() {
        let item: Value = serde_json::from_str(&line.unwrap()).unwrap();
        println!("{}", inspect(&item));
    }
}
