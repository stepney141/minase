//! Replay the saved games in minase-core, independently of the Python piece tracker.
use minase_core::{MoveGenerator, Position, Rules, notation::usi, rules::parse_rule_set, to_sfen};
use serde_json::Value;
use std::{env, fs, io::BufReader, path::Path};

fn read(path: &Path) -> Value {
    serde_json::from_reader(BufReader::new(fs::File::open(path).unwrap())).unwrap()
}

fn main() {
    for run in env::args().skip(1) {
        let dir = Path::new("data/matches").join(&run);
        let manifest = read(&dir.join("manifest.json"));
        let codes = manifest["canonical_rules"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap())
            .collect::<Vec<_>>()
            .join(",");
        let rules = Rules::from_codes(&parse_rule_set(&codes).unwrap()).unwrap();
        let generator = MoveGenerator::new(rules.moves);
        for number in 1..=200 {
            let pair = read(&dir.join(format!("pairs/{number:020}.json")));
            assert_eq!(pair["pair_number"], number);
            let opening = pair["opening"]["moves"].as_array().unwrap();
            for (g, game) in pair["games"].as_array().unwrap().iter().enumerate() {
                let mut p = Position::initial();
                let turns = game["turns"].as_array().unwrap();
                for (index, text) in opening
                    .iter()
                    .chain(turns.iter().map(|r| &r["response"]["usi"]))
                    .take(156)
                    .enumerate()
                {
                    let mv = usi::parse(&p, text.as_str().unwrap()).unwrap();
                    p.try_make_move(mv, &generator).unwrap();
                    let ply = index + 1;
                    if ply >= 20 && ply % 4 == 0 {
                        println!("{run} {number} {g} {ply} {}", to_sfen(&p));
                    }
                }
            }
        }
    }
}
