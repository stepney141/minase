//! Compare the same positions in floating-point training and integer engine arithmetic.
use minase::eval::nnue::Network;
use minase_core::{Game, GameStatus, Rules, notation::usi, rules::parse_rule_set};
use minase_trainer::nnue::layerstack::{Checkpoint, Features, export, forward};
use std::{
    env, fs,
    io::{self, BufRead, Write},
};

fn clipped(xs: impl Iterator<Item = f64>) -> [usize; 2] {
    let mut result = [0, 0];
    for x in xs {
        assert!(x.is_finite());
        result[0] += usize::from(x <= 0.0);
        result[1] += usize::from(x >= 1.0);
    }
    result
}

fn main() {
    let args = env::args().collect::<Vec<_>>();
    assert_eq!(args.len(), 3);
    let state = Checkpoint::read(&args[1]).unwrap();
    let params = &state.parameters;
    let scale = state.settings.scale;
    let bytes = export(params, scale).unwrap();
    assert!(bytes == fs::read(&args[2]).unwrap());
    let network = Network::decode(&bytes).unwrap();
    let rules = Rules::from_codes(&parse_rule_set("L1,L3,P0,P5,P6,R2,E1,E2").unwrap()).unwrap();
    let mut out = io::BufWriter::new(io::stdout().lock());
    for line in io::stdin().lock().lines() {
        let mut game = Game::new(rules);
        for token in line.unwrap().split_whitespace() {
            let mv = usi::parse(game.position(), token).unwrap();
            assert_eq!(game.play(mv).unwrap(), GameStatus::Ongoing);
        }
        let p = game.position();
        let side = p.side_to_move();
        let score = network.evaluate_for(p, side).unwrap();
        let f = forward(params, &Features::from_position(p, side)).unwrap();
        let factor = scale.output();
        let linear = (f.psqt[0] - f.psqt[1]) * 0.5 * factor;
        let non_linear = f.n * factor;
        let exact = f.output * factor;
        assert!((linear + non_linear - exact).abs() < 0.01);
        write!(out, "{score} {exact} {linear} {non_linear}").unwrap();
        for [low, high] in [
            clipped(f.a.iter().flatten().copied()),
            clipped(f.z[..15].iter().copied()),
            clipped(f.z[15..].iter().copied()),
            clipped(f.u.iter().copied()),
        ] {
            write!(out, " {low} {high}").unwrap();
        }
        writeln!(out).unwrap();
    }
    out.flush().unwrap();
}
