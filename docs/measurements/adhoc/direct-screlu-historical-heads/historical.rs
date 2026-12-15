//! Score each audited turn with the four output heads used in October.
use minase::eval::nnue::{
    self, Network,
    feature_set::P,
    head::{DirectScrelu, DirectScreluPhase2, Head, ScreluHidden16, ScreluHidden16Phase2},
};
use minase_core::{Game, GameStatus, Rules, notation::usi, rules::parse_rule_set};
use serde_json::Value;
use std::{env, fs, path::Path};

fn read<H: Head>(root: &Path, kind: &str) -> Network<P, H> {
    let weights = fs::read(root.join(kind).join("nnue.bin")).unwrap();
    Network::decode(&weights).unwrap()
}

fn main() {
    let args = env::args().collect::<Vec<_>>();
    let root = Path::new(&args[1]);
    let d0 = read::<DirectScrelu>(root, "d0b");
    let d2 = read::<DirectScreluPhase2>(root, "d2");
    let s1 = read::<ScreluHidden16>(root, "s1");
    let s2 = read::<ScreluHidden16Phase2>(root, "s2");
    let cases: Vec<Value> = serde_json::from_slice(&fs::read(&args[2]).unwrap()).unwrap();
    assert_eq!(cases.len(), 12127);
    let rules = Rules::from_codes(&parse_rule_set("L1,L3,P0,P5,P6,R2,E1,E2").unwrap()).unwrap();
    for item in cases {
        let mut g = Game::new(rules);
        for m in item["moves"].as_array().unwrap() {
            let mv = usi::parse(g.position(), m.as_str().unwrap()).unwrap();
            assert_eq!(g.play(mv).unwrap(), GameStatus::Ongoing);
        }
        let pos = g.position();
        println!(
            "{} {} {} {}",
            nnue::evaluate(&d0, pos),
            nnue::evaluate(&d2, pos),
            nnue::evaluate(&s1, pos),
            nnue::evaluate(&s2, pos)
        );
    }
}
