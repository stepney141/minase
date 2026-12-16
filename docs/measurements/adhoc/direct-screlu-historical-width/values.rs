//! Read both widths with the same November revision.
use minase::eval::nnue::{self, Nnue};
use minase_core::{Game, GameStatus, Rules, notation::usi, rules::parse_rule_set};
use serde_json::Value;
use std::{env, fs, path::Path};

fn main() {
    let args = env::args().collect::<Vec<_>>();
    let root = Path::new(&args[1]);
    let net =
        |dir: &str| Nnue::decode(&fs::read(root.join(dir).join("nnue.bin")).unwrap()).unwrap();
    let narrow = net("train-width128");
    let wide = net("volume/full/train");
    assert_eq!((narrow.width(), wide.width()), (128, 256));
    let cases: Vec<Value> = serde_json::from_slice(&fs::read(&args[2]).unwrap()).unwrap();
    assert_eq!(cases.len(), 12127);
    let rules = Rules::from_codes(&parse_rule_set("L1,L3,P0,P5,P6,R2,E1,E2").unwrap()).unwrap();
    for item in cases {
        let mut g = Game::new(rules);
        for m in item["moves"].as_array().unwrap() {
            let mv = usi::parse(g.position(), m.as_str().unwrap()).unwrap();
            assert_eq!(g.play(mv).unwrap(), GameStatus::Ongoing);
        }
        let p = g.position();
        println!(
            "{} {}",
            nnue::evaluate(&narrow, p),
            nnue::evaluate(&wide, p)
        );
    }
}
