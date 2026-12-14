//! Check all escapes for the losing side at the last decision, including adjudications.
use minase_core::{Color, Game, GameResult, GameStatus, MoveGenerator, Rules, notation::usi};
use serde_json::{Value, json};
use std::{env, fs::File, io::BufReader, path::Path};
fn read(path: &Path) -> Value {
    serde_json::from_reader(BufReader::new(File::open(path).unwrap())).unwrap()
}

fn survives(
    g: &Game,
    defending: Color,
    remaining: u32,
    visited: &mut u64,
    generator: &MoveGenerator,
) -> bool {
    *visited += 1;
    match g.status() {
        GameStatus::Finished(GameResult::Win { winner, .. }) => return winner == defending,
        GameStatus::Finished(GameResult::Draw { .. }) => return true,
        GameStatus::Ongoing => {}
    }
    if remaining == 0 {
        return true;
    }
    let defense = g.position().side_to_move() == defending;
    let mut moves = g.legal_moves();
    assert!(!moves.is_empty());
    // Order the same legal replies without changing the result of the referee.
    let p = g.position();
    let mine = p.royal_pieces(p.side_to_move());
    let theirs = p.royal_pieces(p.side_to_move().opposite());
    let checked = p.is_in_check(generator);
    moves.sort_by_cached_key(|&m| {
        let captures = p.captured_squares(m);
        let takes_royal = captures.iter().flatten().any(|&sq| theirs.contains(sq));
        let evasion = checked && mine.contains(m.from);
        let check = (remaining > 1 || g.rules() == Rules::JCSA) && p.gives_check(generator, m);
        (!takes_royal, !evasion, !check, captures[0].is_none())
    });
    for m in moves {
        let mut g1 = g.clone();
        g1.play(m).unwrap();
        if survives(&g1, defending, remaining - 1, visited, generator) == defense {
            return defense;
        }
    }
    !defense
}

fn main() {
    let summary = read(Path::new(&env::args().nth(1).unwrap()));
    for example in summary["examples"].as_array().unwrap() {
        if example["escape"].is_null() {
            continue;
        }
        let name = example["run"].as_str().unwrap();
        let pair = example["pair"].as_u64().unwrap();
        let j = example["game"].as_u64().unwrap() as usize;
        let hand = example["hand"].as_u64().unwrap() as usize;
        let data = read(
            &Path::new("data/matches")
                .join(name)
                .join(format!("pairs/{pair:020}.json")),
        );
        let game = &data["games"][j - 1];
        let moves = game["turns"].as_array().unwrap();
        assert!(hand == moves.len() || hand + 1 == moves.len());
        assert_eq!(game["termination"]["kind"], "adjudicated_win");
        assert_ne!(game["termination"]["winner"], moves[hand - 1]["side"]);
        let mut g = Game::new(Rules::LISHOGI);
        for step in data["opening"]["moves"]
            .as_array()
            .unwrap()
            .iter()
            .chain(moves[..hand - 1].iter().map(|t| &t["response"]["usi"]))
        {
            let m = usi::parse(g.position(), step.as_str().unwrap()).unwrap();
            assert_eq!(g.play(m).unwrap(), GameStatus::Ongoing);
        }
        let side = g.position().side_to_move();
        let generator = MoveGenerator::new(g.rules().moves);
        let mut safe2 = vec![];
        let mut safe4 = vec![];
        let mut safe6 = vec![];
        let mut visited = 0;
        for m in g.legal_moves() {
            let mut child = g.clone();
            child.play(m).unwrap();
            if survives(&child, side, 1, &mut visited, &generator) {
                let s = usi::text_generated(g.position(), m);
                safe2.push(s.clone());
                if survives(&child, side, 3, &mut visited, &generator) {
                    safe4.push(s.clone());
                    if survives(&child, side, 5, &mut visited, &generator) {
                        safe6.push(s);
                    }
                }
            }
        }
        assert!(safe2.iter().any(|m| m == &example["escape"]));
        assert!(!safe2.iter().any(|m| m == &example["actual"]));
        println!(
            "{}",
            json!({"run":name,"pair":pair,"game":j,"hand":hand,
                             "avoid_two":safe2,"avoid_four":safe4,"avoid_six":safe6,"visited":visited})
        );
    }
}
