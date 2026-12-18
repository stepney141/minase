//! 分割ごとに同じ勝敗比を作る。基点が評価する角行と、回帰で学ぶ龍馬の位置を独立に変える。
use super::super::{Split, assignment};
use super::{encode, entry};
use crate::nnue::fit_correction::{Args, Error, checksum, run};
use crate::test_support::TempDir;
use minase::eval::{
    features::{FEATURE_COUNT, feature_index, mirror_feature},
    nnue::{
        LayerStackNetwork, Network,
        test_util::{fixed_direct, layer_stack_parameters},
    },
};
use minase::training::records::{Exclusion, GameRecord, Origin, Outcome, Value};
use minase_core::{
    Color, PieceCode, PieceKind, Position,
    test_util::{position, sq},
};
use std::fs;

fn board(side: Color, high: bool, advanced: bool) -> Position {
    let rank = |r| if side == Color::Black { r } else { 11 - r };
    let mut pieces = vec![
        (sq(5, 0), Color::Black, PieceKind::King),
        (sq(5, 11), Color::White, PieceKind::King),
        (
            sq(9, rank(if high { 3 } else { 2 })),
            side,
            PieceKind::Bishop,
        ),
        (
            sq(10, rank(if advanced { 4 } else { 0 })),
            side,
            PieceKind::DragonHorse,
        ),
    ];
    pieces.extend((0..7).map(|file| (sq(file, rank(1)), side, PieceKind::Pawn)));
    position(side, &pieces)
}

// 11枚なら補間の分子は9。角行の配置に応じて評価を±270点ずらす。
fn base(direct: bool) -> Network {
    let mut p = layer_stack_parameters();
    let units = if direct { 80 } else { p.fv_scale };
    let mut d = [0; FEATURE_COUNT];
    let piece = PieceCode::new(Color::Black, PieceKind::Bishop).unwrap();
    for (rank, value) in [(2, -270), (3, 270)] {
        for (side, sign) in [(Color::Black, 1), (Color::White, -1)] {
            let i = feature_index(side, piece, sq(9, rank));
            d[i] = sign * value * units;
            d[mirror_feature(i)] = d[i];
        }
    }
    if direct {
        Network::Direct(fixed_direct().with_midgame_deltas(&d).unwrap())
    } else {
        p.psqt_weights.fill(0);
        p.output_bias = 0;
        p.output_weights.fill(0);
        Network::LayerStack(
            LayerStackNetwork::new(p)
                .unwrap()
                .with_psqt_deltas(&d)
                .unwrap(),
        )
    }
}

fn teacher() -> Vec<u8> {
    let mut games = Vec::new();
    let mut number = 0;
    for split in [Split::Training, Split::Selection, Split::Decision] {
        for side in Color::ALL {
            for ply in (60..160).step_by(20) {
                // 角行の位置だけでは勝ちは8局中2局または6局。
                // どちらの群でも龍馬を前に出せば、後ろに置いたときより2勝多い。
                for (high, advanced, wins) in [
                    (false, false, 1),
                    (false, true, 3),
                    (true, false, 5),
                    (true, true, 7),
                ] {
                    for i in 0..8 {
                        number += 1;
                        while assignment(1, 7_100_000, number).0 != split {
                            number += 1;
                        }
                        let result = Outcome::EvaluationAdjudication {
                            winner: if i < wins { side } else { side.opposite() },
                        };
                        games.push(
                            GameRecord::new(
                                number,
                                Origin::RandomSelfplay,
                                result,
                                ply,
                                board(side, high, advanced),
                                vec![entry(Value::AlphaBeta(0), Exclusion::None)],
                            )
                            .unwrap(),
                        );
                    }
                }
            }
        }
    }
    encode(&games)
}

#[test]
fn fit_reloads_both_serialized_networks_and_scores_the_decision_games() {
    let d = TempDir::new();
    let data = teacher();
    let path = d.join("book.mnsd");
    fs::write(&path, &data).unwrap();
    for direct in [true, false] {
        let source = base(direct).encode();
        let input = d.join("base.bin");
        fs::write(&input, &source).unwrap();
        let out = d.join(if direct { "direct" } else { "stack" });
        let args = || Args {
            base: input.clone(),
            data: vec![path.clone()],
            output_dir: out.clone(),
            tau: vec!["10".parse().unwrap(), "80".parse().unwrap()],
            seed: 1,
            horse_counts: None,
            horse_from_training: true,
        };
        let mut duplicate = args();
        duplicate.data.push(d.join("./book.mnsd"));
        assert!(matches!(run(duplicate), Err(Error::DuplicatePath(_))));
        assert!(!out.exists());
        let mut fit = args();
        let mut expected = vec![0u64; 144];
        if direct {
            // 外部の度数では、2筋の5段目だけに重みを置く。
            expected[16] = 1;
            let counts = d.join("counts.json");
            fs::write(&counts, serde_json::to_vec(&expected).unwrap()).unwrap();
            fit.horse_counts = Some(counts);
            fit.horse_from_training = false;
        } else {
            // 訓練局の60・80手。両軍それぞれの2升に、2区間×角行2位置×8局。
            for i in [12, 16, 120, 124] {
                expected[i] = 32;
            }
        }
        run(fit).unwrap();
        assert_eq!(fs::read(&input).unwrap(), source);
        let s: serde_json::Value =
            serde_json::from_slice(&fs::read(out.join("summary.json")).unwrap()).unwrap();
        assert_eq!(s["base"], checksum(&source));
        assert_eq!(s["data"][0]["sha256"], checksum(&data));
        for split in ["training", "tau_selection", "decision"] {
            assert_eq!(s["games"][split], 320);
            assert_eq!(s["positions"][split], 320);
        }
        assert_eq!(s["selected_tau"], 80.);
        assert_eq!(s["horse"]["counts"], serde_json::json!(expected));
        for (name, width) in [("rank_coefficients", 7), ("file_coefficients", 6)] {
            let matrix = s[name].as_array().unwrap();
            assert_eq!(matrix.len(), 21);
            assert!(matrix.iter().all(|r| r.as_array().unwrap().len() == width));
        }
        assert!(s["rank_coefficients"][11][4].as_f64().unwrap() > 0.);
        assert!(s["rank_coefficients"][11][0].as_f64().unwrap() < 0.);
        let loss = |k: &str| s["decision"][k].as_f64().unwrap();
        assert!(loss("fitted") < loss("base"));
        assert!(loss("fitted") < loss("mean_horse"));
        let score = |file: &str| {
            let bytes = fs::read(out.join(file)).unwrap();
            assert_eq!(s["outputs"][file], checksum(&bytes));
            let n = Network::decode(&bytes).unwrap();
            let delta = |advanced| {
                let p = board(Color::Black, true, advanced);
                n.evaluate(&p).unwrap() - Network::decode(&source).unwrap().evaluate(&p).unwrap()
            };
            delta(true) - delta(false)
        };
        // 直接出力の整数除算は切り捨てのため、同量を加えても差が1点残り得る。
        assert!(score("fitted.bin") > 1);
        assert!(score("mean-horse.bin").abs() <= 1);
    }
}
