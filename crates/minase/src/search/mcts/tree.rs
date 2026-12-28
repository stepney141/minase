//! Search tree ownership, leaf selection handoff, and value/proof backpropagation.
//!
//! Node values are win probabilities from the node's side-to-move perspective, while edge
//! `value_sum` totals are stored from the parent's side-to-move perspective. Proven outcome
//! ordering matches the [`crate::search::MATE`] and [`crate::search::REPETITION_WIN`] score bands.
//! Proof distances are measured in plies from each node, so they remain valid after rerooting.

#[cfg(feature = "invariants")]
mod validate;
#[cfg(feature = "invariants")]
#[doc(hidden)]
pub use validate::{PendingPathReason, TreeViolation};
#[cfg(test)]
mod tests;

use std::cmp::Ordering;
use std::fmt;
use std::mem::size_of;

use minase_core::Move;

use super::gumbel::Gumbel;
use super::puct::{self, PuctConfig};
use crate::nn::softmax;
use crate::search::{MATE, MAX_PLY, REPETITION_WIN};

/// Win or loss from the side-to-move perspective, established by a proof or a repetition cutoff.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    /// Win for the side to move.
    Win,
    /// Loss for the side to move.
    Loss,
}

/// Proven outcome, ply distance to termination, and score band.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Proof {
    /// Proven outcome from this node's side-to-move perspective.
    pub outcome: Outcome,
    /// Distance in plies from this node to the proven terminal position.
    pub distance: u32,
    /// `true` if the proof belongs to the repetition score band (including exact `repetition:fourfold-draw` outcomes).
    pub repetition: bool,
}

impl Proof {
    /// Returns the centipawn-band score corresponding to this proof, matching the
    /// [`crate::search::MATE`] and [`crate::search::REPETITION_WIN`] conventions used by
    /// alpha-beta search.
    pub fn score(self) -> i32 {
        let magnitude = if self.repetition {
            REPETITION_WIN
        } else {
            MATE
        } - self.distance as i32;
        match self.outcome {
            Outcome::Win => magnitude,
            Outcome::Loss => -magnitude,
        }
    }

    fn value(self) -> f32 {
        match self.outcome {
            Outcome::Win => 1.0,
            Outcome::Loss => 0.0,
        }
    }

    fn for_parent(self) -> Self {
        Self {
            outcome: match self.outcome {
                Outcome::Win => Outcome::Loss,
                Outcome::Loss => Outcome::Win,
            },
            distance: self.distance + 1,
            repetition: self.repetition,
        }
    }
}

/// Evaluation and expansion lifecycle state of a [`Node`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NodeState {
    /// Legal moves have been recorded and the node is awaiting neural-network evaluation.
    Pending {
        /// `true` for a depth-limit leaf that will remain unexpanded after evaluation.
        unexpanded: bool,
    },
    /// Evaluated and expanded; edges may be selected and children created.
    Expanded,
    /// Evaluated depth-limit leaf that returns its network value on every subsequent visit.
    Unexpanded,
    /// Side-to-move outcome is proven.
    Proven(Proof),
    /// Win or loss for the side to move at an approximate repetition cutoff.
    ApproximateRepetition(Outcome),
    /// Terminal or repetition draw with a fixed win probability for the side to move.
    Draw {
        /// Draw win probability from this node's side-to-move perspective.
        value: f32,
        /// `true` for an approximate repetition cutoff; `false` for exact game adjudication.
        approximate: bool,
    },
}

/// Outgoing move from a parent node together with statistics from the parent's perspective.
#[derive(Debug)]
pub struct Edge {
    /// Move transitioning from parent to child.
    pub mv: Move,
    /// Raw policy logit from the neural network (`NaN` while pending evaluation).
    pub logit: f32,
    /// Softmax prior probability over sibling logits (`NaN` while pending evaluation).
    pub policy: f32,
    /// Number of completed simulations traversing this edge.
    pub visits: u32,
    /// Number of in-flight virtual-loss visits (treated as 0-value outcomes during PUCT).
    pub virtual_loss: u32,
    /// Cumulative win probability from the parent's perspective, excluding virtual losses.
    pub value_sum: f64,
    /// Allocated child subtree, if created (transpositions are not merged).
    pub child: Option<Box<Node>>,
}

impl Edge {
    /// Returns the mean win probability `value_sum / visits` if this edge has been visited.
    pub fn q(&self) -> Option<f32> {
        (self.visits > 0).then_some(self.value_sum as f32 / self.visits as f32)
    }

    // 2回目の出現で打ち切る反復の近似（`ApproximateRepetition`と近似の`Draw`）は親の証明へ伝播させない。
    // 理由は`docs/adr/adjudicate-mcts-leaves-by-the-referee-and-keep-repetition-approximations-unproven.md`にある。
    pub(super) fn parent_proof(&self) -> Option<Proof> {
        match self.child.as_ref()?.state {
            NodeState::Proven(proof) => Some(proof.for_parent()),
            _ => None,
        }
    }
}

/// Tree node storing evaluation state and outgoing [`Edge`]s without duplicating board state.
#[derive(Debug)]
pub struct Node {
    /// Neural-network win probability for the side to move, or `None` if not evaluated by the net.
    pub value: Option<f32>,
    /// Current lifecycle state (pending, expanded, unexpanded, proven, approximate repetition, or
    /// draw).
    pub state: NodeState,
    /// Outgoing edges in the order supplied by the driver.
    pub edges: Box<[Edge]>,
    /// Sum of `x * (1 - x)` over completed visits through the incoming edge; zero at the root.
    pub value_uncertainty_sum: f64,
}

impl Node {
    /// Returns `true` if this node or any descendant contains an approximate repetition draw or
    /// win or loss.
    ///
    /// Self-play uses this check to avoid resigning based on approximate repetition cutoffs.
    pub fn has_approximate_result(&self) -> bool {
        matches!(
            self.state,
            NodeState::Draw {
                approximate: true,
                ..
            } | NodeState::ApproximateRepetition(_)
        ) || self.edges.iter().any(|edge| {
            edge.child
                .as_deref()
                .is_some_and(Node::has_approximate_result)
        })
    }

    fn new(moves: &[Move], state: NodeState) -> Self {
        Self {
            value: None,
            state,
            edges: moves
                .iter()
                .map(|&mv| Edge {
                    mv,
                    logit: f32::NAN,
                    policy: f32::NAN,
                    visits: 0,
                    virtual_loss: 0,
                    value_sum: 0.0,
                    child: None,
                })
                .collect(),
            value_uncertainty_sum: 0.0,
        }
    }

    fn fixed_value(&self) -> Option<f32> {
        match self.state {
            NodeState::Proven(proof) => Some(proof.value()),
            NodeState::ApproximateRepetition(Outcome::Win) => Some(1.0),
            NodeState::ApproximateRepetition(Outcome::Loss) => Some(0.0),
            NodeState::Draw { value, .. } => Some(value),
            NodeState::Unexpanded => self.value,
            _ => None,
        }
    }

    fn refresh_proof(&mut self) {
        if let Some(proof) = self.proof_from_children() {
            self.state = NodeState::Proven(proof);
        }
    }

    fn proof_from_children(&self) -> Option<Proof> {
        if self.edges.is_empty() {
            return None;
        }
        let mut best_win: Option<Proof> = None;
        let mut best_loss: Option<Proof> = None;
        let mut all_losses = true;
        for edge in &self.edges {
            match edge.parent_proof() {
                Some(proof) if proof.outcome == Outcome::Win => {
                    all_losses = false;
                    if best_win.is_none_or(|best| proof.score() > best.score()) {
                        best_win = Some(proof);
                    }
                }
                Some(proof) => {
                    if best_loss.is_none_or(|best| proof.score() > best.score()) {
                        best_loss = Some(proof);
                    }
                }
                None => all_losses = false,
            }
        }
        if let Some(proof) = best_win {
            Some(proof)
        } else if all_losses {
            best_loss
        } else {
            None
        }
    }

    /// Returns the index of the best edge ordered by proven win, unproven, then proven loss.
    ///
    /// Proven outcomes compare by higher [`Proof::score`]. Unproven edges compare by visit count,
    /// then by mean Q-value (if visited) or raw policy logit (if unvisited), breaking remaining
    /// ties by earlier edge index. Returns `None` if the node is pending evaluation or has no
    /// edges.
    pub fn best_edge(&self) -> Option<usize> {
        if matches!(self.state, NodeState::Pending { .. }) {
            return None;
        }
        let mut best = None;
        for (index, edge) in self.edges.iter().enumerate() {
            if best.is_none_or(|previous| compare_edges(edge, &self.edges[previous]).is_gt()) {
                best = Some(index);
            }
        }
        best
    }

    fn subtree_bytes(&self) -> usize {
        size_of::<Self>()
            + self.edges.len() * size_of::<Edge>()
            + self
                .edges
                .iter()
                .filter_map(|edge| edge.child.as_ref())
                .map(|child| child.subtree_bytes())
                .sum::<usize>()
    }
}

fn compare_edges(a: &Edge, b: &Edge) -> Ordering {
    let rank = |edge: &Edge| match edge.parent_proof() {
        Some(proof) if proof.outcome == Outcome::Win => 2,
        Some(_) => 0,
        None => 1,
    };
    rank(a)
        .cmp(&rank(b))
        .then_with(|| match (a.parent_proof(), b.parent_proof()) {
            (Some(a), Some(b)) => a.score().cmp(&b.score()),
            (None, None) => a.visits.cmp(&b.visits).then_with(|| {
                let (a, b) = if a.visits > 0 {
                    (a.q().unwrap(), b.q().unwrap())
                } else {
                    (a.logit, b.logit)
                };
                a.partial_cmp(&b).expect("評価済みの辺の値は有限")
            }),
            _ => Ordering::Equal,
        })
}

/// Root edges ordered for final move selection, borrowing the node whose edges were ranked.
///
/// Proven wins precede unproven edges, which precede proven losses. Among unproven edges,
/// those with an expanded child, at least two visits, and a visit ratio strictly above
/// the configured percentage of the most visited unproven edge are ranked first, by lower
/// confidence bound, then visit count and mean value. All other comparisons follow
/// [`Node::best_edge`]. Ties preserve the original order.
pub struct RootRanking<'a> {
    root: &'a Node,
    indices: Vec<usize>,
}

impl<'a> RootRanking<'a> {
    /// Iterates over the ranked edges, best first. A root pending evaluation yields no edges.
    pub fn edges(&self) -> impl ExactSizeIterator<Item = &'a Edge> + '_ {
        self.indices.iter().map(|&index| &self.root.edges[index])
    }

    /// Returns the highest-ranked move, or `None` if the ranking has no edges.
    pub fn best_move(&self) -> Option<Move> {
        self.edges().next().map(|edge| edge.mv)
    }

    /// Returns the principal variation starting at the highest-ranked edge, even if unvisited,
    /// then follows visited [`Node::best_edge`] results through expanded or proven child nodes.
    pub fn principal_variation(&self) -> Vec<Move> {
        self.edges()
            .next()
            .map_or_else(Vec::new, variation_from_edge)
    }

    pub(super) fn root(&self) -> &'a Node {
        self.root
    }
}

pub(super) fn rank_root_edges(root: &Node, min_visit_ratio: u32) -> RootRanking<'_> {
    if matches!(root.state, NodeState::Pending { .. }) {
        return RootRanking {
            root,
            indices: Vec::new(),
        };
    }
    let max_visits = root
        .edges
        .iter()
        .filter(|edge| edge.parent_proof().is_none())
        .map(|edge| edge.visits)
        .max()
        .unwrap_or(0);
    let visit_threshold = u64::from(min_visit_ratio) * u64::from(max_visits);
    let mut ranked: Vec<_> = root
        .edges
        .iter()
        .enumerate()
        .map(|(index, edge)| {
            let lcb = edge.child.as_deref().and_then(|child| {
                if child.state != NodeState::Expanded
                    || edge.visits < 2
                    || 100 * u64::from(edge.visits) <= visit_threshold
                {
                    return None;
                }
                let n = f64::from(edge.visits);
                let q = edge.value_sum / n;
                let m2 = (n * q * (1.0 - q) - child.value_uncertainty_sum).max(0.0);
                Some(q - 4.5 * (m2 + 0.25).sqrt() / n)
            });
            (index, lcb)
        })
        .collect();
    ranked.sort_by(|&(a, a_lcb), &(b, b_lcb)| {
        let (a, b) = (&root.edges[a], &root.edges[b]);
        match (a_lcb, b_lcb) {
            (Some(a_lcb), Some(b_lcb)) => a_lcb
                .partial_cmp(&b_lcb)
                .expect("LCB is finite")
                .then_with(|| a.visits.cmp(&b.visits))
                .then_with(|| {
                    a.value_sum
                        .partial_cmp(&b.value_sum)
                        .expect("value sum is finite")
                }),
            (Some(_), None) if b.parent_proof().is_none() => Ordering::Greater,
            (None, Some(_)) if a.parent_proof().is_none() => Ordering::Less,
            _ => compare_edges(a, b),
        }
        .reverse()
    });
    RootRanking {
        root,
        indices: ranked.into_iter().map(|(index, _)| index).collect(),
    }
}

/// Edge-selection rule used during a single tree descent.
#[derive(Clone, Copy, Debug)]
pub enum SelectionRule<'a> {
    /// Game-play PUCT, applying virtual losses along the descended path to allow batched
    /// evaluations.
    Puct(&'a PuctConfig),
    /// Self-play Gumbel Sequential Halving (at most one pending selection at a time, no virtual
    /// losses).
    Gumbel(&'a Gumbel),
}

/// Reason a tree descent stopped at a leaf.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LeafKind {
    /// The terminal edge has no child yet and awaits [`Tree::create_child`].
    New,
    /// Known win probability from the leaf's side-to-move perspective that can be backed up
    /// without invoking the neural network.
    Value(f32),
    /// Descent collided with a pending node or an edge already pending child creation.
    Collision,
}

/// Result of [`Tree::select_leaf`], giving the edge-index path from the root and the required
/// next action.
#[derive(Debug, PartialEq)]
pub struct Selection {
    /// Edge indices traversed from the root to the selected leaf.
    pub path: Vec<usize>,
    /// Whether the caller must create a child, back up a known value, or stop due to a collision.
    pub kind: LeafKind,
}

/// Child node specification passed to [`Tree::create_child`] after classifying a newly reached
/// position.
#[derive(Debug)]
pub enum Child<'a> {
    /// Pending interior node with the given legal moves.
    Pending(&'a [Move]),
    /// Pending depth-limit leaf that will have no outgoing edges.
    Unexpanded,
    /// Proven terminal node backed up immediately on creation.
    Proven(Proof),
    /// Win or loss for the side to move at an approximate repetition cutoff.
    ApproximateRepetition(Outcome),
    /// Fixed-value draw node backed up immediately on creation.
    Draw {
        /// Draw win probability from this child's side-to-move perspective.
        value: f32,
        /// `true` for an approximate repetition cutoff; `false` for exact game adjudication.
        approximate: bool,
    },
}

/// Errors returned when a [`Tree`] operation violates its contract or exhausts memory or budget.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeError {
    /// Creating a node would exceed the tree's byte capacity.
    CapacityExceeded,
    /// An expanded or pending interior node was given an empty move slice.
    EmptyMoves,
    /// A path referenced an out-of-bounds edge or missing child.
    InvalidPath,
    /// The path does not correspond to a currently pending selection.
    InvalidSelection,
    /// The target node's state does not permit the requested operation.
    InvalidState,
    /// The node has not yet been evaluated by the neural network.
    NotEvaluated,
    /// Policy logits had the wrong length or non-finite values, or the win probability was outside
    /// `0.0..=1.0`.
    InvalidEvaluation,
    /// Path depth or proof distance exceeded [`MAX_PLY`].
    DepthLimit,
    /// Pending selections prevent Gumbel selection or [`Tree::reroot`].
    PendingSimulation,
    /// One or more [`PuctConfig`] coefficients were invalid.
    InvalidPuctConfig,
    /// Gumbel parameters (noise vector, candidate count, budget, value scale, or noise scale) were
    /// invalid.
    InvalidGumbelConfig,
    /// The Gumbel simulation budget has been exhausted.
    BudgetExhausted,
    /// No selectable edge exists at the node.
    NoSelectableEdge,
}

impl fmt::Display for TreeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::CapacityExceeded => "MCTS tree capacity exceeded",
            Self::EmptyMoves => "an expanded MCTS node must have moves",
            Self::InvalidPath => "invalid MCTS path",
            Self::InvalidSelection => "no pending MCTS selection for this path",
            Self::InvalidState => "invalid MCTS node state for this operation",
            Self::NotEvaluated => "MCTS node has not been evaluated",
            Self::InvalidEvaluation => "invalid MCTS logits or win probability",
            Self::DepthLimit => "MCTS depth or proof distance exceeds MAX_PLY",
            Self::PendingSimulation => "MCTS simulation is still pending",
            Self::InvalidPuctConfig => "invalid PUCT coefficients",
            Self::InvalidGumbelConfig => "invalid Gumbel configuration",
            Self::BudgetExhausted => "Gumbel simulation budget exhausted",
            Self::NoSelectableEdge => "no selectable MCTS edge",
        };
        f.write_str(message)
    }
}

impl std::error::Error for TreeError {}

#[derive(Debug)]
struct PendingSimulation {
    path: Vec<usize>,
    virtual_loss: bool,
}

/// Single-rooted MCTS tree driven externally one leaf selection and evaluation at a time.
///
/// Memory accounting tracks `size_of::<Node>()` per node plus `size_of::<Edge>()` per edge,
/// excluding allocator overhead, the `Tree` struct itself, and pending selection paths.
#[derive(Debug)]
pub struct Tree {
    root: Box<Node>,
    capacity_bytes: usize,
    used_bytes: usize,
    pending: Vec<PendingSimulation>,
    pub(super) depth_limit: u32,
}

impl Tree {
    /// Creates a new tree with a pending root node containing `root_moves`.
    ///
    /// # Errors
    ///
    /// Returns [`TreeError::EmptyMoves`] if `root_moves` is empty, or
    /// [`TreeError::CapacityExceeded`] if the root node alone exceeds `capacity_bytes`.
    pub fn new(root_moves: &[Move], capacity_bytes: usize) -> Result<Self, TreeError> {
        if root_moves.is_empty() {
            return Err(TreeError::EmptyMoves);
        }
        let used_bytes = node_bytes(root_moves.len())?;
        if used_bytes > capacity_bytes {
            return Err(TreeError::CapacityExceeded);
        }
        Ok(Self {
            root: Box::new(Node::new(
                root_moves,
                NodeState::Pending { unexpanded: false },
            )),
            capacity_bytes,
            used_bytes,
            pending: Vec::new(),
            depth_limit: MAX_PLY,
        })
    }

    /// Borrows the current root [`Node`].
    pub fn root(&self) -> &Node {
        &self.root
    }

    /// Returns the bytes currently accounted for by all nodes and edges in the tree.
    pub fn used_bytes(&self) -> usize {
        self.used_bytes
    }

    /// Returns the maximum byte budget configured for nodes and edges.
    pub fn capacity_bytes(&self) -> usize {
        self.capacity_bytes
    }

    /// Borrows the created [`Node`] at `path` (an empty slice returns the root).
    ///
    /// # Errors
    ///
    /// Returns [`TreeError::InvalidPath`] if any edge index is out of bounds or lacks a child.
    pub fn node(&self, path: &[usize]) -> Result<&Node, TreeError> {
        let mut node = self.root();
        for &index in path {
            node = node
                .edges
                .get(index)
                .and_then(|edge| edge.child.as_deref())
                .ok_or(TreeError::InvalidPath)?;
        }
        Ok(node)
    }

    /// Descends from the root using `rule` to select one leaf.
    ///
    /// On a [`LeafKind::Collision`], any virtual losses applied during this descent are rolled
    /// back immediately. Every non-collision selection must be resolved by [`Self::evaluate`],
    /// [`Self::backup_leaf`], creating a terminal [`Child`] via [`Self::create_child`], or
    /// [`Self::cancel_leaf`]. Multiple pending PUCT evaluations may be completed in any order.
    ///
    /// # Errors
    ///
    /// Returns [`TreeError::PendingSimulation`] when mixing Gumbel selection with pending
    /// selections, [`TreeError::InvalidPuctConfig`] or [`TreeError::InvalidGumbelConfig`] if the
    /// rule configuration is invalid, [`TreeError::BudgetExhausted`] if the Gumbel budget is
    /// spent, or [`TreeError::NoSelectableEdge`] if no edge can be selected.
    pub fn select_leaf(&mut self, rule: SelectionRule<'_>) -> Result<Selection, TreeError> {
        let virtual_loss = matches!(rule, SelectionRule::Puct(_));
        if !self.pending.is_empty()
            && (!virtual_loss || self.pending.iter().any(|pending| !pending.virtual_loss))
        {
            return Err(TreeError::PendingSimulation);
        }
        if let SelectionRule::Puct(config) = rule {
            config.validate()?;
        }
        if matches!(self.root.state, NodeState::Pending { .. }) {
            return Ok(Selection {
                path: Vec::new(),
                kind: LeafKind::Collision,
            });
        }
        if let SelectionRule::Gumbel(config) = rule {
            config.validate_root(&self.root)?;
        }
        let mut path = Vec::new();
        let result = descend(&mut self.root, rule, &mut path);
        if result.is_err()
            || matches!(result, Ok(LeafKind::Collision))
            || self.pending.iter().any(|pending| pending.path == path)
        {
            if virtual_loss {
                #[cfg(feature = "invariants")]
                assert_virtual_loss_on_path(&self.root, &path);
                remove_virtual_loss(&mut self.root, &path);
            }
            return result.map(|_| Selection {
                path,
                kind: LeafKind::Collision,
            });
        }
        let kind = result?;
        self.pending.push(PendingSimulation {
            path: path.clone(),
            virtual_loss,
        });
        Ok(Selection { path, kind })
    }

    /// Creates a child node at a pending [`LeafKind::New`] edge.
    ///
    /// [`Child::Proven`], [`Child::ApproximateRepetition`], and [`Child::Draw`] nodes are backed
    /// up immediately and complete the pending selection. On error, the tree and pending selection
    /// remain unchanged so the caller may retry or call [`Self::cancel_leaf`].
    ///
    /// # Errors
    ///
    /// Returns [`TreeError::InvalidSelection`] if `path` is not pending, [`TreeError::InvalidPath`]
    /// or [`TreeError::InvalidState`] if the edge is invalid or already populated,
    /// [`TreeError::EmptyMoves`] for an empty [`Child::Pending`] slice, [`TreeError::DepthLimit`]
    /// if depth or proof distance exceeds the limit, [`TreeError::InvalidEvaluation`] for an
    /// out-of-range draw value, or [`TreeError::CapacityExceeded`] if the byte budget would be
    /// exceeded.
    pub fn create_child(&mut self, path: &[usize], child: Child<'_>) -> Result<(), TreeError> {
        self.pending_index(path)?;
        let (&index, parent_path) = path.split_last().ok_or(TreeError::InvalidPath)?;
        let edge = self
            .node(parent_path)?
            .edges
            .get(index)
            .ok_or(TreeError::InvalidPath)?;
        if edge.child.is_some() {
            return Err(TreeError::InvalidState);
        }
        if path.len() > self.depth_limit as usize {
            return Err(TreeError::DepthLimit);
        }
        let (moves, state): (&[Move], _) = match child {
            Child::Pending(moves) => {
                if moves.is_empty() {
                    return Err(TreeError::EmptyMoves);
                }
                if path.len() == self.depth_limit as usize {
                    return Err(TreeError::DepthLimit);
                }
                (moves, NodeState::Pending { unexpanded: false })
            }
            Child::Unexpanded => {
                if path.len() != self.depth_limit as usize {
                    return Err(TreeError::DepthLimit);
                }
                (&[], NodeState::Pending { unexpanded: true })
            }
            Child::Proven(proof) => {
                if proof.distance > MAX_PLY - path.len() as u32 {
                    return Err(TreeError::DepthLimit);
                }
                (&[], NodeState::Proven(proof))
            }
            Child::ApproximateRepetition(outcome) => {
                (&[], NodeState::ApproximateRepetition(outcome))
            }
            Child::Draw { value, approximate } => {
                validate_value(value)?;
                (&[], NodeState::Draw { value, approximate })
            }
        };
        let bytes = node_bytes(moves.len())?;
        if bytes > self.capacity_bytes - self.used_bytes {
            return Err(TreeError::CapacityExceeded);
        }
        let child = Box::new(Node::new(moves, state));
        let fixed_value = child.fixed_value();
        node_mut(&mut self.root, parent_path)?.edges[index].child = Some(child);
        self.used_bytes += bytes;
        if let Some(value) = fixed_value {
            self.finish(path, value)?;
        }
        Ok(())
    }

    /// Populates policy `logits` and win probability `value` on a pending node and backs up along
    /// `path`.
    ///
    /// Pass an empty `path` to evaluate the root (which does not increment edge visits). A reused
    /// expanded root may also be re-evaluated with an empty `path` while preserving edge visit
    /// statistics when no selections are pending. Unexpanded depth-limit leaves expect an empty
    /// `logits` slice. On error, the pending selection and virtual losses remain intact so the
    /// caller can retry or cancel.
    ///
    /// # Errors
    ///
    /// Returns [`TreeError::InvalidSelection`] or [`TreeError::InvalidPath`] if `path` is invalid,
    /// [`TreeError::InvalidState`] if the target node cannot be evaluated, or
    /// [`TreeError::InvalidEvaluation`] if `logits.len()` differs from the node's edge count, any
    /// logit is non-finite, or `value` is outside `0.0..=1.0`.
    pub fn evaluate(
        &mut self,
        path: &[usize],
        logits: &[f32],
        value: f32,
    ) -> Result<(), TreeError> {
        if !path.is_empty() {
            self.pending_index(path)?;
        }
        let node = self.node(path)?;
        let unexpanded = match node.state {
            NodeState::Pending { unexpanded } => unexpanded,
            NodeState::Expanded if path.is_empty() && self.pending.is_empty() => false,
            _ => return Err(TreeError::InvalidState),
        };
        validate_value(value)?;
        if logits.len() != node.edges.len() || logits.iter().any(|x| !x.is_finite()) {
            return Err(TreeError::InvalidEvaluation);
        }
        let mut probabilities = logits.to_vec();
        softmax(&mut probabilities);
        let node = node_mut(&mut self.root, path)?;
        for ((edge, &logit), policy) in node.edges.iter_mut().zip(logits).zip(probabilities) {
            edge.logit = logit;
            edge.policy = policy;
        }
        node.value = Some(value);
        node.state = if unexpanded {
            NodeState::Unexpanded
        } else {
            NodeState::Expanded
        };
        if !path.is_empty() {
            self.finish(path, value)?;
        }
        Ok(())
    }

    /// Backs up the known fixed value of a selected proven, approximate-repetition, draw, or
    /// unexpanded leaf.
    ///
    /// # Errors
    ///
    /// Returns [`TreeError::InvalidPath`] or [`TreeError::InvalidSelection`] if `path` is not a
    /// pending selection, or [`TreeError::InvalidState`] if the leaf does not have a fixed value.
    pub fn backup_leaf(&mut self, path: &[usize]) -> Result<(), TreeError> {
        let value = self
            .node(path)?
            .fixed_value()
            .ok_or(TreeError::InvalidState)?;
        self.finish(path, value)
    }

    /// Cancels a pending selection, reverting its virtual losses and freeing any pending child
    /// node allocated at the end of `path`.
    ///
    /// # Errors
    ///
    /// Returns [`TreeError::InvalidSelection`] if `path` does not match a pending selection.
    pub fn cancel_leaf(&mut self, path: &[usize]) -> Result<(), TreeError> {
        let index = self.pending_index(path)?;
        let pending = self.pending.swap_remove(index);
        if pending.virtual_loss {
            #[cfg(feature = "invariants")]
            assert_virtual_loss_on_path(&self.root, path);
            remove_virtual_loss(&mut self.root, path);
        }
        if let Some((&edge_index, parent_path)) = path.split_last() {
            let edge = &mut node_mut(&mut self.root, parent_path)?.edges[edge_index];
            if edge
                .child
                .as_ref()
                .is_some_and(|child| matches!(child.state, NodeState::Pending { .. }))
            {
                self.used_bytes -= edge.child.take().unwrap().subtree_bytes();
            }
        }
        Ok(())
    }

    /// Ranks the root edges for final selection using the given minimum visit percentage.
    pub fn rank_root_edges(&self, min_visit_ratio: u32) -> RootRanking<'_> {
        rank_root_edges(self.root(), min_visit_ratio)
    }

    /// Promotes the subtree reached by `moves` to the new root, discarding all other branches and
    /// recomputing [`Self::used_bytes`].
    ///
    /// Only [`NodeState::Expanded`] or [`NodeState::Unexpanded`] nodes may become the new root
    /// (an unexpanded leaf remains unexpanded after rerooting). Passing an empty slice keeps the
    /// current root. The new root's incoming-edge uncertainty statistic is reset to zero.
    ///
    /// # Errors
    ///
    /// Returns [`TreeError::PendingSimulation`] if any selections are pending,
    /// [`TreeError::InvalidPath`] if `moves` cannot be traversed through created children, or
    /// [`TreeError::InvalidState`] if the target node is neither expanded nor unexpanded. On
    /// error, the existing tree is left unchanged.
    pub fn reroot(&mut self, moves: &[Move]) -> Result<(), TreeError> {
        #[cfg(feature = "invariants")]
        self.validate().unwrap_or_else(|error| panic!("{error}"));
        if !self.pending.is_empty() {
            return Err(TreeError::PendingSimulation);
        }
        let mut path = Vec::with_capacity(moves.len());
        let mut node = self.root();
        for mv in moves {
            let index = node
                .edges
                .iter()
                .position(|edge| edge.mv == *mv)
                .ok_or(TreeError::InvalidPath)?;
            node = node.edges[index]
                .child
                .as_deref()
                .ok_or(TreeError::InvalidPath)?;
            path.push(index);
        }
        if !matches!(node.state, NodeState::Expanded | NodeState::Unexpanded) {
            return Err(TreeError::InvalidState);
        }
        let bytes = node.subtree_bytes();
        if let Some((&index, parent_path)) = path.split_last() {
            let mut child = node_mut(&mut self.root, parent_path)?.edges[index]
                .child
                .take()
                .unwrap();
            child.value_uncertainty_sum = 0.0;
            self.root = child;
        }
        self.used_bytes = bytes;
        #[cfg(feature = "invariants")]
        self.validate().unwrap_or_else(|error| panic!("{error}"));
        Ok(())
    }

    fn pending_index(&self, path: &[usize]) -> Result<usize, TreeError> {
        self.pending
            .iter()
            .position(|pending| pending.path == path)
            .ok_or(TreeError::InvalidSelection)
    }

    fn finish(&mut self, path: &[usize], value: f32) -> Result<(), TreeError> {
        let index = self.pending_index(path)?;
        let pending = self.pending.swap_remove(index);
        #[cfg(feature = "invariants")]
        if pending.virtual_loss {
            assert_virtual_loss_on_path(&self.root, path);
        }
        backup(&mut self.root, path, f64::from(value), pending.virtual_loss);
        Ok(())
    }
}

// 根の辺は未訪問でも含め、2手目以降は展開済みか確定済みの子から訪問済みの最善手をたどる。
pub(super) fn variation_from_edge(mut edge: &Edge) -> Vec<Move> {
    let mut pv = vec![edge.mv];
    while let Some(child) = edge.child.as_deref() {
        if !matches!(child.state, NodeState::Expanded | NodeState::Proven(_)) {
            break;
        }
        let Some(index) = child.best_edge() else {
            break;
        };
        edge = &child.edges[index];
        if edge.visits == 0 {
            break;
        }
        pv.push(edge.mv);
    }
    pv
}

fn node_bytes(num_edges: usize) -> Result<usize, TreeError> {
    num_edges
        .checked_mul(size_of::<Edge>())
        .and_then(|bytes| bytes.checked_add(size_of::<Node>()))
        .ok_or(TreeError::CapacityExceeded)
}

fn validate_value(value: f32) -> Result<(), TreeError> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        return Err(TreeError::InvalidEvaluation);
    }
    Ok(())
}

fn node_mut<'a>(root: &'a mut Node, path: &[usize]) -> Result<&'a mut Node, TreeError> {
    let mut node = root;
    for &index in path {
        node = node
            .edges
            .get_mut(index)
            .and_then(|edge| edge.child.as_deref_mut())
            .ok_or(TreeError::InvalidPath)?;
    }
    Ok(node)
}

fn descend(
    node: &mut Node,
    rule: SelectionRule<'_>,
    path: &mut Vec<usize>,
) -> Result<LeafKind, TreeError> {
    if let Some(value) = node.fixed_value() {
        return Ok(LeafKind::Value(value));
    }
    if matches!(node.state, NodeState::Pending { .. }) {
        return Ok(LeafKind::Collision);
    }
    let index = match rule {
        SelectionRule::Puct(config) => puct::select_child(node, path.is_empty(), config)?,
        SelectionRule::Gumbel(config) if path.is_empty() => config.select_root(node)?,
        SelectionRule::Gumbel(config) => config.select_interior(node)?,
    };
    let edge = &mut node.edges[index];
    if matches!(rule, SelectionRule::Puct(_)) {
        edge.virtual_loss += 1;
    }
    path.push(index);
    match edge.child.as_deref_mut() {
        Some(child) => descend(child, rule, path),
        None => Ok(LeafKind::New),
    }
}

/// 減算前に経路上の全辺の仮想損失を検査する。根から出る辺の深さを1とする。
#[cfg(feature = "invariants")]
fn assert_virtual_loss_on_path(root: &Node, path: &[usize]) {
    let mut node = root;
    for (offset, &index) in path.iter().enumerate() {
        let edge = &node.edges[index];
        let depth = offset + 1;
        assert!(
            edge.virtual_loss > 0,
            "MCTS virtual loss underflow: path={path:?}, depth={depth}, edge={index}, virtual_loss={}",
            edge.virtual_loss
        );
        if depth < path.len() {
            node = edge.child.as_deref().expect("選択済みの経路");
        }
    }
}

fn remove_virtual_loss(node: &mut Node, path: &[usize]) {
    if let Some((&index, rest)) = path.split_first() {
        let edge = &mut node.edges[index];
        edge.virtual_loss -= 1;
        if !rest.is_empty() {
            remove_virtual_loss(edge.child.as_mut().expect("選択済みの経路"), rest);
        }
    }
}

fn backup(node: &mut Node, path: &[usize], value: f64, virtual_loss: bool) -> f64 {
    let Some((&index, rest)) = path.split_first() else {
        return value;
    };
    let edge = &mut node.edges[index];
    let child = edge.child.as_mut().expect("作成済みの経路");
    let value = 1.0 - backup(child, rest, value, virtual_loss);
    child.value_uncertainty_sum += value * (1.0 - value);
    edge.visits += 1;
    edge.value_sum += value;
    if virtual_loss {
        edge.virtual_loss -= 1;
    }
    node.refresh_proof();
    value
}
