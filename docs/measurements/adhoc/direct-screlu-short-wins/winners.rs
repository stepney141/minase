//! Find immediate wins for the winning player. Keep the referee's full history.
use minase_core::{Color, Game, GameResult, GameStatus, Rules, notation::usi};
use serde_json::{Value, json};
use std::{env, fs::File, io::BufReader, path::Path};

fn main() {
    for spec in env::args().skip(1) {
        let (name, n) = spec.split_once('=').unwrap();
        let dir = Path::new("data/matches").join(name);
        for pair in 1..=n.parse::<usize>().unwrap() {
            let path = dir.join(format!("pairs/{pair:020}.json"));
            let data: Value =
                serde_json::from_reader(BufReader::new(File::open(path).unwrap())).unwrap();
            assert_eq!(data["pair_number"], pair);
            if data["category"].is_null() {
                continue;
            }
            for (j, game) in data["games"].as_array().unwrap().iter().enumerate() {
                let end = &game["termination"];
                if end["kind"] == "adjudicated_draw" {
                    continue;
                }
                assert_eq!(end["kind"], "adjudicated_win");
                let winner = match end["winner"].as_str().unwrap() {
                    "black" => Color::Black,
                    "white" => Color::White,
                    _ => unreachable!(),
                };
                let mut g = Game::new(Rules::LISHOGI);
                for t in data["opening"]["moves"].as_array().unwrap() {
                    let mv = usi::parse(g.position(), t.as_str().unwrap()).unwrap();
                    assert_eq!(g.play(mv).unwrap(), GameStatus::Ongoing);
                }
                let turns = game["turns"].as_array().unwrap();
                let mut positions = 0;
                let mut tested = 0;
                let mut rows = Vec::new();
                for (i, t) in turns.iter().enumerate() {
                    let mv =
                        usi::parse(g.position(), t["response"]["usi"].as_str().unwrap()).unwrap();
                    let mut chosen = false;
                    if g.position().side_to_move() == winner {
                        assert_eq!(t["side"], end["winner"]);
                        positions += 1;
                        let mut wins = Vec::new();
                        for m in g.legal_moves() {
                            tested += 1;
                            if let GameStatus::Finished(GameResult::Win {
                                winner: side,
                                reason,
                            }) = g.clone().play(m).unwrap()
                            {
                                if side == winner {
                                    wins.push((
                                        usi::text_generated(g.position(), m),
                                        format!("{reason:?}"),
                                    ));
                                    chosen |= m == mv;
                                }
                            }
                        }
                        if !wins.is_empty() {
                            rows.push(json!({"hand":i+1,"choices":wins,"chosen":chosen}));
                        }
                    }
                    let actual = g.play(mv).unwrap();
                    assert_eq!(i + 1 < turns.len(), actual == GameStatus::Ongoing);
                    if i + 1 == turns.len() {
                        assert_eq!(chosen, t["side"] == end["winner"]);
                        assert!(
                            matches!(actual,GameStatus::Finished(GameResult::Win{winner:w,..}) if w==winner)
                        );
                    }
                }
                println!(
                    "{}",
                    json!({"run":name,"pair":pair,"game":j+1,"positions":positions,"tested":tested,"wins":rows})
                );
            }
        }
    }
}
