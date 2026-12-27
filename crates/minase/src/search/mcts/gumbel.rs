//! Gumbel AlphaZero Sequential Halving selection and improved policy targets.
//!
//! Formulas follow DeepMind's `mctx` commit `428bfb7`
//! ([`policies.py`](https://github.com/google-deepmind/mctx/blob/428bfb7/mctx/_src/policies.py),
//! [`qtransforms.py`](https://github.com/google-deepmind/mctx/blob/428bfb7/mctx/_src/qtransforms.py),
//! [`seq_halving.py`](https://github.com/google-deepmind/mctx/blob/428bfb7/mctx/_src/seq_halving.py),
//! and
//! [`action_selection.py`](https://github.com/google-deepmind/mctx/blob/428bfb7/mctx/_src/action_selection.py)),
//! parameterized by Q-value scale and final-action Gumbel noise multiplier. Values are stored as
//! win probabilities and rescaled per node in `f32`.

use super::tree::{Edge, Node, NodeState, Outcome, TreeError};
use crate::nn::softmax;

/// Root Gumbel noise samples, Sequential Halving schedule, and Q-value scale.
///
/// Only post-root-evaluation simulations count toward the budget. Selection indices are tracked by
/// the sum of root edge visits, so requesting additional selections once the configured budget is
/// exhausted returns [`TreeError::BudgetExhausted`].
#[derive(Debug)]
pub struct Gumbel {
    root_gumbel: Vec<f32>,
    considered_visits: Vec<u32>,
    num_considered: usize,
    value_scale: f32,
}

impl Gumbel {
    /// Creates a Gumbel selection rule from per-edge root Gumbel samples, a positive simulation
    /// budget, and a Q-value scale (`value_scale` in `mctx`'s `qtransform_completed_by_mix_value`).
    ///
    /// Choose `value_scale` so that `(50.0 + max_visits as f32) * value_scale` stays finite in
    /// `f32` for the visit counts used, and adding a scaled Q-value to a policy logit also stays
    /// finite in `f32`.
    ///
    /// # Errors
    ///
    /// Returns [`TreeError::InvalidGumbelConfig`] if `root_gumbel` is empty, `num_simulations` is
    /// zero, any sample in `root_gumbel` is non-finite, or `value_scale` is not finite and
    /// positive.
    pub fn new(
        root_gumbel: Vec<f32>,
        num_simulations: u32,
        value_scale: f32,
    ) -> Result<Self, TreeError> {
        if root_gumbel.is_empty()
            || num_simulations == 0
            || root_gumbel.iter().any(|x| !x.is_finite())
            || !value_scale.is_finite()
            || value_scale <= 0.0
        {
            return Err(TreeError::InvalidGumbelConfig);
        }
        let num_considered = 16.min(num_simulations as usize).min(root_gumbel.len());
        Ok(Self {
            root_gumbel,
            considered_visits: considered_visits(num_considered, num_simulations)?,
            num_considered,
            value_scale,
        })
    }

    /// Returns the number of root actions considered by Sequential Halving, bounded by both the
    /// legal move count and the simulation budget.
    pub fn num_considered(&self) -> usize {
        self.num_considered
    }

    /// Selects the final root action index, preferring proven wins and avoiding proven losses.
    ///
    /// When the root is a proven win or every root edge is a proven loss, this falls back to
    /// [`Node::best_edge`]. Otherwise, among non-losing edges tied for the highest visit count, it
    /// maximizes `gumbel_scale * g + (logit - max_logit) + sigma(q_hat)`. `gumbel_scale` affects
    /// only this final action choice and does not alter root Sequential Halving or
    /// [`Self::policy_target`].
    ///
    /// # Errors
    ///
    /// Returns [`TreeError::InvalidGumbelConfig`] if `gumbel_scale` is negative or non-finite or
    /// if `root.edges.len()` does not match the length of `root_gumbel`, [`TreeError::NotEvaluated`]
    /// if `root` has not been evaluated.
    pub fn action(&self, root: &Node, gumbel_scale: f32) -> Result<usize, TreeError> {
        if !gumbel_scale.is_finite() || gumbel_scale < 0.0 {
            return Err(TreeError::InvalidGumbelConfig);
        }
        self.validate_root(root)?;
        if matches!(root.state, NodeState::Proven(proof) if proof.outcome == Outcome::Win) {
            return root.best_edge().ok_or(TreeError::NoSelectableEdge);
        }
        let eligible = |edge: &Edge| {
            !matches!(edge.child.as_deref().map(|child| child.state),
                Some(NodeState::Proven(proof)) if proof.outcome == Outcome::Win)
        };
        let considered = root
            .edges
            .iter()
            .filter(|edge| eligible(edge))
            .map(|edge| edge.visits)
            .max();
        match considered {
            Some(visits) => self.score_considered(root, visits, gumbel_scale, eligible),
            None => root.best_edge().ok_or(TreeError::NoSelectableEdge),
        }
    }

    /// Completes unvisited edges with [`mixed_value`] and applies the monotonic scaling transform
    /// `sigma` using the `value_scale` configured at construction.
    ///
    /// # Errors
    ///
    /// Returns [`TreeError::NotEvaluated`] if `node` lacks a network value, or
    /// [`TreeError::NoSelectableEdge`] if `node` has no edges.
    pub fn completed_qvalues(&self, node: &Node) -> Result<Vec<f32>, TreeError> {
        let mixed = mixed_value(node)?;
        let max_visits = node
            .edges
            .iter()
            .map(|edge| edge.visits)
            .max()
            .ok_or(TreeError::NoSelectableEdge)?;
        let mut completed: Vec<_> = node
            .edges
            .iter()
            .map(|edge| {
                if edge.visits > 0 {
                    edge.value_sum as f32 / edge.visits as f32
                } else {
                    mixed
                }
            })
            .collect();
        let min = completed.iter().copied().fold(f32::INFINITY, f32::min);
        let max = completed.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let scale = (50.0 + max_visits as f32) * self.value_scale;
        for q in &mut completed {
            *q = ((*q - min) / (max - min).max(1e-8)) * scale;
        }
        Ok(completed)
    }

    /// Computes the improved policy target `softmax(logit + sigma(q_hat))` over all edges of
    /// `node`.
    ///
    /// # Errors
    ///
    /// Returns [`TreeError::NotEvaluated`] if `node` lacks a network value, or
    /// [`TreeError::NoSelectableEdge`] if `node` has no edges.
    pub fn policy_target(&self, node: &Node) -> Result<Vec<f32>, TreeError> {
        let completed = self.completed_qvalues(node)?;
        let mut logits: Vec<_> = node
            .edges
            .iter()
            .zip(completed)
            .map(|(edge, q)| edge.logit + q)
            .collect();
        softmax(&mut logits);
        Ok(logits)
    }

    pub(super) fn select_interior(&self, node: &Node) -> Result<usize, TreeError> {
        let policy = self.policy_target(node)?;
        let sum = node
            .edges
            .iter()
            .map(|edge| edge.visits as f32)
            .sum::<f32>();
        argmax(
            node.edges
                .iter()
                .zip(policy)
                .map(|(edge, p)| p - edge.visits as f32 / (1.0 + sum)),
        )
    }

    pub(super) fn validate_root(&self, root: &Node) -> Result<(), TreeError> {
        if self.root_gumbel.len() != root.edges.len() {
            return Err(TreeError::InvalidGumbelConfig);
        }
        check_evaluated(root)
    }

    pub(super) fn select_root(&self, root: &Node) -> Result<usize, TreeError> {
        let visits = root
            .edges
            .iter()
            .map(|edge| u64::from(edge.visits))
            .sum::<u64>();
        let considered = *self
            .considered_visits
            .get(visits as usize)
            .ok_or(TreeError::BudgetExhausted)?;
        self.score_considered(root, considered, 1.0, |_| true)
    }

    fn score_considered(
        &self,
        node: &Node,
        considered: u32,
        gumbel_scale: f32,
        eligible: impl Fn(&Edge) -> bool,
    ) -> Result<usize, TreeError> {
        let completed = self.completed_qvalues(node)?;
        let max_logit = node
            .edges
            .iter()
            .map(|edge| edge.logit)
            .fold(f32::NEG_INFINITY, f32::max);
        argmax(node.edges.iter().enumerate().map(|(index, edge)| {
            if edge.visits == considered && eligible(edge) {
                (gumbel_scale * self.root_gumbel[index]
                    + (edge.logit - max_logit)
                    + completed[index])
                    .max(-1e9)
            } else {
                f32::NEG_INFINITY
            }
        }))
    }
}

/// Computes the Sequential Halving target visit-count sequence for `num_simulations` steps over
/// `num_considered` root candidates.
///
/// Returns an empty vector when `num_simulations == 0`.
///
/// # Errors
///
/// Returns [`TreeError::InvalidGumbelConfig`] if `num_considered == 0`.
pub fn considered_visits(
    num_considered: usize,
    num_simulations: u32,
) -> Result<Vec<u32>, TreeError> {
    if num_considered == 0 {
        return Err(TreeError::InvalidGumbelConfig);
    }
    if num_considered == 1 {
        return Ok((0..num_simulations).collect());
    }
    let log2max = (usize::BITS - (num_considered - 1).leading_zeros()) as usize;
    let budget = num_simulations as usize;
    let mut sequence = Vec::with_capacity(budget);
    let mut visits = vec![0; num_considered];
    let mut remaining = num_considered;
    while sequence.len() < budget {
        let extra = (budget / (log2max * remaining)).max(1);
        for _ in 0..extra {
            for visit in &mut visits[..remaining] {
                if sequence.len() == budget {
                    return Ok(sequence);
                }
                sequence.push(*visit);
                *visit += 1;
            }
        }
        remaining = (remaining / 2).max(2);
    }
    Ok(sequence)
}

/// Computes the mixed value used to complete unvisited edges (`qtransform_completed_by_mix_value`
/// in `mctx`).
///
/// Blends the node's raw network value with the policy-weighted mean Q-value of its visited edges
/// from the node's side-to-move perspective.
///
/// # Errors
///
/// Returns [`TreeError::NotEvaluated`] if `node` lacks a network value, or
/// [`TreeError::NoSelectableEdge`] if `node` has no edges.
pub fn mixed_value(node: &Node) -> Result<f32, TreeError> {
    check_evaluated(node)?;
    let value = node.value.ok_or(TreeError::NotEvaluated)?;
    let mut total_visits = 0.0_f32;
    let mut sum_policy = 0.0_f32;
    let mut weighted_q = 0.0_f32;
    for edge in &node.edges {
        total_visits += edge.visits as f32;
        if edge.visits > 0 {
            let p = edge.policy.max(f32::MIN_POSITIVE);
            sum_policy += p;
            weighted_q += p * (edge.value_sum as f32 / edge.visits as f32);
        }
    }
    Ok(if total_visits > 0.0 {
        (value + total_visits * (weighted_q / sum_policy)) / (total_visits + 1.0)
    } else {
        value
    })
}

fn check_evaluated(node: &Node) -> Result<(), TreeError> {
    if matches!(node.state, NodeState::Pending { .. }) || node.value.is_none() {
        return Err(TreeError::NotEvaluated);
    }
    if node.edges.is_empty() {
        return Err(TreeError::NoSelectableEdge);
    }
    Ok(())
}

fn argmax(scores: impl Iterator<Item = f32>) -> Result<usize, TreeError> {
    let mut best = None;
    let mut maximum = f32::NEG_INFINITY;
    for (index, score) in scores.enumerate() {
        if score > maximum {
            maximum = score;
            best = Some(index);
        }
    }
    best.ok_or(TreeError::NoSelectableEdge)
}
