//! Re-evaluate the moves in diag nnue-moves before and after quantization.
use minase::{eval::nnue::Network, training::records::Reader};
use minase_core::{Game, MoveGenerator, Position, Rules, notation::usi, rules::parse_rule_set};
use minase_trainer::nnue::layerstack::{Checkpoint, Features, export, forward};
use std::{
    collections::BTreeSet,
    env, fs,
    io::{self, BufReader, Write},
};

fn main() {
    let args = env::args().collect::<Vec<_>>();
    assert_eq!(args.len(), 4);
    let state = Checkpoint::read(&args[1]).unwrap();
    let params = &state.parameters;
    let scale = state.settings.scale;
    let bytes = export(params, scale).unwrap();
    assert!(bytes == fs::read(&args[2]).unwrap());
    let net = Network::decode(&bytes).unwrap();
    let mut reader = Reader::new(BufReader::new(fs::File::open(&args[3]).unwrap())).unwrap();
    let rules = Rules::from_codes(&parse_rule_set(reader.header().rule_set()).unwrap()).unwrap();
    assert_eq!(rules, Rules::LISHOGI);
    assert_eq!(reader.header().game_count(), 967);
    let moves = MoveGenerator::new(rules.moves);
    let evaluate = |p: &Position| {
        let side = p.side_to_move();
        let int = net.evaluate_for(p, side).unwrap();
        let exact = forward(params, &Features::from_position(p, side))
            .unwrap()
            .output
            * scale.output();
        assert!(exact.is_finite());
        (int, exact)
    };
    let mut out = io::BufWriter::new(io::stdout().lock());
    let mut n = 0;
    for i in 0..967 {
        let record = reader.read_game().unwrap().unwrap();
        let game = Game::from_position(rules, record.positions()[0].clone());
        let p = game.position();
        let (a, u) = evaluate(p);
        let mut seen = BTreeSet::new();
        for mv in game.legal_moves() {
            let key = usi::text(p, mv, &moves).unwrap();
            let mut next = game.clone();
            next.play(mv).unwrap();
            assert!(next.result().is_none());
            let q = next.position();
            assert_eq!(q.side_to_move(), p.side_to_move().opposite());
            let simple =
                u8::from(!mv.promote && p.occupied().popcount() == q.occupied().popcount());
            let (b, v) = evaluate(q);
            writeln!(out, "{i}\t{key}\t{simple}\t{a}\t{u}\t{b}\t{v}").unwrap();
            assert!(seen.insert(key));
        }
        assert!(!seen.is_empty());
        n += seen.len();
    }
    assert_eq!(n, 85757);
    assert!(reader.read_game().unwrap().is_none());
    out.flush().unwrap();
}
