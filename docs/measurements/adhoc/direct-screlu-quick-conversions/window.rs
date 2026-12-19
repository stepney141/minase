use minase_core::rules::parse_rule_set;
use std::io::{self, BufRead};

fn inspect(request: &Value) -> Value {
    let rules =
        Rules::from_codes(&parse_rule_set(request["rules"].as_str().unwrap()).unwrap()).unwrap();
    let mut g = Game::new(rules);
    let moves = request["moves"].as_array().unwrap();
    let prefix = request["start"].as_u64().unwrap() as usize;
    assert!(prefix < moves.len() && moves.len() <= 4096);
    let mut proofs = Vec::new();
    let mut count = 0;
    for (i, t) in moves.iter().enumerate() {
        let side = g.position().side_to_move();
        let mv = usi::parse(g.position(), t.as_str().unwrap()).unwrap();
        let exists = if i >= prefix {
            forced(&g, &mut count)
        } else {
            None
        };
        let status = g.play(mv).unwrap();
        if let Some((choice, plies)) = exists {
            let chosen = match status {
                s if won(s, side) => Some(1),
                GameStatus::Ongoing if wins_after_reply(&g, side, &mut count) => Some(3),
                _ => None,
            };
            if choice == t.as_str().unwrap() {
                assert_eq!(chosen, Some(plies));
            }
            proofs.push(json!([i - prefix + 1, choice, plies, chosen]));
        } else if i >= prefix {
            assert!(!won(status, side));
        }
    }
    let expected = request["status"].as_str().unwrap().replace('-', "");
    let observed = match g.status() {
        GameStatus::Ongoing => {
            assert_eq!(moves.len(), 4096);
            "ongoing".to_string()
        }
        GameStatus::Finished(GameResult::Draw { reason }) => format!("draw {reason:?}"),
        GameStatus::Finished(GameResult::Win { winner, reason }) => {
            format!("win {winner:?} {reason:?}")
        }
    };
    assert_eq!(expected, observed.to_lowercase());
    json!({"key":request["key"],"nodes":count,"proofs":proofs,"turns":moves.len()-prefix})
}

fn main() {
    for line in io::stdin().lock().lines() {
        let row: Value = serde_json::from_str(&line.unwrap()).unwrap();
        println!("{}", inspect(&row));
    }
}
