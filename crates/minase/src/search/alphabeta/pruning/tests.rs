use super::{FutilityCoefficients, NullMoveCoefficients};

/// 静かな手のfutility見積りを求める（Stockfish src/search.cpp:1242-1243）。
pub(in crate::search::alphabeta) fn futility_value(
    pawn: i32,
    static_eval: i32,
    alpha: i32,
    lmr_depth: i32,
) -> i32 {
    FutilityCoefficients::current().futility_value(pawn, static_eval, alpha, lmr_depth)
}

/// 補正後の静的評価、深さ、improving、および先行する打ち切り回数から、null moveを試す数値条件を判定する。
#[cfg(feature = "tuning")]
pub(in crate::search::alphabeta) fn allows_null_move(
    depth: u32,
    static_eval: i32,
    beta: i32,
    pawn: i32,
    improving: bool,
    prior_fail_high: u32,
) -> bool {
    NullMoveCoefficients::current().allows_null_move(
        depth,
        static_eval,
        beta,
        pawn,
        improving,
        prior_fail_high,
    )
}

/// 深さと静的評価のβに対する余裕からnull moveの減深量を求める。
///
/// 基本量は `(NullMoveBase + 深さ × NullMoveSlope) / 1200` 手である。
/// `(静的評価 − β) × NullMoveEvalScale` を100、歩兵価値の2倍で順に整数除算し、0以上に切り詰めて加える。
/// 尺度0では基本量と一致する。
pub(in crate::search::alphabeta) fn null_move_reduction(
    depth: u32,
    static_eval: i32,
    beta: i32,
    pawn: i32,
) -> u32 {
    NullMoveCoefficients::current().null_move_reduction(depth, static_eval, beta, pawn)
}
