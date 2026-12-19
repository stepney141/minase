//! Recompute squared errors on the original validation games without training.
use minase::eval::nnue::Network;
use minase_core::{Game, GameStatus, Rules, notation::usi, rules::parse_rule_set};
use minase_trainer::{
    data::{Dataset, build_targets_from_arrays},
    nnue::layerstack::{Checkpoint, Features, Parameters, Scale, export, forward, loss},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{env, fs, io::BufRead, num::NonZeroUsize, path::PathBuf};

const TEACHER: f64 = 733.1159421542734;
const BATCH: usize = 16384;

struct Model {
    key: String,
    parameters: Parameters,
    scale: Scale,
    network: Network,
}

impl Model {
    fn read(entry: &Value) -> Self {
        let state = Checkpoint::read(entry["checkpoint"].as_str().unwrap()).unwrap();
        let scale = state.settings.scale;
        assert_eq!(scale, Scale::new(TEACHER).unwrap());
        assert_eq!(state.settings.lambda, 1.0);
        let bytes = export(&state.parameters, scale).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), entry["sha256"]);
        assert!(bytes == fs::read(entry["network"].as_str().unwrap()).unwrap());
        let network = Network::decode(&bytes).unwrap();
        Self {
            key: entry["key"].as_str().unwrap().to_owned(),
            parameters: state.parameters,
            scale,
            network,
        }
    }
}

fn evaluate(d: &Dataset, indices: &[u64], models: &[Model]) -> Value {
    let n = indices.len();
    let mut sums = vec![[0.0; 2]; models.len()];
    for batch in indices.chunks(BATCH) {
        let mut features = Vec::new();
        let mut positions = Vec::new();
        let mut scores = Vec::new();
        let mut results = Vec::new();
        for &index in batch {
            let sample = d.record(index).unwrap();
            let position = sample.to_position().unwrap();
            let side = sample.side_to_move();
            assert_eq!(position.side_to_move(), side);
            features.push(Features::from_position(&position, side));
            positions.push(position);
            let score = d.teacher_score(index).unwrap();
            assert_eq!(score, f32::from(sample.score()));
            scores.push(score);
            results.push(sample.outcome() as u8);
        }
        let targets =
            build_targets_from_arrays(&scores, &vec![0; batch.len()], &results, &[TEACHER], &[1.0])
                .unwrap();
        for (model, sums) in models.iter().zip(&mut sums) {
            sums[0] += loss(&model.parameters, model.scale, &features, &targets).unwrap()
                * batch.len() as f64;
            for (p, target) in positions.iter().zip(&targets) {
                let cp = model.network.evaluate_for(p, p.side_to_move()).unwrap();
                let probability = 1.0 / (1.0 + (-f64::from(cp) / TEACHER).exp());
                sums[1] += (probability - f64::from(*target)).powi(2);
            }
        }
    }
    json!({"count":n, "squared_error":sums})
}

fn scores(game: &Game, models: &[Model]) -> Vec<(f64, i32, usize, usize, usize, usize)> {
    let position = game.position();
    let side = position.side_to_move();
    let features = Features::from_position(position, side);
    models
        .iter()
        .map(|m| {
            let f = forward(&m.parameters, &features).unwrap();
            let real = m.scale.output() * f.output;
            let caps = |row: &[f64]| row.iter().filter(|&&v| v >= 1.0).count();
            let integer = m.network.evaluate_for(position, side).unwrap();
            assert!(real.is_finite());
            (
                real,
                integer,
                caps(&f.a[0]) + caps(&f.a[1]),
                caps(&f.z[..15]),
                caps(&f.z[15..]),
                caps(&f.u),
            )
        })
        .collect()
}

fn compare_moves(models: &[Model]) {
    let rules = Rules::from_codes(&parse_rule_set("L1,L3,P0,P5,P6,R2,E1,E2").unwrap()).unwrap();
    for line in std::io::stdin().lock().lines() {
        let (i, moves, choices): (usize, Vec<String>, Vec<String>) =
            serde_json::from_str(&line.unwrap()).unwrap();
        let mut game = Game::new(rules);
        for name in moves {
            let mv = usi::parse(game.position(), &name).unwrap();
            assert_eq!(game.play(mv).unwrap(), GameStatus::Ongoing);
        }
        let mut children = Vec::new();
        for name in choices {
            let mut after = game.clone();
            let mv = usi::parse(after.position(), &name).unwrap();
            let status = after.play(mv).unwrap();
            children.push((status == GameStatus::Ongoing).then(|| scores(&after, models)));
        }
        println!("{}", json!([i, scores(&game, models), children]));
    }
}

fn main() {
    let [_, kind, path]: [_; 3] = env::args().collect::<Vec<_>>().try_into().unwrap();
    let spec: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let models = spec["models"]
        .as_array()
        .unwrap()
        .iter()
        .map(Model::read)
        .collect::<Vec<_>>();
    println!(
        "{}",
        json!({"keys":models.iter().map(|m| &m.key).collect::<Vec<_>>()})
    );
    match kind.as_str() {
        "positions" => return compare_moves(&models),
        "validation" => {}
        _ => panic!("mode must be positions or validation"),
    }
    let mut training = Sha256::new();
    let mut validation = Sha256::new();
    let mut offset = 0;
    for file in spec["files"].as_array().unwrap() {
        let path = PathBuf::from(file["path"].as_str().unwrap());
        let sha = format!("{:x}", Sha256::digest(fs::read(&path).unwrap()));
        assert_eq!(sha, file["sha256"]);
        let data = Dataset::open(&[path], None, NonZeroUsize::MIN).unwrap();
        let mut ranges = [vec![], vec![], vec![]];
        for &idx in data.training_indices() {
            training.update((idx + offset).to_le_bytes());
        }
        for &idx in data.validation_indices() {
            validation.update((idx + offset).to_le_bytes());
            let score = data.teacher_score(idx).unwrap().abs();
            let group = if score < 1500.0 {
                0
            } else if score < 3000.0 {
                1
            } else {
                2
            };
            ranges[group].push(idx);
        }
        let counts = [
            data.training_indices().len(),
            data.validation_indices().len(),
        ];
        assert_eq!(data.record_count(), (counts[0] + counts[1]) as u64);
        offset += data.record_count();
        let stats = ranges.map(|indices| evaluate(&data, &indices, &models));
        println!("{}", json!({"sha256":sha,"counts":counts,"groups":stats}));
    }
    println!(
        "{}",
        json!({
            "training_indices_sha256":format!("{:x}",training.finalize()),
            "validation_indices_sha256":format!("{:x}",validation.finalize())
        })
    );
}
