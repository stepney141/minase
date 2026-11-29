//! 根の対局を複製し、選択した経路を審判層の`Game::play`で再生する駆動部。
//!
//! 審判層の終局、1手の王駒捕獲、反復の近似、深さ上限の順に判定する。
//! 子の辺は経路の`Game::legal_moves`から作り、再生の失敗は仮想損失を戻して返す。

use std::time::{Duration, Instant};

use minase_core::{
    Color, GameResult, GameStatus, Move, MoveGenerator, Position, WinReason, move_was_attacking,
    repetition_key,
};

use super::Error;
use super::tree::{Child, LeafKind, NodeState, Outcome, Proof, SelectionRule, Tree, TreeError};
use crate::nn::Query;
use crate::search::{SearchRepetition, SearchSnapshot};

/// 成立理由を問わず、引き分けを勝率へ写す方法。
#[derive(Clone, Copy, Debug)]
pub enum DrawValue {
    /// 根の手番側から見たcpを、指定された勝率尺度で換算する。
    Game {
        /// 呼び出し側の評価関数が持つ1ロジットあたりのcp。
        cp_per_logit: f32,
    },
    /// 自己対局では引き分けの設定によらず0.5を使う。
    /// PV-MCTSの`bench`（`crate::diagnostics::bench_mcts`）も、引き分けの評価値の既定値0に当たる勝率0.5としてこの値を使う。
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

/// 評価待ちの局面、合法手、および元の駆動部へ結果を返すための経路。
///
/// 複数局から集めた依頼を[`Self::query`]で借用し、1回の推論へまとめられる。
/// 依頼は選択した駆動部へ返し、評価または取り消しを1回だけ行う。
pub struct EvaluationRequest {
    path: Vec<usize>,
    position: Box<Position>,
    moves: Vec<Move>,
}

impl EvaluationRequest {
    /// 推論器へ渡す局面と合法手を借用する。
    pub fn query(&self) -> Query<'_> {
        Query {
            position: &self.position,
            moves: &self.moves,
        }
    }

    /// 局面と合法手をキャッシュへ移すため、結果を返す経路と切り離す。
    pub(super) fn into_parts(self) -> (Vec<usize>, Box<Position>, Vec<Move>) {
        (self.path, self.position, self.moves)
    }
}

/// 1回の降下で駆動部が行った処理。
pub enum Step {
    /// 葉の評価を依頼する。根の初回評価も含む。
    Evaluate(EvaluationRequest),
    /// 既知の葉を逆伝播し、シミュレーションを1回数えた。
    BackedUp,
    /// 評価待ちの葉に衝突した。収集を終えたら保持した仮想損失を戻す。
    Collision,
    /// 木の容量が尽きた。現在の収集を終えて探索を停止する。
    Capacity,
}

/// 1局の局面、履歴、および探索木を持つ、推論器に依存しないMCTSの駆動部。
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
    /// 根の候補手から新しい探索を作る。
    ///
    /// # Errors
    /// 審判状態がない場合、または勝率尺度や木の容量が不正な場合は拒否する。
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

    /// 葉を1つ選ぶ。評価が要らない葉はその場で逆伝播する。
    ///
    /// PUCTで衝突したときは同じ収集中の後続の降下に備えて仮想損失を保持する。
    /// 収集を終えたら必ず[`Self::release_collisions`]を呼ぶ。
    ///
    /// # Errors
    /// 選択規則または木の操作が不正なら、元のエラーを保持して返す。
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
                let started = self.replay_time.map(|_| Instant::now());
                let classified = self.classify_child(&selection.path);
                if let (Some(started), Some(total)) = (started, &mut self.replay_time) {
                    *total += started.elapsed();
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

    /// 選んだ葉へネットの結果を入れる。成功したときだけ1回を数える。
    ///
    /// # Errors
    /// 依頼と異なる数のlogit、不正な勝率、または処理済みの依頼を拒否する。
    /// 失敗時は依頼を保持し、再投入または[`Self::cancel`]ができる。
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

    /// 評価を中止し、葉の仮想損失を戻す。
    ///
    /// # Errors
    /// 未完了の依頼でなければ拒否する。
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

    /// この収集で衝突した降下の仮想損失をすべて戻す。
    pub fn release_collisions(&mut self) {
        self.tree.release_collisions();
    }

    /// 探索木を参照する。Gumbelの最終手と方策目標もこの根から求める。
    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    /// 木の整合性と、未完了の選択、保持中の衝突、根の評価待ちがないことを検査する。
    ///
    /// # Panics
    /// 木の不変条件に違反するか、未完了の選択、保持中の衝突、根の評価待ちが残れば、
    /// 違反の値を含む診断でパニックする。途中の木の検査には`Tree::validate`を使う。
    #[cfg(feature = "invariants")]
    pub fn assert_finished(&self) {
        self.tree
            .validate()
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(
            self.tree.pending_count(),
            0,
            "MCTS search finished with pending selections"
        );
        assert_eq!(
            self.tree.collision_count(),
            0,
            "MCTS search finished with retained collisions"
        );
        assert!(
            !self.root_pending,
            "MCTS search finished with root_pending=true"
        );
    }

    /// この探索で完了したシミュレーション数。根の評価を1回目とする。
    pub fn simulations(&self) -> u64 {
        self.simulations
    }

    /// 根の確定値、または最善手の勝率をcpへ写す。
    ///
    /// # Errors
    /// 根が未評価、または勝率尺度が不正なら拒否する。
    pub fn score(&self, cp_per_logit: f32) -> Result<i32, Error> {
        validate_scale(cp_per_logit)?;
        let root = self.tree.root();
        if let NodeState::Proven(proof) = root.state {
            return Ok(proof.score());
        }
        let edge = root.best_edge().ok_or(TreeError::NotEvaluated)?;
        let value = root.edges[edge]
            .q()
            .or(root.value)
            .ok_or(TreeError::NotEvaluated)?;
        Ok(probability_to_score(value, cp_per_logit))
    }

    /// 履歴の差分をたどれ、根の規則と候補手が一致するときだけ木を付け替える。
    ///
    /// 各キーに一致する辺が、未展開の辺も含めて1本だけで、その辺に子がある場合に限る。
    /// 同じ局面に至る別の手ではR1の攻撃側が異なり得るため、キーだけで経路を選ばない。
    pub(super) fn reuse(
        &mut self,
        snapshot: &SearchSnapshot,
        draw: DrawValue,
    ) -> Result<bool, Error> {
        let new_game = snapshot.game().ok_or(Error::MissingGame)?;
        let probability = draw.probability(snapshot)?;
        if self.root_pending
            || self.tree.collision_count() != 0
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

    // Game::playの終局裁定を優先し、継続時だけ1手の勝ちと反復の近似を調べる。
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
                        false,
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
                approximate: false,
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
        let SearchRepetition::R1 {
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
                (true, false) => proven(Outcome::Loss, true, true),
                (false, true) => proven(Outcome::Win, true, true),
                _ => self.draw(side, true),
            },
        )
    }
}

/// 勝率を0.001〜0.999に丸め、検査済みの勝率尺度で対数オッズをcpへ写す。
pub(super) fn probability_to_score(value: f32, cp_per_logit: f32) -> i32 {
    let p = f64::from(value).clamp(0.001, 0.999);
    (f64::from(cp_per_logit) * (p / (1.0 - p)).ln()).round() as i32
}

fn proven(outcome: Outcome, repetition: bool, approximate: bool) -> NodeState {
    NodeState::Proven(Proof {
        outcome,
        distance: 0,
        repetition,
        approximate,
    })
}

#[cfg(test)]
mod tests;
