//! 対局用MCTSの1手の時間内訳、バッチ分布、および評価依頼の重複。

use std::collections::HashMap;
use std::fmt::{self, Write as _};
use std::time::Duration;

use crate::search::StopReason;

/// 根の初回評価とは別に試みた収集の終わり方。
#[derive(Clone, Copy)]
pub(super) enum CollectionEnd {
    /// 枠を使う降下か、当たりと重複の降下が上限に達した。
    Full,
    /// 衝突の予算に達した。
    Collision,
    /// 木の容量が尽きた。
    Capacity,
    /// 外部停止、ノード上限、または根の確定により途中で抜けた。
    Limit,
}

/// 1回の探索の計測値。累計は探索スレッドの局所で更新する。
///
/// 時間は`Instant`で測る。`prepare`は木の準備と持ち越し判定、`select`は根を含む
/// 葉選択と評価依頼の振り分け、`replay`はその内訳である局面の再生と合法手生成、
/// `evaluate`は特徴符号化と推論側の評価・出力検査を足した時間、`backup`はキャッシュへの追加、
/// 温度適用と木への反映、`finish`は評価値・読み筋・最善手の組み立てにかかった時間。
/// `encode-us`は探索側の入力符号化、`infer-us`は推論スレッドで評価器が報告したネット実行、
/// `wait-us`は探索スレッドが結果の受信を待った時間。ネット実行に対する待ちの比
/// `wait-us / infer-us`が小さいほど、推論と探索を重ね合わせられたことを示す。
///
/// `batches`は評価器の呼び出し回数。根の評価を含むシミュレーション数は、ネットへ送った
/// `evaluated`、即時に反映した`cache_hits`、同じバッチの結果を使った`batch_duplicates`、
/// NN評価なしで逆伝播した`backed_up`の和。`empty_batches`は推論せずに終わった収集の回数。
/// `batch_sizes` は1件から順に依頼数ごとの推論回数、`collection_ends` は空も含めた
/// 収集終了の理由別回数、`time_capped` は時間によりさらにバッチ上限を下げた回数。
/// `collisions` は収集の終了理由にかかわらず、衝突した降下の総数。
/// `stop`は探索自体の終了理由、`duplicates`はネットへ送った依頼のバッチ・探索・対局内の重複数。
#[derive(Default)]
pub(crate) struct SearchProfile {
    pub(super) prepare: Duration,
    pub(super) select: Duration,
    pub(super) replay: Duration,
    pub(super) evaluate: Duration,
    pub(super) encode: Option<Duration>,
    infer: Option<Duration>,
    pub(super) wait: Duration,
    pub(super) backup: Duration,
    pub(super) finish: Duration,
    pub(super) batches: u64,
    pub(super) evaluated: u64,
    pub(super) cache_hits: u64,
    pub(super) batch_duplicates: u64,
    pub(super) backed_up: u64,
    pub(super) empty_batches: u64,
    pub(super) batch_sizes: Vec<u64>,
    pub(super) collection_ends: [u64; 4],
    pub(super) collisions: u64,
    pub(super) time_capped: u64,
    pub(super) stop: Option<StopReason>,
    pub(super) duplicates: Option<DuplicateCounts>,
}

impl SearchProfile {
    pub(super) fn reset(&mut self, batch_size: usize) {
        let mut batch_sizes = std::mem::take(&mut self.batch_sizes);
        batch_sizes.clear();
        batch_sizes.resize(batch_size, 0);
        *self = Self {
            batch_sizes,
            infer: Some(Duration::ZERO),
            ..Self::default()
        };
    }

    pub(super) fn record_collection(&mut self, end: CollectionEnd, empty: bool) {
        self.collection_ends[end as usize] += 1;
        self.empty_batches += u64::from(empty);
    }

    pub(super) fn record_batch(&mut self, size: usize, infer: Option<Duration>) {
        self.batches += 1;
        self.evaluated += size as u64;
        self.batch_sizes[size - 1] += 1;
        self.infer = self.infer.zip(infer).map(|(total, batch)| total + batch);
    }

    /// 正常終了した探索の `movestats profile` 行を返す。時間は切り捨てた整数の
    /// マイクロ秒。バッチ分布は依頼数の昇順に `依頼数:回数` を並べ、0回の幅を省く。
    /// 分布が空、符号化・推論時間が未計測、または重複計数が無効なら該当欄は`-`。
    /// `end-collision` は衝突の予算に達した収集の回数、`collisions` は衝突した降下の総数。
    pub(super) fn line(&self) -> String {
        let [full, collision, capacity, limit] = self.collection_ends;
        let stop = self.stop.expect("a completed profile has a stop reason");
        let mut line = format!(
            "movestats profile stop {} prepare-us {} select-us {} replay-us {} evaluate-us {} \
             encode-us {} infer-us {} wait-us {} backup-us {} finish-us {} batches {} evaluated {} \
             cache-hits {} batch-duplicates {} backed-up {} empty-batches {} end-full {full} \
             end-collision {collision} collisions {} end-capacity {capacity} end-limit {limit} \
             time-capped {} batch-sizes ",
            stop.as_str(),
            self.prepare.as_micros(),
            self.select.as_micros(),
            self.replay.as_micros(),
            self.evaluate.as_micros(),
            Optional(self.encode.map(|duration| duration.as_micros())),
            Optional(self.infer.map(|duration| duration.as_micros())),
            self.wait.as_micros(),
            self.backup.as_micros(),
            self.finish.as_micros(),
            self.batches,
            self.evaluated,
            self.cache_hits,
            self.batch_duplicates,
            self.backed_up,
            self.empty_batches,
            self.collisions,
            self.time_capped,
        );
        let mut first = true;
        for (index, &count) in self.batch_sizes.iter().enumerate() {
            if count != 0 {
                if !first {
                    line.push(',');
                }
                write!(line, "{}:{count}", index + 1).expect("writing to a String cannot fail");
                first = false;
            }
        }
        if first {
            line.push('-');
        }
        write!(
            line,
            " dup-batch {} dup-search {} dup-game {}",
            Optional(self.duplicates.map(|counts| counts.batch)),
            Optional(self.duplicates.map(|counts| counts.search)),
            Optional(self.duplicates.map(|counts| counts.game)),
        )
        .expect("writing to a String cannot fail");
        line
    }
}

struct Optional<T>(Option<T>);

impl<T: fmt::Display> fmt::Display for Optional<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Some(value) => value.fmt(formatter),
            None => formatter.write_str("-"),
        }
    }
}

/// 重複する各依頼を、最も狭い区分だけに数える。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct DuplicateCounts {
    batch: u64,
    search: u64,
    game: u64,
}

/// 対局中に計数した鍵を、その鍵を最後に出したバッチ番号に対応付ける。
#[derive(Default)]
pub(crate) struct DuplicateHistory {
    last_batch: HashMap<u64, u64>,
    next_batch: u64,
    first_search_batch: u64,
    counts: DuplicateCounts,
}

impl DuplicateHistory {
    pub(super) fn start_search(&mut self) {
        self.first_search_batch = self.next_batch;
        self.counts = DuplicateCounts::default();
    }

    pub(super) fn record_batch(&mut self, keys: impl IntoIterator<Item = u64>) {
        let batch = self.next_batch;
        self.next_batch += 1;
        for key in keys {
            match self.last_batch.insert(key, batch) {
                Some(previous) if previous == batch => self.counts.batch += 1,
                Some(previous) if previous >= self.first_search_batch => self.counts.search += 1,
                Some(_) => self.counts.game += 1,
                None => {}
            }
        }
    }

    pub(super) fn counts(&self) -> DuplicateCounts {
        self.counts
    }

    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_history_counts_only_the_narrowest_scope_and_clears_between_games() {
        let mut history = DuplicateHistory::default();
        history.start_search();
        history.record_batch([1, 1, 2]);
        history.record_batch([1, 2, 2, 3]);
        assert_eq!(
            history.counts(),
            DuplicateCounts {
                batch: 2,
                search: 2,
                game: 0,
            }
        );

        history.start_search();
        history.record_batch([1, 1, 4]);
        history.record_batch([1, 2, 4]);
        assert_eq!(
            history.counts(),
            DuplicateCounts {
                batch: 1,
                search: 2,
                game: 2,
            }
        );

        history.clear();
        history.start_search();
        history.record_batch([1, 2, 3, 4]);
        assert_eq!(history.counts(), DuplicateCounts::default());
    }

    #[test]
    fn profile_lists_search_encoding_and_inference_times_and_used_batch_sizes() {
        let mut profile = SearchProfile::default();
        profile.reset(4);
        profile.stop = Some(StopReason::NodeLimit);
        profile.encode = Some(Duration::from_nanos(5_700));
        profile.wait = Duration::from_nanos(11_400);
        let infer = Some(Duration::from_micros(7));
        profile.record_batch(1, infer);
        profile.record_batch(4, infer);
        profile.record_batch(1, infer);
        let line = profile.line();
        assert!(
            line.contains(" encode-us 5 infer-us 21 wait-us 11 "),
            "{line}"
        );
        assert!(
            line.ends_with(" batch-sizes 1:2,4:1 dup-batch - dup-search - dup-game -"),
            "{line}",
        );

        profile.record_batch(2, None);
        profile.record_batch(3, infer);
        let line = profile.line();
        assert!(
            line.contains(" encode-us 5 infer-us - wait-us 11 "),
            "{line}"
        );
    }
}
