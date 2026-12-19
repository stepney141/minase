//! Quantize the saved generation-3 checkpoint again and compare both scores at each ply.
use minase::eval::{features, nnue::Network};
use minase_core::{Game, GameStatus, Rules, notation::usi, rules::parse_rule_set};
use minase_trainer::nnue::layerstack::{Checkpoint, Features, export, forward};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, BufRead},
};

fn capped(values: impl Iterator<Item = f64>) -> [usize; 2] {
    let (mut low, mut high) = (0, 0);
    for v in values {
        assert!(v.is_finite());
        low += usize::from(v <= 0.0);
        high += usize::from(v >= 1.0);
    }
    [low, high]
}

fn main() {
    let args = env::args().collect::<Vec<_>>();
    let checkpoint = Checkpoint::read(&args[1]).unwrap();
    let parameters = &checkpoint.parameters;
    let scale = checkpoint.settings.scale;
    let bytes = export(parameters, scale).unwrap();
    assert!(bytes == fs::read(&args[2]).unwrap(), "network mismatch");
    let network = Network::decode(&bytes).unwrap();
    let rules = Rules::from_codes(&parse_rule_set("L1,L3,P0,P5,P6,R2,E1,E2").unwrap()).unwrap();
    for line in io::stdin().lock().lines() {
        let item: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let mut g = Game::new(rules);
        for m in item["moves"].as_array().unwrap() {
            let mv = usi::parse(g.position(), m.as_str().unwrap()).unwrap();
            assert_eq!(g.play(mv).unwrap(), GameStatus::Ongoing);
        }
        let p = g.position();
        let side = p.side_to_move();
        let score = network.evaluate_for(p, side).unwrap();
        assert_eq!(item["integer"], score);
        let f = forward(parameters, &Features::from_position(p, side)).unwrap();
        let sat = [
            capped(f.a.iter().flatten().copied()),
            capped(f.z[..15].iter().copied()),
            capped(f.z[15..].iter().copied()),
            capped(f.u.iter().copied()),
        ];
        let indices = [side, side.opposite()].map(|c| {
            let mut rows = Vec::new();
            features::active_features_for(c, p, |r| rows.push(r));
            rows
        });
        println!(
            "{}",
            json!({"score":scale.output()*f.output,"integer":score,"sat":sat,"indices":indices,"pieces":p.occupied().popcount()})
        );
    }
}
