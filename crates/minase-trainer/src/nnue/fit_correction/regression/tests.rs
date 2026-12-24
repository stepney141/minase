//! 既知の勝敗比で尺度と切片を確かめ、同じ局内の標本数を変えても1局の重みは1とする。

use super::*;
use crate::data::{Outcome, Sample};
use crate::nnue::fit_correction::table::Features;
use minase::training::records::Origin;
use minase_core::Color;
use minase_core::test_util::position;

fn point(side: Color, ply: u16, evaluation: i32, target: Outcome) -> Point {
    let p = position(side, &[]);
    Point {
        sample: Sample::from_position(&p, 0, target, 1, ply, Origin::RandomSelfplay).unwrap(),
        evaluation,
        features: Features {
            q: 45.0,
            counts: Box::new([(1, -2.0)]),
        },
    }
}

fn games(factor: i32) -> Vec<Game> {
    let mut games = Vec::new();
    for t in 0..5 {
        let ply = 60 + 20 * t;
        let high = (700 + 100 * i32::from(t)) * factor;
        // 先手の勝敗比は0点→1:1、high点→3:1。後手のオッズはそれぞれ2倍。
        for (side, x) in [(Color::Black, 1), (Color::White, 2)] {
            for (score, wins) in [(0, x), (high, 3 * x)] {
                for _ in 0..wins {
                    games.push(vec![point(side, ply, score, Outcome::Win)].into_boxed_slice());
                }
                games.push(
                    vec![
                        point(side, ply, score, Outcome::Loss),
                        point(side, ply + 1, score, Outcome::Loss),
                    ]
                    .into_boxed_slice(),
                );
            }
        }
    }
    games
}

#[test]
fn fit_calibration_respects_game_weights_ply_and_side() {
    let c = calibrate(&games(1)).unwrap();
    for (t, k) in c.cp_per_logit.iter().enumerate() {
        let expected = (700. + 100. * t as f64) / 3.0_f64.ln();
        assert!((k - expected).abs() < 0.001, "{t} {k}");
    }
    assert!(c.side_intercept.black.abs() < 1e-6);
    assert!((c.side_intercept.white - 2.0_f64.ln()).abs() < 1e-6);
    assert!(matches!(
        calibrate(&games(6)),
        Err(Error::Calibration(_, _))
    ));
}

#[test]
fn fit_rows_apply_phase_once_and_normalize_per_game() {
    let c = Calibration {
        cp_per_logit: [400.0, 500., 600., 700., 800.],
        side_intercept: SideIntercept {
            black: 0.3,
            white: -0.4,
        },
    };
    let games = vec![
        vec![point(Color::Black, 60, 0, Outcome::Win)].into_boxed_slice(),
        vec![
            point(Color::White, 99, 75, Outcome::Draw),
            point(Color::Black, 120, 140, Outcome::Loss),
        ]
        .into_boxed_slice(),
    ];
    let rows = fit_rows(games, &c);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[1].terms.as_ref(), &[(1, -0.002)]);
    assert_eq!(rows[1].offset, -0.25);
    assert_eq!(rows[2].offset, 0.5);
    assert_eq!(
        [rows[0].weight, rows[1].weight, rows[2].weight],
        [1.0, 0.5, 0.5]
    );
    assert_eq!(rows[1].target, 0.5);
}

#[test]
fn loss_averages_positions_within_each_game() {
    let c = Calibration {
        cp_per_logit: [500.0; 5],
        side_intercept: SideIntercept {
            black: 0.0,
            white: 0.0,
        },
    };
    let p = |score, y| point(Color::Black, 60, score, y);
    let games = vec![
        vec![p(1, Outcome::Win)].into_boxed_slice(),
        vec![p(1, Outcome::Loss), p(0, Outcome::Loss)].into_boxed_slice(),
    ];
    // 勝局では勝率3/4、敗局では勝率3/4と1/2を予測する。
    let expected = -(0.75_f64.ln() + (0.25_f64.ln() + 0.5_f64.ln()) / 2.0) / 2.0;
    let loss = mean_loss(&games, &c, |p| {
        Ok(f64::from(p.evaluation) * 500. * 3.0_f64.ln())
    })
    .unwrap();
    assert!((loss - expected).abs() < 1e-10, "{loss} != {expected}");
    assert!(matches!(
        mean_loss(&games, &c, |_| Ok(f64::NAN)),
        Err(Error::Loss)
    ));
}
#[test]
fn calibration_requires_the_open_interval() {
    for scale in [-60.0, 50.0, 4000.0, f64::INFINITY, f64::NAN] {
        assert!(matches!(
            check_scale(1, scale),
            Err(Error::Calibration(1, _))
        ));
    }
    check_scale(1, 50.0_f64.next_up()).unwrap();
    check_scale(1, 4000.0_f64.next_down()).unwrap();
}
