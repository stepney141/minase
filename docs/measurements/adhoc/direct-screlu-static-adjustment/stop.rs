//! Return only boards for the predetermined stopping times, in MNSD square order.
use minase::training::records::encode_board;
use minase_core::{Game, GameStatus, Rules, notation::usi};
use serde_json::json;
use std::io::{self, BufRead};

fn main() {
    for input in io::stdin().lock().lines() {
        let line = input.unwrap();
        let mut fields = line.split_whitespace();
        let opening: usize = fields.next().unwrap().parse().unwrap();
        let side: usize = fields.next().unwrap().parse().unwrap();
        let lead = match fields.next().unwrap() {
            "-1" => None,
            value => Some(value.parse::<usize>().unwrap()),
        };
        let mut game = Game::new(Rules::LISHOGI);
        let mut result = json!({});
        let mut count = None;
        let mut moves = fields.enumerate().peekable();
        while let Some((ply, token)) = moves.next() {
            if ply >= opening {
                let board = encode_board(game.position()).unwrap();
                let size = board.iter().filter(|&&c| c != 0).count();
                if let Some(last) = count {
                    assert!(size <= last && size + 2 >= last);
                }
                count = Some(size);
                let mut record = |key: &str| result[key] = json!([ply, &board[..]]);
                if ply == opening {
                    record("start");
                }
                if ply % 2 == side {
                    if ply == 60 + side {
                        record("60");
                    }
                    if ply == 120 + side {
                        record("120");
                    }
                    if Some(ply) == lead {
                        record("lead");
                    }
                    if size <= 60 && result.get("pieces").is_none() {
                        result["pieces"] = json!([ply, &board[..]]);
                    }
                }
            }
            if moves.peek().is_none() {
                break;
            }
            let mv = usi::parse(game.position(), token).unwrap();
            assert_eq!(game.play(mv).unwrap(), GameStatus::Ongoing);
        }
        println!("{result}");
    }
}
