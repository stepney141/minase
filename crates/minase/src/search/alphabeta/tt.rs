//! 探索局面の置換表。
//!
//! 1エントリは2個の64ビット原子値からなる。`critical`は検証キーと探索値を持ち、
//! `advisory`は記録手、世代、および補正前の静的評価を持つ。
//! 探索値なしの記録は静的評価だけを持ち、探索値、境界の種類、深さ、および記録手を持たない。
//!
//! `advisory`は検証キーと同じ原子操作では読まれない。このため、並行書き込みでは
//! 記録手と静的評価が別の局面の値になり得る。Stockfishと同じ近似として許容し、
//! 記録手は合法性を確認してから使う。

use core::mem::size_of;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::fmt;

#[cfg(not(target_has_atomic = "64"))]
compile_error!("the transposition table requires 64-bit atomic integers");

use minase_core::Square;
use minase_core::mv::Move;

use crate::search::{MATE_THRESHOLD, MAX_PLY};

/// Default transposition table capacity in MiB.
pub const DEFAULT_SIZE_MB: usize = 256;

/// Errors returned when constructing or resizing a [`TranspositionTable`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TranspositionTableError {
    /// Requested capacity was zero MiB.
    Empty,
    /// Converting MiB to bytes overflowed `usize`.
    SizeOverflow,
    /// Allocating the backing entry buffer failed.
    AllocationFailed,
}

impl fmt::Display for TranspositionTableError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Empty => "transposition table size must be positive",
            Self::SizeOverflow => "transposition table size overflow",
            Self::AllocationFailed => "transposition table allocation failed",
        })
    }
}

impl std::error::Error for TranspositionTableError {}

/// 格納された評価値と探索窓の関係。
/// 探索値なしの印がない場合、0は空エントリの目印に予約する。
#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Bound {
    /// 窓内で確定した正確な値。
    Exact = 1,
    /// ベータカットによる下界。
    Lower = 2,
    /// 窓を下回った上界。
    Upper = 3,
}

/// `critical`の検証キーはbit 0..=31に置く。
pub(super) const CRITICAL_KEY_SHIFT: u32 = 0;
/// `critical`の検証キーマスク。
pub(super) const CRITICAL_KEY_MASK: u64 = 0xffff_ffff << CRITICAL_KEY_SHIFT;
/// `critical`の評価値はbit 32..=47に置く。
pub(super) const CRITICAL_SCORE_SHIFT: u32 = 32;
/// `critical`の評価値マスク。
pub(super) const CRITICAL_SCORE_MASK: u64 = 0xffff << CRITICAL_SCORE_SHIFT;
/// `critical`の深さはbit 48..=55に置く。
pub(super) const CRITICAL_DEPTH_SHIFT: u32 = 48;
/// `critical`の深さマスク。
pub(super) const CRITICAL_DEPTH_MASK: u64 = 0xff << CRITICAL_DEPTH_SHIFT;
/// `critical`のバウンドはbit 56..=57に置く。
pub(super) const CRITICAL_BOUND_SHIFT: u32 = 56;
/// `critical`のバウンドマスク。
pub(super) const CRITICAL_BOUND_MASK: u64 = 0b11 << CRITICAL_BOUND_SHIFT;
/// `critical`のPVの印はbit 58に置く。
pub(super) const CRITICAL_PV_SHIFT: u32 = 58;
/// `critical`のPVの印のマスク。
pub(super) const CRITICAL_PV_MASK: u64 = 1 << CRITICAL_PV_SHIFT;
/// `critical`の探索値なしの印はbit 59に置く。
pub(super) const CRITICAL_NO_VALUE_SHIFT: u32 = 59;
/// `critical`の探索値なしの印のマスク。
pub(super) const CRITICAL_NO_VALUE_MASK: u64 = 1 << CRITICAL_NO_VALUE_SHIFT;
/// `critical`の予約領域はbit 60..=63に置き、常に0にする。
pub(super) const CRITICAL_RESERVED_MASK: u64 = 0b1111 << 60;

/// `advisory`の指し手はbit 0..=24に置く。
pub(super) const ADVISORY_MOVE_SHIFT: u32 = 0;
/// `advisory`の指し手マスク。
pub(super) const ADVISORY_MOVE_MASK: u64 = 0x01ff_ffff << ADVISORY_MOVE_SHIFT;
/// `advisory`の世代はbit 25..=32に置く。
pub(super) const ADVISORY_GENERATION_SHIFT: u32 = 25;
/// `advisory`の世代マスク。
pub(super) const ADVISORY_GENERATION_MASK: u64 = 0xff << ADVISORY_GENERATION_SHIFT;
/// `advisory`の補正前の静的評価はbit 33..=48に置く。
pub(super) const ADVISORY_STATIC_EVAL_SHIFT: u32 = 33;
/// `advisory`の補正前の静的評価マスク。
pub(super) const ADVISORY_STATIC_EVAL_MASK: u64 = 0xffff << ADVISORY_STATIC_EVAL_SHIFT;
/// `advisory`の予約領域はbit 49..=63に置き、常に0にする。
pub(super) const ADVISORY_RESERVED_MASK: u64 = 0x7fff << 49;
/// 指し手25ビットがすべて1の「手なし」符号。
pub(super) const NO_MOVE: u32 = 0x01ff_ffff;
/// 静的評価の「なし」を表す、評価関数の出力範囲外の符号。
pub(super) const NO_STATIC_EVAL: i16 = i16::MIN;

/// 置換表の1エントリ。2個の64ビット原子値で厳密に16バイトを占める。
#[repr(C)]
struct Entry {
    /// 検証キー、探索値、PVの印、探索値なしの印、および予約領域。
    critical: AtomicU64,
    /// 指し手、世代、補正前の静的評価、および予約領域。
    advisory: AtomicU64,
}

impl Entry {
    /// 空エントリ。`critical`の探索値なしの印が0で、バウンド0が未使用の目印になる。
    fn empty() -> Self {
        Self {
            critical: AtomicU64::new(0),
            advisory: AtomicU64::new(0),
        }
    }
}

const _: () = assert!(size_of::<Entry>() == 16);

/// `critical`から取り出した探索値。
#[derive(Clone, Copy)]
struct CriticalValue {
    /// 格納形式の評価値。
    score: i16,
    /// 探索した残り深さ。
    depth: u8,
    /// 評価値と探索窓の関係。
    bound: Bound,
}

/// `critical`から取り出した項目。
struct CriticalFields {
    /// 局面キーの上位32ビットによる照合キー。
    key: u32,
    /// 探索値なしの記録では`None`。
    value: Option<CriticalValue>,
    /// 主変化の木に属するノードとして保存した印。
    is_pv: bool,
}

/// 置換表に保存された探索値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TtValue {
    /// 現在の手数基準へ戻した評価値。
    pub(crate) score: i32,
    /// 格納時の残り深さ。
    pub(crate) depth: u8,
    /// 評価値と探索窓の関係。
    pub(crate) bound: Bound,
}

/// 置換表の照合に成功したエントリの内容。
///
/// [`value`](Self::value)が`None`なら、補正前の静的評価だけを持つ探索値なしの記録である。
/// この記録は探索値、境界の種類、深さ、および記録手を持たない。
/// `best_move`と`static_eval`は検証キーと別の原子語にあるため、並行書き込みでは
/// 別の局面の値になり得る。これはStockfishと同じ近似である。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hit {
    /// 手順序付けに使う助言手。
    ///
    /// 記録手の有無は[`super::searcher::Searcher::negamax`]の内部反復減深の判断にも使う。
    /// 並行書込み時は検証キーおよび評価値と同じ格納操作に由来する保証がない。
    /// 合法手であることを確認してから着手に使い、枝刈りのための捕獲手かの判定にも使ってよい。
    pub(crate) best_move: Option<Move>,
    /// 補正前の静的評価。詰み距離の変換は適用しない。
    pub(crate) static_eval: Option<i32>,
    /// 評価値、深さ、および境界の種類。探索値なしの記録では`None`。
    pub(crate) value: Option<TtValue>,
    /// 主変化の木に属するノードとして保存した印。
    pub(crate) is_pv: bool,
}

/// Direct-mapped transposition table storing one 16-byte lock-free entry per slot.
///
/// Capacity is specified in MiB and rounded down to the largest power-of-two number of entries
/// that fits within the requested budget. Do not call [`resize`](Self::resize) while a search is
/// concurrently accessing the table.
///
/// # Example
///
/// ```
/// use minase::search::{TranspositionTable, TranspositionTableError};
///
/// assert!(matches!(
///     TranspositionTable::new(0),
///     Err(TranspositionTableError::Empty)
/// ));
///
/// let mut tt = TranspositionTable::new(1)?;
/// tt.resize(2)?;
/// tt.clear();
/// # Ok::<(), TranspositionTableError>(())
/// ```
pub struct TranspositionTable {
    /// エントリの配列。長さは2の冪。
    entries: Vec<Entry>,
    /// 局面キーからスロット番号を取り出すビットマスク。
    mask: usize,
    /// 現在の探索の世代。
    generation: AtomicU8,
    /// 作成または消去の後に探索で使われたか。未使用なら消去を省く。
    used: AtomicBool,
}

impl TranspositionTable {
    /// Allocates an empty transposition table within `size_mb` MiB.
    ///
    /// # Errors
    ///
    /// Returns [`TranspositionTableError::Empty`] if `size_mb == 0`,
    /// [`TranspositionTableError::SizeOverflow`] if `size_mb * 1_048_576` overflows `usize`, or
    /// [`TranspositionTableError::AllocationFailed`] if memory allocation fails.
    pub fn new(size_mb: usize) -> Result<Self, TranspositionTableError> {
        let entry_count = entry_count(size_mb)?;
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(entry_count)
            .map_err(|_| TranspositionTableError::AllocationFailed)?;
        entries.resize_with(entry_count, Entry::empty);
        Ok(Self {
            entries,
            mask: entry_count - 1,
            generation: AtomicU8::new(0),
            used: AtomicBool::new(false),
        })
    }

    /// Empties all entries and resets the generation counter.
    ///
    /// This is a no-op if no search has written to the table since creation or the previous clear,
    /// avoiding unnecessary full-buffer zeroing on repeated `usinewgame` calls before the first
    /// search.
    pub fn clear(&mut self) {
        if !*self.used.get_mut() {
            return;
        }
        for entry in &mut self.entries {
            *entry = Entry::empty();
        }
        *self.generation.get_mut() = 0;
        *self.used.get_mut() = false;
    }

    /// Reallocates an idle transposition table to `size_mb` MiB.
    ///
    /// # Errors
    ///
    /// Fails with the same [`TranspositionTableError`] conditions as [`Self::new`], leaving the
    /// existing table untouched on error.
    pub fn resize(&mut self, size_mb: usize) -> Result<(), TranspositionTableError> {
        let replacement = Self::new(size_mb)?;
        *self = replacement;
        Ok(())
    }

    /// 新しい探索の開始を記録し、既存エントリを置換候補として古びさせる。
    pub(super) fn new_search(&self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
        self.used.store(true, Ordering::Relaxed);
    }

    /// 探索と同じキーと照合処理で、表示対象局面の項目を読み取る。
    pub(crate) fn inspect(&self, position: &minase_core::Position, ply: u32) -> Option<Hit> {
        self.probe(crate::search::snapshot::search_key(position), ply)
    }

    /// 局面キーに対応するエントリを照合して返す。
    ///
    /// 照合対象は探索値、探索値なしの印、およびPVの印である。
    /// [`Hit::best_move`]と[`Hit::static_eval`]は別の原子語にある助言値であり、
    /// 呼出し側は記録手と合法手との一致を検証して使う。
    pub(super) fn probe(&self, key: u64, ply: u32) -> Option<Hit> {
        let entry = &self.entries[key as usize & self.mask];
        let critical = entry.critical.load(Ordering::Acquire);
        let fields = unpack_critical(critical)?;
        if fields.key != verification_key(key) {
            return None;
        }
        let advisory = entry.advisory.load(Ordering::Relaxed);
        let static_eval = unpack_advisory_static_eval(advisory);
        let (best_move, value) = match fields.value {
            Some(value) => (
                unpack_move(unpack_advisory_move(advisory))?,
                Some(TtValue {
                    score: score_from_tt(value.score, ply),
                    depth: value.depth,
                    bound: value.bound,
                }),
            ),
            None => (None, None),
        };
        Some(Hit {
            best_move,
            static_eval,
            value,
            is_pv: fields.is_pv,
        })
    }

    /// 探索結果をエントリへ書き込む。
    ///
    /// 空スロットには常に書き、同一検証キーでは世代を問わず既存以上の深さだけを書き込む。
    /// 浅い結果を拒否したときは世代も変えず、同深さならバウンドを問わず後の書き込みを採る。
    /// 異なる検証キーでは、過去世代または既存より深い結果だけが置き換える。
    /// 同一キーの深さ制限は、静止探索の深さ0の記録が通常探索の深い記録を消すことを防ぐ。
    /// 理由は`docs/adr/probe-the-tt-before-the-qsearch-stand-pat-and-blend-fail-highs-toward-beta.md`にある。
    /// 静止探索の結果は、β以上なら下界、それ以外は上界として保存し、正確な値は保存しない
    /// （Stockfish src/search.cpp:1908-1909）。
    /// `static_eval`は補正前の静的評価であり、詰み距離の変換を適用しない。
    /// `is_pv`はPVの印として保存し、置換の判断には使わない。
    ///
    /// 2ワーカーが同じ既存値から書き込み可と判断すると、浅い結果が後から公開されることも許容する。
    /// 比較交換で再判定せず、助言語をRelaxedで書いた後に評価値の語をReleaseで公開する。
    /// この競合の扱いは`docs/adr/store-static-evals-and-eval-only-records-in-two-word-tt-entries.md`に従う。
    #[expect(
        clippy::too_many_arguments,
        reason = "探索ノードで得た境界・着手・静的評価を個別に受け取り、深さとplyを用いて置換表へ格納する"
    )]
    pub(super) fn store(
        &self,
        key: u64,
        depth: u32,
        score: i32,
        static_eval: Option<i32>,
        bound: Bound,
        best_move: Option<Move>,
        ply: u32,
        is_pv: bool,
    ) {
        let index = key as usize & self.mask;
        let entry = &self.entries[index];
        let existing_critical = entry.critical.load(Ordering::Acquire);
        let existing_advisory = entry.advisory.load(Ordering::Relaxed);
        let existing = unpack_critical(existing_critical);
        let key = verification_key(key);
        let generation = self.generation.load(Ordering::Relaxed);
        let age = generation.wrapping_sub(unpack_advisory_generation(existing_advisory));
        // MAX_PLYは256だが、根以外の残り深さは最大255である。公開APIから
        // 256を渡されても比較を保守的にするため、格納幅の上限へ飽和させる。
        let depth = depth.min(u8::MAX as u32) as u8;
        let replace = should_replace(existing.as_ref(), key, age, depth);
        if !replace {
            return;
        }

        let advisory = pack_advisory(best_move, generation, static_eval);
        let critical = pack_critical(key, score_to_tt(score, ply), depth, bound, is_pv);
        entry.advisory.store(advisory, Ordering::Relaxed);
        entry.critical.store(critical, Ordering::Release);
    }

    /// 補正前の静的評価だけを持つ探索値なしの記録を書き込む。
    ///
    /// Stockfishが探索値`VALUE_NONE`と未探索を表す深さで書く記録に当たる
    /// （src/search.cpp:873, 1786）。検証キー、探索値なしの印、およびPVの印だけを
    /// `critical`へ置き、`advisory`には手なし、現在の世代、および静的評価を置く。
    ///
    /// 置換は深さ0の[`Self::store`]と同じ規則に従う。空エントリ、同じ局面の深さ0の記録、
    /// および過去の世代の別局面の記録を置き換える。同じ局面の深さ1以上の記録と、
    /// 同じ世代の別局面の記録は置き換えない。`advisory`をRelaxedで書いた後に
    /// `critical`をReleaseで公開する順序も[`Self::store`]と同じである。
    /// 実際に記録を書いた場合は`true`を返す。
    pub(super) fn store_static_eval(&self, key: u64, static_eval: i32, is_pv: bool) -> bool {
        let index = key as usize & self.mask;
        let entry = &self.entries[index];
        let existing_critical = entry.critical.load(Ordering::Acquire);
        let existing_advisory = entry.advisory.load(Ordering::Relaxed);
        let existing = unpack_critical(existing_critical);
        let key = verification_key(key);
        let generation = self.generation.load(Ordering::Relaxed);
        let age = generation.wrapping_sub(unpack_advisory_generation(existing_advisory));
        if !should_replace(existing.as_ref(), key, age, 0) {
            return false;
        }

        let advisory = pack_advisory(None, generation, Some(static_eval));
        let critical = pack_static_eval_critical(key, is_pv);
        entry.advisory.store(advisory, Ordering::Relaxed);
        entry.critical.store(critical, Ordering::Release);
        true
    }
}

#[cfg(test)]
mod test_support {
    use super::*;

    impl TranspositionTable {
        /// 局面に対応する既知の探索結果をテスト用に仕込む。
        pub(crate) fn seed_test_entry(&self, position: &minase_core::Position, hit: Hit) {
            self.new_search();
            let key = crate::search::snapshot::search_key(position);
            if let Some(value) = hit.value {
                self.store(
                    key,
                    u32::from(value.depth),
                    value.score,
                    hit.static_eval,
                    value.bound,
                    hit.best_move,
                    0,
                    hit.is_pv,
                );
            } else {
                assert!(hit.best_move.is_none());
                assert!(self.store_static_eval(key, hit.static_eval.unwrap(), hit.is_pv));
            }
        }

        pub(in crate::search::alphabeta) fn generation(&self) -> u8 {
            self.generation.load(Ordering::Relaxed)
        }

        pub(crate) fn capacity_mib(&self) -> usize {
            self.entries.len() * size_of::<Entry>() / (1024 * 1024)
        }

        /// テスト用にキーが指すスロットの生の原子値を返す。
        pub(in crate::search::alphabeta) fn raw_entry(&self, key: u64) -> (u64, u64) {
            let entry = &self.entries[key as usize & self.mask];
            (
                entry.critical.load(Ordering::Acquire),
                entry.advisory.load(Ordering::Relaxed),
            )
        }

        /// テスト用にキーが指すスロットへ生の原子値を書き込む。
        pub(in crate::search::alphabeta) fn write_raw(
            &self,
            key: u64,
            critical: u64,
            advisory: u64,
        ) {
            let entry = &self.entries[key as usize & self.mask];
            entry.advisory.store(advisory, Ordering::Relaxed);
            entry.critical.store(critical, Ordering::Release);
        }
    }
}

/// 指定容量(MB)に収まる最大の2の冪のエントリ数を返す。
fn entry_count(size_mb: usize) -> Result<usize, TranspositionTableError> {
    if size_mb == 0 {
        return Err(TranspositionTableError::Empty);
    }
    let bytes = size_mb
        .checked_mul(1024 * 1024)
        .ok_or(TranspositionTableError::SizeOverflow)?;
    let capacity = bytes / size_of::<Entry>();
    Ok(1 << capacity.ilog2())
}

/// 局面キーの上位32ビットを照合キーとして取り出す。
/// スロット番号は下位ビットから作るため、成分が重ならない。
fn verification_key(key: u64) -> u32 {
    (key >> 32) as u32
}

/// 既存エントリを指定した深さの記録で置き換えられるかを返す。
fn should_replace(existing: Option<&CriticalFields>, key: u32, age: u8, depth: u8) -> bool {
    match existing {
        None => true,
        Some(existing) if existing.key == key => {
            depth >= existing.value.map_or(0, |value| value.depth)
        }
        Some(existing) => age > 0 || depth > existing.value.map_or(0, |value| value.depth),
    }
}

/// 探索値を`critical`のビット配置へ詰め込む。
fn pack_critical(key: u32, score: i16, depth: u8, bound: Bound, is_pv: bool) -> u64 {
    (u64::from(key) << CRITICAL_KEY_SHIFT)
        | (u64::from(score as u16) << CRITICAL_SCORE_SHIFT)
        | (u64::from(depth) << CRITICAL_DEPTH_SHIFT)
        | ((bound as u64) << CRITICAL_BOUND_SHIFT)
        | (u64::from(is_pv) << CRITICAL_PV_SHIFT)
}

/// 探索値なしの記録を`critical`のビット配置へ詰め込む。
fn pack_static_eval_critical(key: u32, is_pv: bool) -> u64 {
    (u64::from(key) << CRITICAL_KEY_SHIFT)
        | (u64::from(is_pv) << CRITICAL_PV_SHIFT)
        | CRITICAL_NO_VALUE_MASK
}

/// `critical`を項目へ復号する。予約領域または探索値のバウンドが不正なら失敗する。
fn unpack_critical(critical: u64) -> Option<CriticalFields> {
    if critical & CRITICAL_RESERVED_MASK != 0 {
        return None;
    }
    let value = if critical & CRITICAL_NO_VALUE_MASK != 0 {
        None
    } else {
        let bound = match ((critical & CRITICAL_BOUND_MASK) >> CRITICAL_BOUND_SHIFT) as u8 {
            value if value == Bound::Exact as u8 => Bound::Exact,
            value if value == Bound::Lower as u8 => Bound::Lower,
            value if value == Bound::Upper as u8 => Bound::Upper,
            _ => return None,
        };
        Some(CriticalValue {
            score: ((critical & CRITICAL_SCORE_MASK) >> CRITICAL_SCORE_SHIFT) as u16 as i16,
            depth: ((critical & CRITICAL_DEPTH_MASK) >> CRITICAL_DEPTH_SHIFT) as u8,
            bound,
        })
    };
    Some(CriticalFields {
        key: ((critical & CRITICAL_KEY_MASK) >> CRITICAL_KEY_SHIFT) as u32,
        value,
        is_pv: critical & CRITICAL_PV_MASK != 0,
    })
}

/// 助言情報を`advisory`のビット配置へ詰め込む。
fn pack_advisory(best_move: Option<Move>, generation: u8, static_eval: Option<i32>) -> u64 {
    let packed_move = best_move.map_or(NO_MOVE, pack_move);
    let static_eval = static_eval.map_or(NO_STATIC_EVAL, |value| {
        let value = i16::try_from(value).expect("static evaluation must fit in i16");
        assert_ne!(
            value, NO_STATIC_EVAL,
            "static evaluation uses the none code"
        );
        value
    });
    let advisory = (u64::from(packed_move) << ADVISORY_MOVE_SHIFT)
        | (u64::from(generation) << ADVISORY_GENERATION_SHIFT)
        | (u64::from(static_eval as u16) << ADVISORY_STATIC_EVAL_SHIFT);
    debug_assert_eq!(advisory & ADVISORY_RESERVED_MASK, 0);
    advisory
}

/// `advisory`から詰め込み表現の指し手を取り出す。
fn unpack_advisory_move(advisory: u64) -> u32 {
    ((advisory & ADVISORY_MOVE_MASK) >> ADVISORY_MOVE_SHIFT) as u32
}

/// `advisory`から世代を取り出す。
fn unpack_advisory_generation(advisory: u64) -> u8 {
    ((advisory & ADVISORY_GENERATION_MASK) >> ADVISORY_GENERATION_SHIFT) as u8
}

/// `advisory`から補正前の静的評価を取り出す。
fn unpack_advisory_static_eval(advisory: u64) -> Option<i32> {
    let value =
        ((advisory & ADVISORY_STATIC_EVAL_MASK) >> ADVISORY_STATIC_EVAL_SHIFT) as u16 as i16;
    (value != NO_STATIC_EVAL).then_some(i32::from(value))
}

/// 指し手を32ビットへ詰め込む。中間升なしは0xffで表す。
pub(super) fn pack_move(mv: Move) -> u32 {
    let from = mv.from.dense_index() as u32;
    let mid = mv.mid.map_or(0xff, |square| square.dense_index() as u32);
    let to = mv.to.dense_index() as u32;
    from | (mid << 8) | (to << 16) | (u32::from(mv.promote) << 24)
}

/// 詰め込み表現から指し手を復元する。
///
/// 「手なし」なら`Some(None)`、升番号が盤外なら`None`を返す。
pub(super) fn unpack_move(packed: u32) -> Option<Option<Move>> {
    if packed == NO_MOVE {
        return Some(None);
    }
    let from = Square::from_dense((packed & 0xff) as usize)?;
    let mid = ((packed >> 8) & 0xff) as usize;
    let mid = if mid == 0xff {
        None
    } else {
        Some(Square::from_dense(mid)?)
    };
    let to = Square::from_dense(((packed >> 16) & 0xff) as usize)?;
    Some(Some(Move {
        from,
        mid,
        to,
        promote: packed & (1 << 24) != 0,
    }))
}

/// 評価値を格納形式へ変換する。
///
/// 詰みの評価値は根からの手数を含むため、現在ノードからの手数基準へ
/// 直してから格納し、別の深さでの再利用時に正しく戻せるようにする。
/// 反復による勝敗の専用の帯は`MATE_THRESHOLD`未満なので、手数補正をしない。
fn score_to_tt(score: i32, ply: u32) -> i16 {
    let score = if score >= MATE_THRESHOLD {
        score + ply as i32
    } else if score <= -MATE_THRESHOLD {
        score - ply as i32
    } else {
        score
    };
    i16::try_from(score).expect("transposition table score must fit in i16")
}

/// 格納形式の評価値を、現在ノードの根からの手数基準へ戻す。
/// 反復による勝敗の専用の帯は手数補正をせず、格納した値のまま返す。
fn score_from_tt(score: i16, ply: u32) -> i32 {
    let score = i32::from(score);
    if score >= MATE_THRESHOLD {
        score - ply as i32
    } else if score <= -MATE_THRESHOLD {
        score + ply as i32
    } else {
        score
    }
}

const _: () = assert!(MAX_PLY == 256);

#[cfg(test)]
mod diagnostic_tests {
    use super::*;
    use crate::search::{MATE, snapshot::search_key};
    use minase_core::position::PositionBuilder;
    use minase_core::test_util::sq;
    use minase_core::{Color, PieceCode, PieceKind, RuleCode};
    use minase_core::{MoveGenerator, Rules};

    /// 同じ照合関数で有無、全欄、手数0・1の詰み補正を読み、表を変更しない。
    #[test]
    fn diagnostic_probe_preserves_entries_and_corrects_mate_distance() {
        // lion-counter:unconditional-non-lion/kirin-promotion-recaptureの獅子捕獲状態とpromotion:one-move-recoveryの成り保留を含む局面を、repetition:fourfold-draw/exhaustion:noneのエンジン規則で照合する。
        let rules = Rules::from_codes(&[
            RuleCode::L1,
            RuleCode::L2,
            RuleCode::P1,
            RuleCode::R1,
            RuleCode::E2,
        ])
        .unwrap();
        let mut builder = PositionBuilder::new(Color::Black);
        for (square, color, kind) in [
            (sq(0, 11), Color::White, PieceKind::King),
            (sq(4, 9), Color::Black, PieceKind::Pawn),
            (sq(9, 7), Color::White, PieceKind::GoldGeneral),
            (sq(9, 6), Color::White, PieceKind::Lion),
            (sq(9, 4), Color::Black, PieceKind::Rook),
            (sq(11, 0), Color::Black, PieceKind::King),
        ] {
            builder
                .put(square, PieceCode::new(color, kind).unwrap())
                .unwrap();
        }
        builder
            .put(
                sq(5, 6),
                PieceCode::new_promoted(Color::White, PieceKind::Lion).unwrap(),
            )
            .unwrap();
        builder.mark_promotion_deferred(sq(4, 9)).unwrap();
        let mut position = builder.finish().unwrap();
        position.set_lion_capture(Some(sq(5, 6))).unwrap();
        let generator = MoveGenerator::new(rules.moves);
        let mut moves = Vec::new();
        generator.generate_moves(&position, &mut moves);
        let best = moves[0];
        let mut child = position.clone();
        child.try_make_move(best, &generator).unwrap();
        let mut table = TranspositionTable::new(1).unwrap();
        for (board, ply) in [(&position, 0), (&child, 1)] {
            table.clear();
            table.new_search();
            let key = search_key(board);
            let inspect = |table: &TranspositionTable| {
                let raw = table.raw_entry(key);
                let generation = table.generation();
                let hit = table.inspect(board, ply);
                assert_eq!(table.raw_entry(key), raw, "ply={ply}");
                assert_eq!(table.generation(), generation, "ply={ply}");
                hit
            };

            assert!(inspect(&table).is_none(), "empty slot, ply={ply}");
            assert!(table.store_static_eval(key, 123, false));
            let hit = inspect(&table);
            assert!(hit.is_some(), "evaluation-only entry, ply={ply}");
            let hit = hit.unwrap();
            assert_eq!(hit.static_eval, Some(123), "ply={ply}");
            assert_eq!(hit.value, None, "ply={ply}");
            assert_eq!(hit.best_move, None, "ply={ply}");
            assert!(!hit.is_pv, "ply={ply}");

            // 手数5の局面から3手先の詰みは、照会側の根からは ply + 3 手になる。
            let win = MATE - (ply as i32 + 3);
            let check = |bound, best_move, score, expected, static_eval, is_pv| {
                let case = || format!("{bound:?}, ply={ply}, score={score}, move={best_move:?}");
                table.store(key, 7, score, static_eval, bound, best_move, 5, is_pv);
                let hit = inspect(&table);
                assert!(hit.is_some(), "{}", case());
                let hit = hit.unwrap();
                assert_eq!(
                    hit.value,
                    Some(TtValue {
                        score: expected,
                        depth: 7,
                        bound,
                    }),
                    "{}",
                    case(),
                );
                assert_eq!(hit.best_move, best_move, "{}", case());
                assert_eq!(hit.static_eval, static_eval, "{}", case());
                assert_eq!(hit.is_pv, is_pv, "{}", case());
            };
            for bound in [Bound::Exact, Bound::Lower, Bound::Upper] {
                for best_move in [None, Some(best)] {
                    for (score, expected) in [(123, 123), (MATE - 8, win), (8 - MATE, -win)] {
                        check(bound, best_move, score, expected, None, false);
                    }
                }
            }
            check(Bound::Lower, Some(best), MATE - 8, win, Some(-321), true);

            // 同じスロットでも検証キーが違えば項目なしになる。
            table.store(
                key ^ (1_u64 << 32),
                8,
                456,
                None,
                Bound::Exact,
                None,
                0,
                false,
            );
            assert!(
                inspect(&table).is_none(),
                "different verification key, ply={ply}"
            );
        }
    }
}
