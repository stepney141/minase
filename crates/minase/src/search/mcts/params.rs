//! 対局用MCTSの調整係数。
//!
//! 各宣言の3つの数値は、順に既定値、下限、上限である。
//! 通常ビルドでは定数とし、`tuning`ビルドではUSIオプション`Tune_<名前>`で変更できる。

use crate::search::params::parameters;

parameters! {
    /// 内部の節点の探索定数 `c_init` の100倍。
    /// 開始値はDeepLearningShogi（dlshogi）の既定値1.44である。
    PuctInit(puct_init): 144, 100, 200;
    /// 内部の節点のFPU係数 `c_fpu` の100倍。
    /// 未訪問の辺の価値は、親の平均の価値から `c_fpu × √S` を引き、0を下限とした値である（`S` は訪問済みまたは評価待ちの子の方策を各1回足した和）。
    /// 開始値は、選ぶたびに方策を足した定義の係数0.27と同じ減点を与えるよう現行の定義に換算した値の中央値である（`docs/measurements/mcts-puct-spsa/mcts-puct-spsa-activation.md`）。
    PuctFpuReduction(puct_fpu_reduction): 47, 0, 80;
    /// 根の探索定数 `c_init_root` の100倍。
    /// 開始値はDeepLearningShogi（dlshogi）の既定値1.16である。
    PuctInitRoot(puct_init_root): 116, 100, 200;
    /// 方策の温度の100倍。
    /// 方策のlogitを温度で割ってからsoftmaxを取る。
    /// 開始値1.4の根拠は`docs/adr/divide-mcts-policy-logits-by-a-temperature-of-1-4.md`にある。
    PolicyTemperature(policy_temperature): 140, 100, 200;
    /// LCBの対象にする手の訪問比の下限（百分率）。
    /// 根の未確定の手は、訪問回数が未確定の手の最多訪問回数のこの比率を超えるときに限り、価値の信頼下限（LCB）で比べる対象になる。
    /// 100%では対象がなく、未確定の手は訪問回数とQ（未訪問どうしは方策のlogit）で比べる。
    /// 開始値50%は、標準規模の調整で初回の摂動が上下限で切り詰められない値である。
    LcbMinVisitRatio(lcb_min_visit_ratio): 50, 10, 100;
}
