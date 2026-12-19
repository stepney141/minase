//! Write validation labels, board covariates and predictions in validation-index order.
#[allow(dead_code)]
mod handcrafted;
use minase::eval::nnue::Network;
use minase_core::{Color, PieceKind, Position};
use minase_trainer::{
    data::Dataset,
    nnue::layerstack::{Checkpoint, Features, Scale, export, predictor},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{BufWriter, Write},
    num::NonZeroUsize,
    path::PathBuf,
};

const TEACHER: f64 = 733.1159421542734;

fn features(p: &Position, side: Color) -> (i32, u8, u8, u8) {
    let royal = |sq| {
        matches!(
            p.piece_at(sq).unwrap().kind().unwrap(),
            PieceKind::King | PieceKind::CrownPrince
        )
    };
    let enemy = p
        .pieces_of(side.opposite())
        .into_iter()
        .filter(|&sq| royal(sq))
        .collect::<Vec<_>>();
    assert!((1..=2).contains(&enemy.len()));
    let (mut value, mut near, mut kings) = (0, 0, 0);
    for sq in p.pieces_of(side) {
        if royal(sq) {
            kings += 1;
            continue;
        }
        value += handcrafted::piece_value(p.piece_at(sq).unwrap().kind().unwrap());
        if enemy
            .iter()
            .any(|t| sq.file().abs_diff(t.file()) <= 3 && sq.rank().abs_diff(t.rank()) <= 3)
        {
            near += 1;
        }
    }
    (
        value,
        near,
        kings,
        p.pieces_of(side).popcount().try_into().unwrap(),
    )
}

fn load(path: &str) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn main() {
    let [_, jobs, weights, folder, first, end]: [_; 6] =
        env::args().collect::<Vec<_>>().try_into().unwrap();
    let labels = load(&jobs);
    let spec = load(&weights);
    let files = labels["files"].as_array().unwrap();
    let models = spec["models"].as_array().unwrap();
    let start = first.parse::<usize>().unwrap();
    let end = end.parse::<usize>().unwrap();
    assert!(start < end && end <= files.len());
    let states = models
        .iter()
        .map(|m| Checkpoint::read(m["checkpoint"].as_str().unwrap()).unwrap())
        .collect::<Vec<_>>();
    let predictors = states
        .iter()
        .zip(models)
        .map(|(state, model)| {
            let scale = state.settings.scale;
            assert_eq!(scale, Scale::new(TEACHER).unwrap());
            assert_eq!(state.settings.lambda, 1.0);
            let bytes = export(&state.parameters, scale).unwrap();
            assert_eq!(format!("{:x}", Sha256::digest(&bytes)), model["sha256"]);
            let network = Network::decode(&bytes).unwrap();
            (
                scale.output(),
                predictor(&state.parameters).unwrap(),
                network,
            )
        })
        .collect::<Vec<_>>();
    for (num, file) in files.iter().enumerate().take(end).skip(start) {
        let path = PathBuf::from(file["path"].as_str().unwrap());
        let digest = format!("{:x}", Sha256::digest(fs::read(&path).unwrap()));
        assert_eq!(digest, file["sha256"]);
        let data = Dataset::open(&[path], None, NonZeroUsize::MIN).unwrap();
        let dest = PathBuf::from(&folder).join(format!("{num}.bin"));
        let mut out = BufWriter::new(fs::File::create_new(&dest).unwrap());
        for &index in data.validation_indices() {
            let sample = data.record(index).unwrap();
            let p = sample.to_position().unwrap();
            let side = sample.side_to_move();
            assert_eq!(side, p.side_to_move());
            let score = sample.score();
            assert_eq!(f32::from(score), data.teacher_score(index).unwrap());
            assert!(score.unsigned_abs() < 29000);
            let (a, own, royal, n) = features(&p, side);
            let (b, other, opposing, m) = features(&p, side.opposite());
            out.write_all(&index.to_le_bytes()).unwrap();
            out.write_all(&sample.game_number().to_le_bytes()).unwrap();
            out.write_all(&sample.ply().to_le_bytes()).unwrap();
            out.write_all(&score.to_le_bytes()).unwrap();
            out.write_all(&(a - b).to_le_bytes()).unwrap();
            out.write_all(&[
                own,
                other,
                royal,
                opposing,
                n,
                m,
                (side == Color::White) as u8,
                sample.outcome() as u8,
            ])
            .unwrap();
            let f = Features::from_position(&p, side);
            for (scale, eval, network) in &predictors {
                let real = scale * eval(&f);
                assert!(real.is_finite());
                let cp = network.evaluate_for(&p, side).unwrap();
                out.write_all(&real.to_le_bytes()).unwrap();
                out.write_all(&cp.to_le_bytes()).unwrap();
            }
        }
        out.flush().unwrap();
        println!(
            "{}",
            json!({"index":num,"source":digest,"validation":data.validation_indices().len(),"records":data.record_count()})
        );
    }
}
