//! ペア対局で共有する開始局面の生成。

use minase_core::notation::usi;
use minase_core::rng::{XorShift64, derive_seed};
use minase_core::{Game, GameStatus, Move, MoveGenerator, Rules};
use std::num::{NonZeroU64, NonZeroUsize};

/// ペア対局で共有する開始状態。
pub struct Opening {
    /// 開始手順を適用済みの対局。
    pub game: Game,
    /// 開始手順の生成に使ったシード。
    pub seed: NonZeroU64,
    /// 開始手順の指し手列。
    pub moves: Vec<Move>,
    /// 開始手順のUSI表記列。エンジンへの`position`送信に使う。
    pub usi_moves: Vec<String>,
}

/// 同じペアの2局で共有する、終局しない8〜12手の開始手順を生成する。
///
/// 開始シードは`derive_seed(pair_seed, 0)`である。
/// 手数は乱数の5に対する剰余に8を足して決める。
/// 各手は合法手列の長さに対する乱数の剰余を添字として選ぶ。
/// 添字は[`XorShift64::index`]で生成し、剰余による偏りを補正しない。
/// 途中で終局したら`derive_seed(直前の開始シード, 0)`でシードを更新し、初形から作り直す。
pub fn generate_opening(rules: Rules, pair_seed: NonZeroU64) -> Opening {
    let mut opening_seed = derive_seed(pair_seed.get(), 0);
    loop {
        let mut game = Game::new(rules);
        let mut rng = XorShift64::new(opening_seed);
        let opening_plies = 8 + rng.index(NonZeroUsize::new(5).unwrap());
        let mut moves = Vec::with_capacity(opening_plies);
        let mut usi_moves = Vec::with_capacity(opening_plies);
        let mut finished = false;

        for _ in 0..opening_plies {
            let legal_moves = game.legal_moves();
            assert!(
                !legal_moves.is_empty(),
                "ongoing game must have legal moves"
            );
            let selected = legal_moves
                [rng.index(NonZeroUsize::new(legal_moves.len()).expect("moves are non-empty"))];
            moves.push(selected);
            usi_moves.push(
                usi::text(
                    game.position(),
                    selected,
                    &MoveGenerator::new(game.rules().moves),
                )
                .expect("a move returned by legal_moves must be renderable"),
            );
            let status = game
                .play(selected)
                .expect("a move returned by legal_moves must be accepted");
            if matches!(status, GameStatus::Finished(_)) {
                finished = true;
                break;
            }
        }

        if !finished {
            return Opening {
                game,
                seed: opening_seed,
                moves,
                usi_moves,
            };
        }
        opening_seed = derive_seed(opening_seed.get(), 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // docs/guides/sprt-reference.md「ペア対局と再現性」節に従い、開始局面は初期局面から8〜12手
    // だけランダムに進めて作り、ペアシードから決定的に再現される。
    #[test]
    fn openings_stay_within_8_to_12_plies_and_vary_between_pairs() {
        let rules = Rules::JCSA;
        // xorshift(13, 7, 17)を別計算した、手数用の1回を除く着手用の乱数。
        let seed_one_draws = [
            0xd287_4a86_df7c_98a8_u64,
            0x4737_03a9_09c3_4b99,
            0xeba4_2236_54ed_0b4e,
            0x35c8_69a5_27df_c2d8,
            0x5105_f0b3_f481_cb5d,
            0xbcb2_bddc_f567_bf8b,
            0x88b2_f411_06fb_f234,
            0xbd53_7dff_f5ec_08d0,
            0x67c0_ba7b_399d_e4c1,
            0xf58a_eaed_8a9f_cf48,
        ];
        // シード2と3は手数が同じ8手でも、着手の抽選は異なる。
        for (pair_seed, expected_seed, expected_plies, draws) in [
            (1, 0x910a_2dec_8902_5cc1, 10, &seed_one_draws[..]),
            (2, 0x9758_35de_1c97_56ce, 8, &[0x5dd6_88ff_9e82_5b34][..]),
            (3, 0x1d0b_14e4_db01_8fed, 8, &[0x141d_8932_b46c_e09d][..]),
            (4, 0x6e73_e372_e233_8aca, 12, &[][..]),
        ] {
            let pair_seed = NonZeroU64::new(pair_seed).unwrap();
            let opening = generate_opening(rules, pair_seed);
            let repeated = generate_opening(rules, pair_seed);
            assert_eq!(opening.moves, repeated.moves, "seed {pair_seed}");
            assert_eq!(opening.usi_moves, repeated.usi_moves, "seed {pair_seed}");
            assert!(opening.game.same_state(&repeated.game), "seed {pair_seed}");
            assert_eq!(opening.seed.get(), expected_seed, "seed {pair_seed}");
            assert_eq!(opening.moves.len(), expected_plies, "seed {pair_seed}");
            assert_eq!(opening.usi_moves.len(), expected_plies, "seed {pair_seed}");
            assert!(
                (8..=12).contains(&opening.moves.len()),
                "opening length {} is outside the documented 8..=12 range",
                opening.moves.len()
            );
            let replay = opening
                .moves
                .iter()
                .zip(&opening.usi_moves)
                .enumerate()
                .try_fold(Game::new(rules), |mut game, (ply, (&mv, text))| {
                    if let Some(draw) = draws.get(ply) {
                        let legal = game.legal_moves();
                        let expected = legal[(draw % legal.len() as u64) as usize];
                        if mv != expected {
                            return Err(format!("ply {ply}: expected {expected:?}, got {mv:?}"));
                        }
                    }
                    let parsed = usi::parse(game.position(), text)
                        .map_err(|error| format!("ply {ply}: cannot parse {text}: {error:?}"))?;
                    if parsed != mv {
                        return Err(format!(
                            "ply {ply}: {text} must encode {mv:?}, got {parsed:?}"
                        ));
                    }
                    let status = game
                        .play(parsed)
                        .map_err(|error| format!("ply {ply}: cannot play {text}: {error:?}"))?;
                    if matches!(status, GameStatus::Finished(_)) {
                        return Err(format!("ply {ply}: {text} ends the game"));
                    }
                    Ok(game)
                })
                .unwrap_or_else(|error| panic!("seed {pair_seed}: {error}"));
            assert!(opening.game.same_state(&replay), "seed {pair_seed}");
            assert_eq!(opening.game.result(), None, "seed {pair_seed}");
            assert_eq!(
                opening.game.legal_moves(),
                replay.legal_moves(),
                "seed {pair_seed}"
            );
        }
    }
}
