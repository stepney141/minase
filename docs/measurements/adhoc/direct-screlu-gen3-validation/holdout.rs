//! Score a fixed subset of the held-out games using both representations of each checkpoint.
use minase::{
    eval::nnue::Network,
    training::records::{Exclusion, Reader, Value},
};
use minase_core::Rules;
use minase_trainer::{
    data::{hash64, is_validation},
    nnue::layerstack::{Checkpoint, Features, export, forward},
};
use std::{
    env, fs,
    io::{self, BufRead, BufReader, Write},
};

fn main() {
    let args = env::args().skip(1).collect::<Vec<_>>();
    assert!(!args.is_empty() && args.len().is_multiple_of(2));
    let weights = args
        .chunks_exact(2)
        .map(|pair| {
            let state = Checkpoint::read(&pair[0]).unwrap();
            let scale = state.settings.scale;
            assert_eq!(scale.teacher(), 733.1159421542734);
            assert_eq!(scale.divisor(), 11);
            let params = state.parameters;
            let bytes = export(&params, scale).unwrap();
            assert!(bytes == fs::read(&pair[1]).unwrap());
            (params, scale, Network::decode(&bytes).unwrap())
        })
        .collect::<Vec<_>>();
    let mut out = io::BufWriter::new(io::stdout().lock());
    let mut index = 0_u32;
    let mut all = 0_u64;
    for (book, path) in io::stdin().lock().lines().enumerate() {
        let mut r = Reader::new(BufReader::new(fs::File::open(path.unwrap()).unwrap())).unwrap();
        assert_eq!(r.header().rules(), Rules::LISHOGI);
        let seed = r.header().seed();
        let start = index;
        let mut picked = 0;
        let mut count = 0;
        let mut games = 0;
        while let Some(game) = r.read_game().unwrap() {
            let record = game.record();
            let id = record.game_number();
            games += 1;
            let valid = is_validation(seed, id);
            let begin = all;
            for (i, (entry, p)) in record.entries().iter().zip(game.positions()).enumerate() {
                if entry.exclusion() != Exclusion::None {
                    continue;
                }
                let Value::AlphaBeta(cp) = entry.value() else {
                    continue;
                };
                all += 1;
                if !valid {
                    continue;
                }
                let ordinal = index;
                index = index.checked_add(1).unwrap();
                if !hash64(0x7331_1594_2154_2734, ordinal).is_multiple_of(128) {
                    continue;
                }
                picked += 1;
                write!(out, "{ordinal}\t{book}\t{id}\t{i}\t{cp}").unwrap();
                let side = p.side_to_move();
                let f = Features::from_position(p, side);
                for (params, scale, net) in &weights {
                    let exact = forward(params, &f).unwrap().output * scale.output();
                    let integer = net.evaluate_for(p, side).unwrap();
                    assert!(exact.is_finite());
                    write!(out, "\t{exact}\t{integer}").unwrap();
                }
                writeln!(out).unwrap();
            }
            if valid {
                count += 1;
                eprintln!("game\t{book}\t{id}\t{begin}\t{}", all - begin);
            }
        }
        assert_eq!(games, r.header().game_count());
        out.flush().unwrap();
        eprintln!(
            "book\t{book}\t{seed}\t{count}\t{}\t{picked}\t{all}\t{games}",
            index - start
        );
    }
    assert!(index > 0);
}
