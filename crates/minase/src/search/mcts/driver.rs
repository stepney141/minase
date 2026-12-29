//! Evaluator-independent MCTS driver that replays selected paths through [`minase_core::Game`].
//!
//! Each newly reached leaf is classified in order by game adjudication ([`minase_core::Game::play`]),
//! one-ply capture of the opponent's last royal piece, repetition approximation, and tree depth
//! limit. Child edges are populated from [`minase_core::Game::legal_moves`], and any replay error
//! rolls back virtual losses before returning.

use std::time::{Duration, Instant};

use minase_core::{
    Color, GameResult, GameStatus, Move, MoveGenerator, Position, WinReason, move_was_attacking,
    repetition_key,
};

use super::Error;
use super::tree::{
    Child, LeafKind, NodeState, Outcome, Proof, RootRanking, SelectionRule, Tree, TreeError,
};
use crate::nn::Query;
use crate::search::{SearchRepetition, SearchSnapshot};

/// Policy for converting draw outcomes into win probabilities regardless of draw reason.
#[derive(Clone, Copy, Debug)]
pub enum DrawValue {
    /// Converts the root side to move's centipawn draw value using the given logit scale.
    Game {
        /// Centipawns per logit for the active evaluation model.
        cp_per_logit: f32,
    },
    // PV-MCTS の `bench`（`crate::diagnostics::bench_mcts`）も、引き分け評価値の既定値 0 に
    // 対応する勝率 0.5 としてこの値を使う。
    /// Uses a fixed draw win probability of `0.5` regardless of the configured draw score
    /// (used for self-play and neutral-draw benchmarks).
    SelfPlay,
}

impl DrawValue {
    fn probability(self, snapshot: &SearchSnapshot) -> Result<f32, Error> {
        match self {
            Self::SelfPlay => Ok(0.5),
            Self::Game { cp_per_logit } => {
                validate_scale(cp_per_logit)?;
                Ok((1.0
                    / (1.0 + (-f64::from(snapshot.draw_value()) / f64::from(cp_per_logit)).exp()))
                    as f32)
            }
        }
    }
}

pub(super) fn validate_scale(scale: f32) -> Result<(), Error> {
    if !scale.is_finite() || scale <= 0.0 {
        return Err(Error::InvalidScale);
    }
    Ok(())
}

/// Pending leaf position, legal moves, and tree path awaiting neural-network evaluation.
///
/// Requests gathered from one or more [`Driver`] instances can be borrowed via [`Self::query`]
/// for a single batched inference call. A request is identified by its path in the tree.
/// Resolve it on its originating driver through [`Driver::evaluate`] or [`Driver::cancel`].
/// Do not reuse it after either operation succeeds: a later request can use the same path.
pub struct EvaluationRequest {
    path: Vec<usize>,
    position: Box<Position>,
    moves: Vec<Move>,
}

impl EvaluationRequest {
    /// Borrows this request's position and legal moves as a neural-network [`Query`].
    pub fn query(&self) -> Query<'_> {
        Query {
            position: &self.position,
            moves: &self.moves,
        }
    }

    // 局面と合法手をキャッシュへ移すため、結果を返す経路と切り離す。
    pub(super) fn into_parts(self) -> (Vec<usize>, Box<Position>, Vec<Move>) {
        (self.path, self.position, self.moves)
    }
}

/// Outcome of a single [`Driver::select_leaf`] descent step.
pub enum Step {
    /// A leaf (including the unevaluated root) requires neural-network evaluation.
    Evaluate(EvaluationRequest),
    /// A known terminal or unexpanded leaf was backed up immediately and counted as one simulation.
    BackedUp,
    /// Descent collided with an already pending leaf; flush pending evaluations before continuing.
    Collision,
    /// Tree memory capacity was exhausted; stop collecting further leaves.
    Capacity,
}

/// Evaluator-independent MCTS driver owning a single game's snapshot, history, and search [`Tree`].
pub struct Driver {
    snapshot: SearchSnapshot,
    tree: Tree,
    draw_probability: f32,
    simulations: u64,
    root_evaluated: bool,
    root_pending: bool,
    replay_time: Option<Duration>,
}

impl Driver {
    /// Creates a new driver for `snapshot` with a tree budget of `capacity_bytes`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::MissingGame`] if `snapshot` does not carry a [`minase_core::Game`],
    /// [`Error::InvalidScale`] if `draw` specifies a non-positive or non-finite `cp_per_logit`, or
    /// [`Error::Tree`] if the root node does not fit within `capacity_bytes`.
    pub fn new(
        snapshot: SearchSnapshot,
        capacity_bytes: usize,
        draw: DrawValue,
    ) -> Result<Self, Error> {
        snapshot.game().ok_or(Error::MissingGame)?;
        let draw_probability = draw.probability(&snapshot)?;
        let tree = Tree::new(snapshot.root_moves(), capacity_bytes)?;
        Ok(Self {
            snapshot,
            tree,
            draw_probability,
            simulations: 0,
            root_evaluated: false,
            root_pending: false,
            replay_time: None,
        })
    }

    pub(super) fn start_replay_timing(&mut self) {
        self.replay_time = Some(Duration::ZERO);
    }

    pub(super) fn finish_replay_timing(&mut self) -> Duration {
        self.replay_time.take().expect("replay timing was started")
    }

    /// Selects one leaf according to `rule`, backing up terminal or already known leaves in place.
    ///
    /// # Errors
    ///
    /// Returns [`Error`] if `rule` is misconfigured, the tree state rejects selection, or game
    /// replay along the chosen path fails.
    pub fn select_leaf(&mut self, rule: SelectionRule<'_>) -> Result<Step, Error> {
        if !self.root_evaluated {
            if self.root_pending {
                return Ok(Step::Collision);
            }
            self.root_pending = true;
            return Ok(Step::Evaluate(EvaluationRequest {
                path: Vec::new(),
                position: Box::new(self.snapshot.position().clone()),
                moves: self.tree.root().edges.iter().map(|edge| edge.mv).collect(),
            }));
        }
        let selection = self.tree.select_leaf(rule)?;
        match selection.kind {
            LeafKind::Collision => Ok(Step::Collision),
            LeafKind::Value(_) => {
                self.tree.backup_leaf(&selection.path)?;
                self.simulations += 1;
                Ok(Step::BackedUp)
            }
            LeafKind::New => {
                #[expect(
                    clippy::disallowed_methods,
                    reason = "有効なときだけPV-MCTSの経路再生を計時する"
                )]
                let started = self.replay_time.map(|_| Instant::now());
                let classified = self.classify_child(&selection.path);
                if let (Some(started), Some(total)) = (started, &mut self.replay_time) {
                    #[expect(
                        clippy::disallowed_methods,
                        reason = "PV-MCTSの経路再生の所要時間を集計する"
                    )]
                    let elapsed = started.elapsed();
                    *total += elapsed;
                }
                let (position, moves, state) = match classified {
                    Ok(child) => child,
                    Err(error) => {
                        self.tree.cancel_leaf(&selection.path)?;
                        return Err(error);
                    }
                };
                let child = match state {
                    NodeState::Pending { unexpanded: false } => Child::Pending(&moves),
                    NodeState::Pending { unexpanded: true } => Child::Unexpanded,
                    NodeState::Proven(proof) => Child::Proven(proof),
                    NodeState::ApproximateRepetition(outcome) => {
                        Child::ApproximateRepetition(outcome)
                    }
                    NodeState::Draw { value, approximate } => Child::Draw { value, approximate },
                    _ => unreachable!("a new child is pending or terminal"),
                };
                if let Err(error) = self.tree.create_child(&selection.path, child) {
                    self.tree.cancel_leaf(&selection.path)?;
                    return if error == TreeError::CapacityExceeded {
                        Ok(Step::Capacity)
                    } else {
                        Err(error.into())
                    };
                }
                if matches!(state, NodeState::Pending { .. }) {
                    Ok(Step::Evaluate(EvaluationRequest {
                        path: selection.path,
                        position: Box::new(position),
                        moves,
                    }))
                } else {
                    self.simulations += 1;
                    Ok(Step::BackedUp)
                }
            }
        }
    }

    /// Supplies neural-network `logits` and win probability `value` for a pending `request`.
    ///
    /// Increments the simulation counter only on success. Invalid evaluation data leaves the
    /// request pending so the caller may retry or abort it via [`Self::cancel`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::Tree`] if no request is pending at the request's path, `logits` has the
    /// wrong length or contains non-finite values, or `value` is not in `0.0..=1.0`.
    pub fn evaluate(
        &mut self,
        request: &EvaluationRequest,
        logits: &[f32],
        value: f32,
    ) -> Result<(), Error> {
        self.evaluate_path(&request.path, logits, value)
    }

    pub(super) fn evaluate_path(
        &mut self,
        path: &[usize],
        logits: &[f32],
        value: f32,
    ) -> Result<(), Error> {
        if path.is_empty() && !self.root_pending {
            return Err(TreeError::InvalidSelection.into());
        }
        self.tree.evaluate(path, logits, value)?;
        if path.is_empty() {
            self.root_pending = false;
            self.root_evaluated = true;
        }
        self.simulations += 1;
        Ok(())
    }

    /// Aborts a pending `request` and reverts its virtual losses and any pending child allocation.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Tree`] with [`TreeError::InvalidSelection`] if no request is pending at
    /// the request's path.
    pub fn cancel(&mut self, request: &EvaluationRequest) -> Result<(), Error> {
        self.cancel_path(&request.path)
    }

    pub(super) fn cancel_path(&mut self, path: &[usize]) -> Result<(), Error> {
        if path.is_empty() {
            if !self.root_pending {
                return Err(TreeError::InvalidSelection.into());
            }
            self.root_pending = false;
        } else {
            self.tree.cancel_leaf(path)?;
        }
        Ok(())
    }

    /// Borrows the underlying search [`Tree`] (also used to compute Gumbel actions and policy
    /// targets from the root).
    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    /// 木の整合性と、未完了の選択や根の評価待ちがないことを検査する。
    ///
    /// # Panics
    /// 木の不変条件に違反するか、未完了の選択または根の評価待ちが残れば、
    /// 違反の値を含む診断でパニックする。途中の木の検査には`Tree::validate`を使う。
    #[cfg(feature = "invariants")]
    #[doc(hidden)]
    pub fn assert_finished(&self) {
        self.tree
            .validate()
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(
            self.tree.pending_count(),
            0,
            "MCTS search finished with pending selections"
        );
        assert!(
            !self.root_pending,
            "MCTS search finished with root_pending=true"
        );
    }

    /// Returns the number of completed simulations in this search, counting the root evaluation as
    /// simulation `1`.
    pub fn simulations(&self) -> u64 {
        self.simulations
    }

    /// 履歴の差分をたどれ、根の規則と候補手が一致するときだけ木を付け替える。
    ///
    /// 各キーに一致する辺が、未展開の辺も含めて1本だけで、その辺に子がある場合に限る。
    /// 同じ局面に至る別の手ではrepetition:fourfold-drawの攻撃側が異なり得るため、キーだけで経路を選ばない。
    /// 展開済みの節点だけを新しい根にし、深さ上限に達した既存の`Unexpanded`葉や反復近似の葉は
    /// 持ち越しで根へ近づいても再分類せず固定値のまま保つ。
    pub(super) fn reuse(
        &mut self,
        snapshot: &SearchSnapshot,
        draw: DrawValue,
    ) -> Result<bool, Error> {
        let new_game = snapshot.game().ok_or(Error::MissingGame)?;
        let probability = draw.probability(snapshot)?;
        if self.root_pending
            || snapshot.rules() != self.snapshot.rules()
            || snapshot.repetition().rule() != self.snapshot.repetition().rule()
            || probability.to_bits() != self.draw_probability.to_bits()
            || !snapshot
                .history_keys()
                .starts_with(self.snapshot.history_keys())
        {
            return Ok(false);
        }
        // 根の手番が変わると非中立の引き分けの価値も反転する。逆伝播済みのQは使えない。
        if probability != 0.5
            && snapshot.position().side_to_move() != self.snapshot.position().side_to_move()
        {
            return Ok(false);
        }
        let mut position = self.snapshot.position().clone();
        let mut node = self.tree.root();
        let mut moves = Vec::new();
        for &key in &snapshot.history_keys()[self.snapshot.history_keys().len()..] {
            let mut matching = node.edges.iter().filter_map(|edge| {
                let mut next = position.clone();
                next.make_move_unchecked(edge.mv, snapshot.rules());
                (repetition_key(snapshot.repetition().rule(), &next) == key).then_some((edge, next))
            });
            let Some((edge, next)) = matching.next() else {
                return Ok(false);
            };
            if matching.next().is_some() {
                return Ok(false);
            }
            let Some(child) = edge.child.as_deref() else {
                return Ok(false);
            };
            moves.push(edge.mv);
            node = child;
            position = next;
        }
        if position != *snapshot.position()
            || node.state != NodeState::Expanded
            || node.edges.len() != snapshot.root_moves().len()
            || node
                .edges
                .iter()
                .any(|edge| !snapshot.root_moves().contains(&edge.mv))
        {
            return Ok(false);
        }
        let mut game = self
            .snapshot
            .game()
            .expect("Driver requires a game")
            .clone();
        for &mv in &moves {
            if !matches!(game.play(mv), Ok(GameStatus::Ongoing)) {
                return Ok(false);
            }
        }
        if !game.same_state(new_game) {
            return Ok(false);
        }
        if self.tree.reroot(&moves).is_err() {
            return Ok(false);
        }
        self.snapshot = snapshot.clone();
        self.simulations = 0;
        self.root_evaluated = false;
        Ok(true)
    }

    // Game::playの終局裁定を優先し、継続時だけ1手先の王駒捕獲と反復の近似を順に調べる。
    // 設計判断は`docs/adr/adjudicate-mcts-leaves-by-the-referee-and-keep-repetition-approximations-unproven.md`にある。
    fn classify_child(&self, path: &[usize]) -> Result<(Position, Vec<Move>, NodeState), Error> {
        let mut game = self
            .snapshot
            .game()
            .expect("Driver requires a game")
            .clone();
        let mut played = Vec::with_capacity(path.len());
        let mut node = self.tree.root();
        for (depth, &index) in path.iter().enumerate() {
            let edge = node.edges.get(index).ok_or(TreeError::InvalidPath)?;
            played.push(edge.mv);
            if depth + 1 < path.len() {
                node = edge.child.as_deref().ok_or(TreeError::InvalidPath)?;
            }
        }
        let mut keys = Vec::with_capacity(path.len());
        for (depth, &mv) in played.iter().enumerate() {
            keys.push(repetition_key(
                self.snapshot.repetition().rule(),
                game.position(),
            ));
            let status = game.play(mv).map_err(|source| Error::Replay {
                path: played.clone(),
                ply: depth + 1,
                source,
            })?;
            if let GameStatus::Finished(result) = status {
                if depth + 1 < played.len() {
                    return Err(Error::PrematureTerminal {
                        path: played,
                        ply: depth + 1,
                        result,
                    });
                }
                let state = match result {
                    GameResult::Win { winner, reason } => proven(
                        if winner == game.position().side_to_move() {
                            Outcome::Win
                        } else {
                            Outcome::Loss
                        },
                        reason == WinReason::Repetition,
                    ),
                    GameResult::Draw { .. } => self.draw(game.position().side_to_move(), false),
                };
                return Ok((game.position().clone(), Vec::new(), state));
            }
        }
        let position = game.position().clone();
        // 深さ上限では距離1の確定を作らず、反復でなければネットの評価に回す。
        let state = if path.len() < self.tree.depth_limit as usize && game.can_capture_last_royal()
        {
            NodeState::Proven(Proof {
                outcome: Outcome::Win,
                distance: 1,
                repetition: false,
            })
        } else if let Some(state) = self.repetition(&position, &keys, &played) {
            state
        } else if path.len() == self.tree.depth_limit as usize {
            NodeState::Pending { unexpanded: true }
        } else {
            return Ok((
                position,
                game.legal_moves(),
                NodeState::Pending { unexpanded: false },
            ));
        };
        Ok((position, Vec::new(), state))
    }

    fn draw(&self, side: Color, approximate: bool) -> NodeState {
        NodeState::Draw {
            value: if side == self.snapshot.position().side_to_move() {
                self.draw_probability
            } else {
                1.0 - self.draw_probability
            },
            approximate,
        }
    }

    fn history_before_root(&self) -> &[u64] {
        let history = self.snapshot.history_keys();
        &history[..history.len().saturating_sub(1)]
    }

    // 探索経路上または根より前の履歴との2回目の出現で打ち切り、規則repetition:fourfold-draw（`docs/rules/chu-shogi.md`第31条）で
    // 直近の出現から一方だけが連続攻撃していれば未確定の`ApproximateRepetition`を返す。
    fn repetition(&self, position: &Position, keys: &[u64], moves: &[Move]) -> Option<NodeState> {
        let key = repetition_key(self.snapshot.repetition().rule(), position);
        let path_match = keys.iter().rposition(|&past| past == key);
        let history_match = if path_match.is_none() {
            self.history_before_root()
                .iter()
                .rposition(|&past| past == key)
        } else {
            None
        };
        if path_match.is_none() && history_match.is_none() {
            return None;
        }
        let SearchRepetition::FourfoldDraw {
            consecutive_attacking_moves,
        } = self.snapshot.repetition()
        else {
            return Some(self.draw(position.side_to_move(), true));
        };
        let mut attackers = [true; 2];
        let start = if let Some(index) = path_match {
            index
        } else {
            let plies = self.snapshot.history_keys().len() - 1 - history_match.unwrap();
            let last_mover = self.snapshot.position().side_to_move().opposite();
            for color in Color::ALL {
                let count = plies / 2 + usize::from(plies % 2 == 1 && color == last_mover);
                attackers[color.index()] =
                    count <= consecutive_attacking_moves[color.index()] as usize;
            }
            0
        };
        let generator = MoveGenerator::new(self.snapshot.rules());
        let mut replay = self.snapshot.position().clone();
        for (index, &mv) in moves.iter().enumerate() {
            let mover = replay.side_to_move();
            replay.make_move_unchecked(mv, self.snapshot.rules());
            if index >= start {
                attackers[mover.index()] &= move_was_attacking(&replay, &generator, mover, mv);
            }
            if attackers == [false; 2] {
                break;
            }
        }
        let side = position.side_to_move();
        Some(
            match (attackers[side.index()], attackers[side.opposite().index()]) {
                (true, false) => NodeState::ApproximateRepetition(Outcome::Loss),
                (false, true) => NodeState::ApproximateRepetition(Outcome::Win),
                _ => self.draw(side, true),
            },
        )
    }
}

impl RootRanking<'_> {
    /// Converts the root's proven outcome or the highest-ranked edge's mean win probability
    /// into a centipawn score. An unvisited first edge uses the root's network value.
    ///
    /// Non-proven scores are clamped to `±28,999` (matching [`crate::search::DRAW_VALUE_LIMIT`])
    /// so they never enter the reserved repetition or mate score bands.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidScale`] if `cp_per_logit` is not finite and positive, or
    /// [`Error::Tree`] with [`TreeError::NotEvaluated`] if the root has no evaluated candidate.
    pub fn score(&self, cp_per_logit: f32) -> Result<i32, Error> {
        validate_scale(cp_per_logit)?;
        let root = self.root();
        if let NodeState::Proven(proof) = root.state {
            return Ok(proof.score());
        }
        let edge = self.edges().next().ok_or(TreeError::NotEvaluated)?;
        let value = edge.q().or(root.value).ok_or(TreeError::NotEvaluated)?;
        Ok(probability_to_score(value, cp_per_logit))
    }
}

/// 勝率を0.001〜0.999に丸め、検査済みの勝率尺度で対数オッズをcpへ写して通常評価値帯（±EVALUATION_LIMIT）に丸める。
pub(super) fn probability_to_score(value: f32, cp_per_logit: f32) -> i32 {
    let p = f64::from(value).clamp(0.001, 0.999);
    let limit = f64::from(crate::eval::nnue::EVALUATION_LIMIT);
    (f64::from(cp_per_logit) * (p / (1.0 - p)).ln())
        .round()
        .clamp(-limit, limit) as i32
}

fn proven(outcome: Outcome, repetition: bool) -> NodeState {
    NodeState::Proven(Proof {
        outcome,
        distance: 0,
        repetition,
    })
}

#[cfg(test)]
mod tests;
