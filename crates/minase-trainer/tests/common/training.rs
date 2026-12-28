//! 学習器間で共有する合成記録と成果物の読み込み。
use super::{mnsd, position};
use minase::training::records::Header;
use minase_core::{Color, PieceKind};
use minase_trainer::data::{Outcome, Sample};
use minase_trainer::nn::npz;
use serde_json::Value;
use std::{fs, path::Path};

// PST単独は先獅子と検証専用の銀を持たず、FMを使う2学習器は両方を持つ。
pub fn records(large_evaluation: bool, fm_features: bool) -> Vec<u8> {
    records_for_games(large_evaluation, fm_features, 40)
}

pub fn records_for_games(large_evaluation: bool, fm_features: bool, games: u32) -> Vec<u8> {
    let header = Header::new(
        minase_core::Rules::JCSA,
        "1".repeat(40),
        [2; 32],
        minase::training::records::TeacherKind::AlphaBeta,
        200,
        11,
    )
    .unwrap();
    let mut samples = Vec::new();
    for game in 0..games {
        for ply in 0..3 {
            let side = if ply % 2 == 0 {
                Color::Black
            } else {
                Color::White
            };
            let mut pieces = vec![
                (4, 0, Color::Black, PieceKind::King),
                (7, 11, Color::White, PieceKind::King),
                ((game % 12) as u8, 3, Color::Black, PieceKind::Pawn),
                (((game + 6) % 12) as u8, 8, Color::White, PieceKind::Pawn),
                (((game + 3) % 12) as u8, 6, Color::Black, PieceKind::Rook),
            ];
            if large_evaluation {
                pieces.extend([
                    (0, 2, Color::Black, PieceKind::Pawn),
                    (1, 2, Color::Black, PieceKind::Pawn),
                    (2, 2, Color::Black, PieceKind::Pawn),
                ]);
            }
            if fm_features && minase_trainer::data::is_validation(11, game) {
                pieces.push((2, 5, Color::Black, PieceKind::SilverGeneral));
            }
            let p = position(
                &pieces,
                side,
                (fm_features && game % 2 == 0).then_some((5, 5)),
            );
            samples.push(
                Sample::from_position(
                    &p,
                    if side == Color::Black { 300 } else { -300 },
                    if game % 3 == 0 {
                        Outcome::Draw
                    } else {
                        Outcome::Win
                    },
                    game,
                    ply,
                    minase::training::records::Origin::RandomSelfplay,
                )
                .unwrap(),
            );
        }
    }
    mnsd::independent(header, &samples)
}
pub fn logs(directory: &Path) -> Vec<Value> {
    fs::read_to_string(directory.join("training.jsonl"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}
pub fn document(path: impl AsRef<Path>) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

pub fn saved_run_for_rejection(
    directory: &Path,
    changed_settings: Value,
    artifacts: &[&str],
) -> std::collections::BTreeMap<String, Vec<u8>> {
    fs::create_dir(directory).unwrap();
    let mut before: std::collections::BTreeMap<_, _> = artifacts
        .iter()
        .map(|&name| (name.to_owned(), format!("saved {name}\0").into_bytes()))
        .collect();
    let config = serde_json::json!({
        "settings":changed_settings, "inputs":{}, "preprocessing":{}, "resumes":[]
    });
    before.insert("config.json".into(), serde_json::to_vec(&config).unwrap());
    for (name, bytes) in &before {
        fs::write(directory.join(name), bytes).unwrap();
    }
    before
}

pub fn assert_saved_run_is_unchanged(
    directory: &Path,
    before: &std::collections::BTreeMap<String, Vec<u8>>,
) {
    let after = saved_run_artifact_bytes(directory);
    assert!(
        before.keys().eq(after.keys()),
        "saved run file names changed"
    );
    for (name, bytes) in before {
        assert!(&after[name] == bytes, "saved run file {name} changed");
    }
}

pub fn saved_run_artifact_bytes(directory: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    fs::read_dir(directory)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            (
                entry.file_name().into_string().unwrap(),
                fs::read(entry.path()).unwrap(),
            )
        })
        .collect()
}

pub fn assert_epoch_updates(rows: &[Value], expected: &[[u64; 3]]) {
    assert_eq!(rows.len(), expected.len(), "number of epoch records");
    for (row, &counts) in rows.iter().zip(expected) {
        let actual = ["epoch", "steps", "total_steps"].map(|key| row[key].as_u64());
        assert_eq!(
            actual,
            counts.map(Some),
            "epoch {}, steps, total_steps",
            counts[0]
        );
    }
}

pub fn assert_resumed_losses(a: &Value, b: &Value, epoch: usize, optional: &[&str]) {
    for key in ["epoch", "steps", "total_steps"] {
        assert_eq!(a[key].as_u64().unwrap(), b[key].as_u64().unwrap(), "{key}");
    }
    assert_resumed_float(
        &a["validation_loss"],
        &b["validation_loss"],
        "validation_loss",
    );
    for &key in optional {
        if epoch == 0 {
            assert_eq!(a.get(key), Some(&Value::Null), "{key}");
            assert_eq!(b.get(key), Some(&Value::Null), "{key}");
        } else {
            assert_resumed_float(&a[key], &b[key], key);
        }
    }
}

pub fn assert_resumed_float(a: &Value, b: &Value, key: &str) {
    assert_eq!(
        a.as_f64().unwrap().to_bits(),
        b.as_f64().unwrap().to_bits(),
        "{key}"
    );
}

pub fn assert_resumed_phi(a: &Value, b: &Value) {
    for key in ["mean", "std", "max_absolute"] {
        assert_resumed_float(&a[key], &b[key], key);
    }
    assert_eq!(
        a["samples"].as_u64().unwrap(),
        b["samples"].as_u64().unwrap()
    );
}

// Independent SplitMix64/Fisher–Yates result for seed 1, epoch 1,
// 8 fixture games with three records each and game 4 held out.
pub const TRAINING_ORDER_8_GAMES: [u64; 21] = [
    21, 16, 5, 15, 17, 8, 18, 1, 22, 23, 7, 10, 19, 11, 20, 4, 3, 2, 6, 0, 9,
];
pub fn compare_checkpoints(left: &Path, right: &Path) {
    let normalize = |path| {
        let mut arrays = npz::decode(&fs::read(path).unwrap()).unwrap();
        let meta = arrays.get_mut("meta").unwrap();
        let mut value: Value = serde_json::from_slice(&meta.data).unwrap();
        value["elapsed_seconds"] = serde_json::json!(0.0);
        meta.data = serde_json::to_vec(&value).unwrap();
        meta.shape = vec![meta.data.len()];
        arrays
    };
    assert_eq!(normalize(left), normalize(right));
}
pub fn assert_invalid_argument(mut error: &(dyn std::error::Error + 'static), flag: &str) {
    use minase_trainer::error::{Argument, ContractError};
    loop {
        if let Some(contract) = error.downcast_ref::<ContractError>() {
            let expected = match flag {
                "--epochs" => Argument::Epochs,
                "--patience" => Argument::Patience,
                "--batch" => Argument::Batch,
                "--threads" => Argument::Threads,
                "--lambda-res" => Argument::LambdaRes,
                "--removal-penalty" => Argument::RemovalPenalty,
                "--validation-sample" => Argument::ValidationSample,
                _ => panic!("unexpected argument error for {flag}: {contract}"),
            };
            assert_eq!(*contract, ContractError::InvalidArgument(expected));
            return;
        }
        if let Some(nn) = error.downcast_ref::<minase_trainer::nn::Error>() {
            assert!(
                [
                    "--lr",
                    "--weight-decay",
                    "--pst-lr",
                    "--fm-lr",
                    "--fm-weight-decay"
                ]
                .contains(&flag)
            );
            assert!(matches!(nn, minase_trainer::nn::Error::Invalid(_)));
            return;
        }
        error = error.source().expect("expected a typed validation error");
    }
}

// ZIP32中央ディレクトリを順に読む。名前をペイロードから検索しない。
pub fn npz_names(bytes: &[u8]) -> Vec<String> {
    let end = bytes.len() - 22;
    assert_eq!(&bytes[end..end + 4], b"PK\x05\x06");
    let count = u16::from_le_bytes(bytes[end + 10..end + 12].try_into().unwrap());
    let mut offset = u32::from_le_bytes(bytes[end + 16..end + 20].try_into().unwrap()) as usize;
    let mut names = Vec::new();
    for _ in 0..count {
        assert_eq!(&bytes[offset..offset + 4], b"PK\x01\x02");
        let length = |at| {
            usize::from(u16::from_le_bytes(
                bytes[offset + at..offset + at + 2].try_into().unwrap(),
            ))
        };
        let name = length(28);
        let extra = length(30);
        let comment = length(32);
        names.push(String::from_utf8(bytes[offset + 46..offset + 46 + name].to_vec()).unwrap());
        offset += 46 + name + extra + comment;
    }
    assert_eq!(offset, end);
    names
}
