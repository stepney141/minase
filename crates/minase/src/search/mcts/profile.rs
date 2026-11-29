//! 対局用MCTSの1手の時間内訳、バッチ分布、および評価依頼の重複。

use std::collections::HashMap;
use std::fmt::{self, Write as _};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::time::Duration;

use crate::nn::{EvaluationReport, Query};
use crate::search::StopReason;

/// 根の初回評価とは別に試みた収集の終わり方。
#[derive(Clone, Copy)]
pub(super) enum CollectionEnd {
    /// 時間とノード数で丸めたバッチ上限まで降下した。
    Full,
    /// 評価待ちの葉に衝突した。
    Collision,
    /// 木の容量が尽きた。
    Capacity,
    /// 外部停止、ノード上限、または根の確定により途中で抜けた。
    Limit,
}

/// 1回の探索の計測値。累計は探索スレッドの局所で更新する。
///
/// 時間は `Instant` で測る。`prepare` は木の準備と持ち越し判定、`select` は根を含む
/// 葉選択、`replay` はその内訳である局面の再生と合法手生成、`evaluate` は評価器と
/// 探索側での出力形状検査、`backup` は方策の温度適用と木への反映、`finish` は評価値・
/// 読み筋・最善手の組み立てにかかった時間。評価器が計測値を報告する場合は、入力符号化
/// （キャッシュの照会を含む）とネット実行（出力形状検査を含む）の内訳も持つ。
///
/// `batches` と `evaluated` は根を含め、評価器を呼んだ回数と依頼数。`inferred` は実際に
/// ネットへ送った行数で、`evaluated − inferred` はキャッシュの当たりとバッチ内の重複で
/// 推論を省いた局面の数。`backed_up` は収集中に評価なしで逆伝播した回数、
/// `empty_batches` は依頼なしで終わった収集の回数。
/// `batch_sizes` は1件から順に依頼数ごとの推論回数、`collection_ends` は空も含めた
/// 収集終了の理由別回数、`time_capped` は時間によりさらにバッチ上限を下げた回数。
/// `stop` は探索自体の終了理由、`duplicates` は有効時のみバッチ・探索・対局内の重複数。
#[derive(Default)]
pub(crate) struct SearchProfile {
    pub(super) prepare: Duration,
    pub(super) select: Duration,
    pub(super) replay: Duration,
    pub(super) evaluate: Duration,
    nn_report: Option<EvaluationReport>,
    pub(super) backup: Duration,
    pub(super) finish: Duration,
    pub(super) batches: u64,
    pub(super) evaluated: u64,
    pub(super) backed_up: u64,
    pub(super) empty_batches: u64,
    pub(super) batch_sizes: Vec<u64>,
    pub(super) collection_ends: [u64; 4],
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
            nn_report: Some(EvaluationReport::default()),
            ..Self::default()
        };
    }

    pub(super) fn record_collection(&mut self, end: CollectionEnd, empty: bool) {
        self.collection_ends[end as usize] += 1;
        self.empty_batches += u64::from(empty);
    }

    pub(super) fn record_batch(&mut self, size: usize, report: Option<EvaluationReport>) {
        self.batches += 1;
        self.evaluated += size as u64;
        self.batch_sizes[size - 1] += 1;
        self.nn_report = self
            .nn_report
            .zip(report)
            .map(|(total, batch)| EvaluationReport {
                encode: total.encode + batch.encode,
                infer: total.infer + batch.infer,
                inferred: total.inferred + batch.inferred,
            });
    }

    /// 正常終了した探索の `movestats profile` 行を返す。時間は切り捨てた整数の
    /// マイクロ秒。バッチ分布は依頼数の昇順に `依頼数:回数` を並べ、0回の幅を省く。
    /// 分布が空、評価器が計測値を報告しない、または重複計数が無効なら該当欄は `-`。
    pub(super) fn line(&self) -> String {
        let [full, collision, capacity, limit] = self.collection_ends;
        let stop = self.stop.expect("a completed profile has a stop reason");
        let mut line = format!(
            "movestats profile stop {} prepare-us {} select-us {} replay-us {} evaluate-us {} \
             encode-us {} infer-us {} inferred {} backup-us {} finish-us {} batches {} evaluated {} \
             backed-up {} empty-batches {} end-full {full} end-collision {collision} \
             end-capacity {capacity} end-limit {limit} time-capped {} batch-sizes ",
            stop.as_str(),
            self.prepare.as_micros(),
            self.select.as_micros(),
            self.replay.as_micros(),
            self.evaluate.as_micros(),
            Optional(self.nn_report.map(|report| report.encode.as_micros())),
            Optional(self.nn_report.map(|report| report.infer.as_micros())),
            Optional(self.nn_report.map(|report| report.inferred)),
            self.backup.as_micros(),
            self.finish.as_micros(),
            self.batches,
            self.evaluated,
            self.backed_up,
            self.empty_batches,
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

/// 局面のZobrist値と合法手の列（順序も含む）をまとめてハッシュする。
/// 評価結果の再利用ではなく統計のための鍵なので、64ビットの衝突は区別しない。
pub(super) fn query_key(query: &Query<'_>) -> u64 {
    let mut hasher = DefaultHasher::new();
    query.position.zobrist().hash(&mut hasher);
    query.moves.hash(&mut hasher);
    hasher.finish()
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
    fn profile_sums_evaluation_reports_and_lists_only_used_batch_sizes() {
        let mut profile = SearchProfile::default();
        profile.reset(4);
        profile.stop = Some(StopReason::NodeLimit);
        let report = EvaluationReport {
            encode: Duration::from_nanos(1_900),
            infer: Duration::from_micros(7),
            inferred: 1,
        };
        profile.record_batch(1, Some(report));
        profile.record_batch(
            4,
            Some(EvaluationReport {
                inferred: 2,
                ..report
            }),
        );
        profile.record_batch(1, Some(report));
        let line = profile.line();
        assert!(
            line.contains(" encode-us 5 infer-us 21 inferred 4 "),
            "{line}"
        );
        assert!(
            line.ends_with(" batch-sizes 1:2,4:1 dup-batch - dup-search - dup-game -"),
            "{line}",
        );

        profile.record_batch(2, None);
        profile.record_batch(3, Some(report));
        let line = profile.line();
        assert!(
            line.contains(" encode-us - infer-us - inferred - "),
            "{line}"
        );
    }
}
