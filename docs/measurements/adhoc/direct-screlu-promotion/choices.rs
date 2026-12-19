//! Evaluate both legal continuations of moves with optional promotion.
use minase::eval::{features::piece_state, nnue::Network};
use minase_core::{Color, Game, GameStatus, Move, Rules, notation::usi};
use serde_json::{Value, json};
use std::{env, fs, path::Path};

fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn color(c: Color) -> &'static str {
    if c == Color::Black { "black" } else { "white" }
}

fn after(game: &Game, mv: Move, nets: &[Network; 2]) -> Value {
    let mut next = game.clone();
    let status = next.play(mv).unwrap();
    let position = next.position();
    let piece = position.piece_at(mv.to).unwrap();
    assert_eq!(piece.color().unwrap(), game.position().side_to_move());
    if status != GameStatus::Ongoing {
        return json!({"terminal":format!("{status:?}")});
    }
    // Use negamax from the new side to move, as in a one-ply search with no quiescence.
    let value = nets.each_ref().map(|n| -n.evaluate(position).unwrap());
    json!({"state":piece_state(piece),"value":value,"count":position.occupied().popcount()})
}

fn replay(opening: &[Value], record: &Value, nets: &[Network; 2]) -> Value {
    let mut game = Game::new(Rules::LISHOGI);
    for item in opening {
        let mv = usi::parse(game.position(), item.as_str().unwrap()).unwrap();
        assert_eq!(game.play(mv).unwrap(), GameStatus::Ongoing);
    }
    let turns = record["turns"].as_array().unwrap();
    let mut choices = Vec::new();
    for (i, t) in turns.iter().enumerate() {
        let pos = game.position();
        let side = color(pos.side_to_move());
        assert_eq!(side, t["side"]);
        let text = t["response"]["usi"].as_str().unwrap();
        let mv = usi::parse(pos, text).unwrap();
        let alternate = Move {
            promote: !mv.promote,
            ..mv
        };
        if game.legal_moves().contains(&alternate) {
            let piece = pos.piece_at(mv.from).unwrap();
            assert!(!piece.is_promoted());
            assert_eq!(mv.mid, None);
            let stay = after(
                &game,
                Move {
                    promote: false,
                    ..mv
                },
                nets,
            );
            let promote = after(
                &game,
                Move {
                    promote: true,
                    ..mv
                },
                nets,
            );
            let taken = turns.get(i + 1).map(|reply| {
                let mut after_actual = game.clone();
                assert_eq!(after_actual.play(mv).unwrap(), GameStatus::Ongoing);
                let next = usi::parse(
                    after_actual.position(),
                    reply["response"]["usi"].as_str().unwrap(),
                )
                .unwrap();
                next.to == mv.to || next.mid == Some(mv.to)
            });
            choices.push(
                json!({"hand":i+1,"side":side,"candidate":side==record["candidate_color"],
                "kind":format!("{:?}",piece.kind().unwrap()),"state":piece_state(piece),"move":text,
                "promoted":mv.promote,"taken":taken,"capture":pos.piece_at(mv.to).is_some(),
                "evaluation":t["evaluation"],"stay":stay,"promote":promote}),
            );
        }
        let status = game.play(mv).unwrap();
        assert_eq!(status == GameStatus::Ongoing, i + 1 < turns.len());
    }
    json!({"candidate":record["candidate_color"],"result":record["termination"],
           "turns":turns.len(),"choices":choices})
}

fn main() {
    let mut args = env::args().skip(1);
    let nets = [0, 1].map(|_| Network::decode(&fs::read(args.next().unwrap()).unwrap()).unwrap());
    for name in args {
        let folder = Path::new("data/matches").join(&name);
        let manifest = read(&folder.join("manifest.json"));
        assert_eq!(
            manifest["canonical_rules"],
            json!(["L1", "L2", "P0", "P3", "R1", "E1", "E3"])
        );
        for index in 1..=200 {
            let pair = read(&folder.join(format!("pairs/{index:020}.json")));
            assert_eq!(pair["pair_number"], index);
            let games = pair["games"].as_array().unwrap();
            assert_eq!(games.len(), 2);
            if pair["category"].is_null() {
                continue;
            }
            for (j, g) in games.iter().enumerate() {
                let mut info = replay(pair["opening"]["moves"].as_array().unwrap(), g, &nets);
                info["pair"] = json!(index);
                info["game"] = json!(j + 1);
                info["name"] = json!(name);
                println!("{info}");
            }
        }
    }
}
