//! 対局用のPUCT（方策を探索項に使う上側信頼限界）の選択。
//!
//! 係数の既定値と選択式の基礎はDeepLearningShogiのコミット79df19eの
//! [`SelectMaxUcbChild`](https://github.com/TadaoYamaoka/DeepLearningShogi/blob/79df19e/usi/UctSearch.cpp#L1638-L1705)
//! に従う。評価待ちの訪問はlc0の `search.cc` 1726〜1732行と `node.h` の
//! `GetNStarted()` に倣い、探索項の辺ごとの分母にだけ加える。
//! DeepLearningShogiと異なり、仮想損失はQにも親の訪問合計にも含めない。

use super::tree::{Node, NodeState, Outcome, TreeError};

/// 根と内部の節点で使うPUCTの係数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PuctConfig {
    /// 内部の探索項の定数。
    pub c_init: f32,
    /// 内部の探索項の対数の尺度。
    pub c_base: f32,
    /// 内部の未訪問の辺の価値から引く係数。
    pub c_fpu: f32,
    /// 根の探索項の定数。
    pub c_init_root: f32,
    /// 根の探索項の対数の尺度。
    pub c_base_root: f32,
    /// 根の未訪問の辺の価値から引く係数。
    pub c_fpu_root: f32,
}

impl Default for PuctConfig {
    fn default() -> Self {
        Self {
            c_init: 1.44,
            c_base: 28288.0,
            c_fpu: 0.27,
            c_init_root: 1.16,
            c_base_root: 25617.0,
            c_fpu_root: 0.0,
        }
    }
}

impl PuctConfig {
    pub(super) fn validate(&self) -> Result<(), TreeError> {
        if [self.c_init, self.c_init_root, self.c_fpu, self.c_fpu_root]
            .iter()
            .any(|x| !x.is_finite() || *x < 0.0)
            || [self.c_base, self.c_base_root]
                .iter()
                .any(|x| !x.is_finite() || *x <= 0.0)
        {
            return Err(TreeError::InvalidPuctConfig);
        }
        Ok(())
    }
}

/// 完了した訪問だけで辺のQ、未訪問辺のFPU基準値、親の探索係数を計算する。
/// 探索項は親の完了訪問数の平方根（完了訪問がなければ1）を
/// `1 + visits + virtual_loss` で割り、係数と方策を掛ける。
/// 仮想損失がすべて0なら、従来のDeepLearningShogiに従った式と同じ辺を選ぶ。
pub(super) fn select_child(
    node: &mut Node,
    is_root: bool,
    config: &PuctConfig,
) -> Result<usize, TreeError> {
    let (base, init, fpu_factor) = if is_root {
        (config.c_base_root, config.c_init_root, config.c_fpu_root)
    } else {
        (config.c_base, config.c_init, config.c_fpu)
    };
    let sum_visits = node
        .edges
        .iter()
        .map(|edge| u64::from(edge.visits))
        .sum::<u64>() as f32;
    let sum_win = node.edges.iter().map(|edge| edge.value_sum).sum::<f64>() as f32;
    let c = ((sum_visits + base + 1.0) / base).ln() + init;
    let fpu = fpu_factor * node.visited_policy.sqrt();
    let parent_q = if sum_win > 0.0 {
        (sum_win / sum_visits - fpu).max(0.0)
    } else {
        0.0
    };
    let init_u = if sum_visits == 0.0 {
        1.0
    } else {
        sum_visits.sqrt()
    };
    let mut best = None;
    let mut best_score = f32::NEG_INFINITY;
    for (index, edge) in node.edges.iter().enumerate() {
        if let Some(child) = &edge.child
            && let NodeState::Proven(proof) = child.state
        {
            match proof.outcome {
                Outcome::Win => continue,
                Outcome::Loss => {
                    best = Some(index);
                    break;
                }
            }
        }
        let n_started = (u64::from(edge.visits) + u64::from(edge.virtual_loss)) as f32;
        let q = edge.q().unwrap_or(parent_q);
        let u = init_u / (1.0 + n_started);
        let score = q + c * u * edge.policy;
        if score > best_score {
            best = Some(index);
            best_score = score;
        }
    }
    let index = best.ok_or(TreeError::NoSelectableEdge)?;
    node.visited_policy += node.edges[index].policy;
    Ok(index)
}

#[cfg(test)]
mod tests {
    use minase_core::{MoveGenerator, Position, Rules};

    use super::super::tree::Edge;
    use super::*;

    fn node(statistics: [(f32, u32, f64); 2]) -> Node {
        let mut moves = Vec::new();
        MoveGenerator::new(Rules::JCSA.moves).generate_moves(&Position::initial(), &mut moves);
        Node {
            value: Some(0.5),
            state: NodeState::Expanded,
            edges: [moves[0], moves[1]]
                .into_iter()
                .zip(statistics)
                .map(|(mv, (policy, visits, value_sum))| Edge {
                    mv,
                    logit: policy.ln(),
                    policy,
                    visits,
                    value_sum,
                    virtual_loss: 0,
                    child: None,
                })
                .collect(),
            visited_policy: 0.0,
        }
    }

    fn config() -> PuctConfig {
        PuctConfig {
            c_init_root: 0.0,
            c_base_root: 1.0,
            c_fpu_root: 0.0,
            ..PuctConfig::default()
        }
    }

    #[test]
    fn selection_without_virtual_visits_matches_previous_formula() {
        let mut node = node([(0.75, 4, 3.2), (0.25, 0, 0.0)]);
        // 新旧ともにQは0.8、探索項は第1辺が0.3 ln(6)、第2辺が0.5 ln(6)。
        assert_eq!(select_child(&mut node, true, &config()).unwrap(), 1);
    }

    #[test]
    fn virtual_visits_reduce_exploration_without_diluting_q() {
        let mut node = node([(0.5, 1, 0.8), (0.5, 1, 0.6)]);
        let config = config();
        assert_eq!(select_child(&mut node, true, &config).unwrap(), 0);

        // 第1辺のQの優位は0.2。探索項の不利は評価待ち1件なら
        // 0.5 √2 ln(4) × (1/2 − 1/3) ≈ 0.163、2件なら約0.245。
        // Qを希釈すると、評価待ち1件の時点で第2辺を選んでしまう。
        node.edges[0].virtual_loss = 1;
        assert_eq!(select_child(&mut node, true, &config).unwrap(), 0);
        node.edges[0].virtual_loss = 2;
        assert_eq!(select_child(&mut node, true, &config).unwrap(), 1);
    }

    #[test]
    fn virtual_visits_penalize_unvisited_edges() {
        let mut node = node([(0.6, 0, 0.0), (0.4, 0, 0.0)]);
        let config = config();
        assert_eq!(select_child(&mut node, true, &config).unwrap(), 0);

        // 完了訪問はなく、方策0.6の第1辺の探索項だけが半分になる。
        node.edges[0].virtual_loss = 1;
        assert_eq!(select_child(&mut node, true, &config).unwrap(), 1);
    }
}
