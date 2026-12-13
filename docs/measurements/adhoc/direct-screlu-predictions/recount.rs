//! Recount valid pairs with the runner's own legality and game-end checks.
use minase::harness::{PairRecord, PonderCounts, count_ponder_game};
use minase_core::{Game, Rules, notation::usi};
use serde_json::Value;
use std::{env, fs, path::Path};

fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn main() {
    for dir in env::args().skip(1) {
        let root = Path::new(&dir);
        let manifest = read(&root.join("manifest.json"));
        let state = read(&root.join("summary.json"));
        assert_eq!(state["invocation_active"], false);
        assert_eq!(state["interrupted"], false);
        assert_eq!(manifest["rules_source"], "lishogi");
        assert_eq!(manifest["max_ply"], 4096);
        let mut counts = [PonderCounts::default(), PonderCounts::default()];
        let pairs = root.join("pairs");
        // A sequential test can leave files beyond the pair on which it stopped.
        let log = fs::read_to_string(root.with_extension("log")).unwrap();
        let n: usize = log
            .lines()
            .rfind(|s| s.starts_with("summary: "))
            .unwrap()
            .split_whitespace()
            .find_map(|x| x.strip_prefix("pairs="))
            .unwrap()
            .parse()
            .unwrap();
        let mut valid = 0;
        for i in 1..=n {
            let p = fs::read(pairs.join(format!("{i:020}.json"))).unwrap();
            let pair: PairRecord = serde_json::from_slice(&p).unwrap();
            assert_eq!(pair.pair_number, i as u64);
            if pair.category.is_none() {
                continue;
            }
            valid += 1;
            let mut opening = Game::new(Rules::LISHOGI);
            for text in &pair.opening.moves {
                let mv = usi::parse(opening.position(), text).unwrap();
                opening.play(mv).unwrap();
            }
            for game in &pair.games {
                count_ponder_game(game, opening.clone(), true, 4096, &mut counts).unwrap();
            }
        }
        for (side, c) in counts.iter().enumerate() {
            println!(
                "{dir} {n} {valid} {side} {} {} {} {} {}",
                c.moves, c.predictions, c.illegal_predictions, c.starts, c.hits
            );
        }
    }
}
