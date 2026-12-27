//! 探索の制限と持ち時間の入力。

use core::num::{NonZeroU32, NonZeroU64};

use crate::search::MAX_PLY;
use crate::search::error::SearchError;

/// 1回の有限探索に適用する制限。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct FiniteSearchLimits {
    /// 反復深化で完了を目指す最大深さ。
    pub(super) depth: Option<NonZeroU32>,
    /// 探索中に実際の着手を盤面へ適用する回数の上限。
    pub(super) nodes: Option<NonZeroU64>,
    /// 1手に使う固定時間(ms)。
    pub(super) movetime_ms: Option<NonZeroU64>,
    /// 持ち時間、加算時間、秒読みによる制限。
    pub(super) clock: Option<ClockLimits>,
}

/// Validated stopping conditions for a single search.
///
/// When multiple finite limits are combined, the search stops as soon as any limit is reached. If
/// both `movetime` and a [`ClockLimits`] clock are supplied, the soft and hard budgets each take
/// the smaller of the two. A clock without byoyomi and without `movetime` requires the opponent's
/// remaining time so the target allocation can adjust for clock imbalance; clocks with positive
/// byoyomi or paired with `movetime` do not apply that adjustment.
///
/// An infinite search ([`Self::infinite`]) has no time or node limits. It can stop on an external
/// stop request or finish naturally, for example at the maximum depth or with a proven win at
/// the root. The protocol layer is responsible for withholding the response until requested.
/// When started in ponder mode via [`crate::search::Searcher::start`], time limits remain inactive
/// until a ponderhit notification arrives.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SearchLimits {
    kind: SearchLimitKind,
}

/// 有限探索と無期限探索を排他的に表す。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SearchLimitKind {
    /// 1個以上の停止条件を持つ有限探索。
    Finite(FiniteSearchLimits),
    /// 時間とノード数の制限を持たない探索。
    Infinite,
}

impl SearchLimits {
    /// Validates and constructs limits for a finite search.
    ///
    /// # Errors
    ///
    /// Returns [`SearchError::MissingLimit`] if all arguments are `None`,
    /// [`SearchError::InvalidDepth`] if `depth` is outside `1..=MAX_PLY` (see [`MAX_PLY`]),
    /// [`SearchError::ZeroNodeLimit`] if `nodes` is `Some(0)`,
    /// [`SearchError::ZeroMoveTime`] if `movetime_ms` is `Some(0)`, or
    /// [`SearchError::MissingOpponentClock`] if `clock` has `byoyomi_ms == 0`, `movetime_ms` is
    /// `None`, and `opponent_remaining_ms` is `None`.
    pub fn new(
        depth: Option<u32>,
        nodes: Option<u64>,
        movetime_ms: Option<u64>,
        clock: Option<ClockLimits>,
    ) -> Result<Self, SearchError> {
        if depth.is_none() && nodes.is_none() && movetime_ms.is_none() && clock.is_none() {
            return Err(SearchError::MissingLimit);
        }
        let depth = depth
            .map(|depth| {
                NonZeroU32::new(depth)
                    .filter(|depth| depth.get() <= MAX_PLY)
                    .ok_or(SearchError::InvalidDepth { depth })
            })
            .transpose()?;
        let nodes = nodes
            .map(|nodes| NonZeroU64::new(nodes).ok_or(SearchError::ZeroNodeLimit))
            .transpose()?;
        let movetime_ms = movetime_ms
            .map(|milliseconds| NonZeroU64::new(milliseconds).ok_or(SearchError::ZeroMoveTime))
            .transpose()?;
        if clock.is_some_and(|clock| {
            clock.byoyomi_ms == 0 && movetime_ms.is_none() && clock.opponent_remaining_ms.is_none()
        }) {
            return Err(SearchError::MissingOpponentClock);
        }
        Ok(Self {
            kind: SearchLimitKind::Finite(FiniteSearchLimits {
                depth,
                nodes,
                movetime_ms,
                clock,
            }),
        })
    }

    /// Returns limits for an infinite search without a time or node limit.
    pub const fn infinite() -> Self {
        Self {
            kind: SearchLimitKind::Infinite,
        }
    }

    /// Returns `true` if this represents an infinite search.
    pub const fn is_infinite(self) -> bool {
        matches!(self.kind, SearchLimitKind::Infinite)
    }

    /// Returns the maximum search depth in plies, if set.
    pub const fn depth(self) -> Option<u32> {
        match self.kind {
            SearchLimitKind::Finite(limits) => match limits.depth {
                Some(depth) => Some(depth.get()),
                None => None,
            },
            SearchLimitKind::Infinite => None,
        }
    }

    /// Returns the maximum number of nodes (or MCTS simulations) to search, if set.
    pub const fn nodes(self) -> Option<u64> {
        match self.kind {
            SearchLimitKind::Finite(limits) => match limits.nodes {
                Some(nodes) => Some(nodes.get()),
                None => None,
            },
            SearchLimitKind::Infinite => None,
        }
    }

    /// Returns the fixed per-move time limit in milliseconds, if set.
    pub const fn movetime_ms(self) -> Option<u64> {
        match self.kind {
            SearchLimitKind::Finite(limits) => match limits.movetime_ms {
                Some(milliseconds) => Some(milliseconds.get()),
                None => None,
            },
            SearchLimitKind::Infinite => None,
        }
    }

    /// Returns the game-clock time control limits, if set.
    pub const fn clock(self) -> Option<ClockLimits> {
        match self.kind {
            SearchLimitKind::Finite(limits) => limits.clock,
            SearchLimitKind::Infinite => None,
        }
    }

    /// 有限探索の制限を返す。
    pub(super) fn finite(self) -> Option<FiniteSearchLimits> {
        match self.kind {
            SearchLimitKind::Finite(limits) => Some(limits),
            SearchLimitKind::Infinite => None,
        }
    }
}

/// Game-clock parameters used to compute a single-move time budget.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ClockLimits {
    /// 手番開始時の残り時間(ms)。
    pub(super) remaining_ms: u64,
    /// 相手側の残り時間(ms)。
    pub(super) opponent_remaining_ms: Option<u64>,
    /// 1手ごとの加算時間(ms)。
    pub(super) increment_ms: u64,
    /// 1手ごとの秒読み時間(ms)。
    pub(super) byoyomi_ms: u64,
    /// 秒読みつき時計の締切に残す余裕(ms)。
    pub(super) byoyomi_margin_ms: u64,
    /// [`ClockLimits::ply`]の契約に従う、初形を0とした絶対手数。
    pub(super) ply: u32,
}

impl ClockLimits {
    /// Default safety margin in milliseconds subtracted from the hard deadline on byoyomi clocks.
    pub const DEFAULT_BYOYOMI_MARGIN_MS: u64 = 30;

    /// Validates and constructs clock limits for a move.
    ///
    /// # Errors
    ///
    /// Returns [`SearchError::EmptyClock`] if `remaining_ms`, `increment_ms`, and `byoyomi_ms` are
    /// all zero.
    pub const fn new(
        remaining_ms: u64,
        increment_ms: u64,
        byoyomi_ms: u64,
        opponent_remaining_ms: Option<u64>,
        ply: u32,
    ) -> Result<Self, SearchError> {
        if remaining_ms == 0 && increment_ms == 0 && byoyomi_ms == 0 {
            return Err(SearchError::EmptyClock);
        }
        Ok(Self {
            remaining_ms,
            opponent_remaining_ms,
            increment_ms,
            byoyomi_ms,
            byoyomi_margin_ms: Self::DEFAULT_BYOYOMI_MARGIN_MS,
            ply,
        })
    }

    /// Sets the safety margin in milliseconds reserved before the deadline on clocks with positive
    /// byoyomi (when not combined with `movetime`, `depth`, or `nodes`).
    ///
    /// The margin is subtracted from `remaining_ms + byoyomi_ms`, floored at 1 ms.
    pub const fn with_byoyomi_margin_ms(mut self, milliseconds: u64) -> Self {
        self.byoyomi_margin_ms = milliseconds;
        self
    }

    /// Returns the byoyomi deadline safety margin in milliseconds configured via
    /// [`Self::with_byoyomi_margin_ms`].
    pub const fn byoyomi_margin_ms(self) -> u64 {
        self.byoyomi_margin_ms
    }

    /// Returns the side to move's remaining time at the start of the turn, in milliseconds.
    pub const fn remaining_ms(self) -> u64 {
        self.remaining_ms
    }

    /// Returns the opponent's remaining time in milliseconds, if supplied.
    pub const fn opponent_remaining_ms(self) -> Option<u64> {
        self.opponent_remaining_ms
    }

    /// Returns the per-move Fischer increment in milliseconds.
    pub const fn increment_ms(self) -> u64 {
        self.increment_ms
    }

    /// Returns the per-move byoyomi allowance in milliseconds.
    pub const fn byoyomi_ms(self) -> u64 {
        self.byoyomi_ms
    }

    // 理由は `docs/adr/estimate-moves-to-go-from-ply.md` と
    // `docs/adr/scale-only-the-byoyomi-term-in-the-opening.md` にある。
    /// Returns the absolute ply count of the root position, with the starting position at `0`.
    ///
    /// Protocol adapters pass [`crate::protocol::Engine::ply`], computed as
    /// `(SFEN next move number - 1)` plus applied moves. Time management uses this explicit ply
    /// count to estimate remaining moves and opening scaling rather than inferring it from search
    /// history length.
    pub const fn ply(self) -> u32 {
        self.ply
    }
}
