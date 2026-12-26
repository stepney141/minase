//! Game-play PUCT (Predictor + Upper Confidence bounds applied to Trees) child selection.
//!
//! Virtual losses count as zero-value visits. First-play urgency uses the sum of priors over
//! distinct edges with at least one completed or in-flight visit.

use super::tree::{Node, NodeState, Outcome, TreeError};

/// Exploration and first-play urgency (FPU) coefficients for root and interior PUCT selection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PuctConfig {
    /// Exploration constant for interior nodes.
    pub c_init: f32,
    /// Logarithmic exploration base for interior nodes.
    pub c_base: f32,
    /// First-play urgency reduction factor for unvisited edges at interior nodes.
    pub c_fpu: f32,
    /// Exploration constant at the root node.
    pub c_init_root: f32,
    /// Logarithmic exploration base at the root node.
    pub c_base_root: f32,
    /// First-play urgency reduction factor for unvisited edges at the root node.
    pub c_fpu_root: f32,
}

impl Default for PuctConfig {
    fn default() -> Self {
        Self {
            c_init: super::params::puct_init() as f32 / 100.0,
            c_base: 28288.0,
            c_fpu: super::params::puct_fpu_reduction() as f32 / 100.0,
            c_init_root: super::params::puct_init_root() as f32 / 100.0,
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

pub(super) fn select_child(
    node: &Node,
    is_root: bool,
    config: &PuctConfig,
) -> Result<usize, TreeError> {
    let (base, init, fpu_factor) = if is_root {
        (config.c_base_root, config.c_init_root, config.c_fpu_root)
    } else {
        (config.c_base, config.c_init, config.c_fpu)
    };
    let mut visits = 0_u64;
    let mut value_sum = 0.0_f64;
    let mut visited_prior = 0.0_f32;
    for edge in &node.edges {
        let n = u64::from(edge.visits) + u64::from(edge.virtual_loss);
        visits += n;
        value_sum += edge.value_sum;
        if n > 0 {
            visited_prior += edge.policy;
        }
    }
    let sum = visits as f32;
    let sum_win = value_sum as f32;
    let c = ((sum + base + 1.0) / base).ln() + init;
    let fpu = fpu_factor * visited_prior.sqrt();
    let parent_q = if sum_win > 0.0 {
        (sum_win / sum - fpu).max(0.0)
    } else {
        0.0
    };
    let sqrt_sum = sum.sqrt();
    let init_u = if sum == 0.0 { 1.0 } else { sqrt_sum };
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
        let n = (u64::from(edge.visits) + u64::from(edge.virtual_loss)) as f32;
        let (q, u) = if n == 0.0 {
            (parent_q, init_u)
        } else {
            (edge.value_sum as f32 / n, sqrt_sum / (1.0 + n))
        };
        let score = q + c * u * edge.policy;
        if score > best_score {
            best = Some(index);
            best_score = score;
        }
    }
    best.ok_or(TreeError::NoSelectableEdge)
}
