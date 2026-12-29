//! 保存済み対局から時間制御校正の指標を集計する。
//!
//! 入力する実行ディレクトリの現行の欄は[`crate::match_runner`]に定める。

use crate::match_report::run_dir::{
    FORMAT_VERSION, Manifest, Mode, RunSummary, SearchLimit, read_json,
};
use fs2::FileExt;
use minase::harness::{FailureKind, GameRecord, PairRecord, StoredColor, TerminationRecord};
use minase::stats::estimate_elo;
use serde::Serialize;
use std::{
    fmt,
    fs::OpenOptions,
    io,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub(super) enum ReportError {
    Io(io::Error),
    ActiveDirectory(io::Error),
    InvalidJson {
        path: PathBuf,
        source: serde_json::Error,
    },
    FormatVersion(serde_json::Value),
    EmptyInvocations,
    MixedMachines,
    InvalidManifest(serde_json::Error),
    MissingManifestField(&'static str),
    ModeMismatch,
    TimeControlMismatch,
    MissingCandidateLimit,
    MissingBaselineLimit,
    ManifestNotObject,
    SerializeCpu(serde_json::Error),
    IncompleteRun,
    ZeroWallTime,
    NonUtf8PairFilename,
    UnexpectedPairEntry(String),
    NoPairRecords,
    MissingPairNumber(u64),
    PairNumberMismatch {
        filename: u64,
        record: u64,
    },
    UnswappedCandidateColors(u64),
    PairCategoryMismatch(u64),
    PairCategoryOutOfRange,
    CpuTimeOverflow,
    GameRssOverflow,
    NoValidPairs,
    ZeroCpuTime,
    ZeroPairVariance,
    MissingPhysicalCores,
    MissingPhysicalMemory,
    ConcurrencyOutOfRange,
    ConcurrentRssOverflow,
    ThreadCountOutOfRange,
    SearchCoreCountOverflow,
}

impl From<io::Error> for ReportError {
    fn from(source: io::Error) -> Self {
        Self::Io(source)
    }
}

impl fmt::Display for ReportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(source) => source.fmt(f),
            Self::ActiveDirectory(source) => write!(f, "run directory is still active: {source}"),
            Self::InvalidJson { path, source } => {
                write!(f, "invalid JSON in {}: {source}", path.display())
            }
            Self::FormatVersion(found) => write!(
                f,
                "match_report requires format version {FORMAT_VERSION}, found {found}"
            ),
            Self::EmptyInvocations => f.write_str("invocations must not be empty"),
            Self::MixedMachines => f.write_str("measurement machines differ across invocations"),
            Self::InvalidManifest(source) => write!(f, "invalid calibration manifest: {source}"),
            Self::MissingManifestField(pointer) => {
                write!(f, "calibration manifest is missing {pointer}")
            }
            Self::ModeMismatch => f.write_str("calibration report requires fixed-pair Elo mode"),
            Self::TimeControlMismatch => {
                f.write_str("calibration report requires equal time controls for both engines")
            }
            Self::MissingCandidateLimit => f.write_str("candidate limit is missing"),
            Self::MissingBaselineLimit => f.write_str("baseline limit is missing"),
            Self::ManifestNotObject => f.write_str("manifest must be an object"),
            Self::SerializeCpu(source) => source.fmt(f),
            Self::IncompleteRun => {
                f.write_str("an interrupted or active run cannot calibrate throughput")
            }
            Self::ZeroWallTime => f.write_str("active wall time is zero"),
            Self::NonUtf8PairFilename => f.write_str("pair filename is not UTF-8"),
            Self::UnexpectedPairEntry(name) => {
                write!(f, "unexpected entry in pair record directory: {name}")
            }
            Self::NoPairRecords => f.write_str("run contains no pair records"),
            Self::MissingPairNumber(number) => {
                write!(f, "pair records are not continuous at {number}")
            }
            Self::PairNumberMismatch { filename, record } => {
                write!(f, "pair filename {filename} contains record {record}")
            }
            Self::UnswappedCandidateColors(number) => {
                write!(f, "pair {number} does not swap candidate colors")
            }
            Self::PairCategoryMismatch(number) => {
                write!(f, "pair {number} category contradicts its game results")
            }
            Self::PairCategoryOutOfRange => f.write_str("pair category is outside 0..=4"),
            Self::CpuTimeOverflow => f.write_str("total CPU time overflow"),
            Self::GameRssOverflow => f.write_str("game peak RSS overflow"),
            Self::NoValidPairs => f.write_str("run has no valid pairs"),
            Self::ZeroCpuTime => f.write_str("total CPU time is zero"),
            Self::ZeroPairVariance => f.write_str("pair score variance is zero"),
            Self::MissingPhysicalCores => f.write_str("physical core count is missing"),
            Self::MissingPhysicalMemory => f.write_str("physical memory size is missing"),
            Self::ConcurrencyOutOfRange => f.write_str("concurrency does not fit u64"),
            Self::ConcurrentRssOverflow => f.write_str("concurrent RSS overflow"),
            Self::ThreadCountOutOfRange => f.write_str("thread count does not fit usize"),
            Self::SearchCoreCountOverflow => f.write_str("search core count overflow"),
        }
    }
}

impl std::error::Error for ReportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(source) | Self::ActiveDirectory(source) => Some(source),
            Self::InvalidJson { source, .. }
            | Self::InvalidManifest(source)
            | Self::SerializeCpu(source) => Some(source),
            _ => None,
        }
    }
}

/// 時間制御の診断に使う主指標と監査用の補助指標。
///
/// CPU時間が1局でも欠測なら、CPU総時間、ペア平均時間、分散と時間の積、およびCPU秒あたりの証拠を`null`とする。
/// メモリの欠測は最大常駐量、同時実行時の見積り、および物理メモリ比を`null`とする。
/// `Threads`の欠測は最大ワーカー数と1コアを残せるかの判定だけを`null`とする。
/// 欠測を0で埋めず、欠測局を除外した計算もしない。
#[derive(Serialize)]
pub(super) struct Report {
    /// 候補側のペア得点0、0.5、1、1.5、2に対応する度数。単位はペアである。
    pub(super) pentanomial: [u64; 5],
    /// 手数上限を含まず、5分類へ取り込んだペア数。
    pub(super) valid_pairs: u64,
    /// いずれかの局が手数上限に達したため統計から除いたペア数。
    pub(super) discarded_pairs: u64,
    /// 候補側のペア得点を2で割った正規化得点の平均。範囲は[0, 1]である。
    pub(super) normalized_mean_score: f64,
    /// 正規化ペア得点の母分散。度数を有効ペア数で割って求める。
    pub(super) normalized_pair_variance: f64,
    /// 平均の標準誤差。`sqrt(normalized_pair_variance / valid_pairs)`である。
    pub(super) standard_error: f64,
    /// ロジスティックEloの点推定の文字列表現。無限大は`+inf`または`-inf`で表す。
    pub(super) elo: String,
    /// [`minase::stats::estimate_elo`]による95%信頼区間の下端と上端。単位はEloである。
    pub(super) elo_ci95: [String; 2],
    /// 破棄ペアを含む全局の両エンジンのCPU時間の和。単位はnsである。
    pub(super) total_cpu_time_ns: Option<u64>,
    /// CPU総時間を有効ペア数で割った値。単位はns/ペアであり、破棄ペアの費用も含む。
    pub(super) average_cpu_time_per_valid_pair_ns: Option<f64>,
    /// 正規化ペア得点の母分散と有効ペアあたり平均CPU時間の積。時間の単位はnsである。
    pub(super) variance_time_product: Option<f64>,
    /// `z = (normalized_mean_score - 0.5) / standard_error`の二乗を総CPU秒で割った値。
    pub(super) evidence_per_cpu_second: Option<f64>,
    /// 再開を含む、対局完了を待っていた累計実行時間。単位はnsである。
    pub(super) active_wall_time_ns: u64,
    /// 有効ペア数を累計実行時間で割った処理率。単位はペア/時である。
    pub(super) valid_pairs_per_hour: f64,
    /// 全局の実時間の中央値。偶数局なら中央2値の平均を整数へ切り捨てる。単位はnsである。
    pub(super) game_wall_time_median_ns: u64,
    /// 全局の実時間の95パーセンタイル。最近傍順位で求め、単位はnsである。
    pub(super) game_wall_time_p95_ns: u64,
    /// 手数上限に達した局数。破棄ペア数とは異なる。
    pub(super) cutoffs: u64,
    /// 全局における反則負けの理由別件数。投了を含まない。
    pub(super) engine_failures: FailureCounts,
    /// 全局におけるエンジン別のCPU時間と最大常駐量の欠測件数。
    pub(super) missing_resource_observations: MissingResourceCounts,
    /// 1局の両エンジンの最大常駐量の和を全局で比較した最大値。単位はbyteである。
    pub(super) maximum_game_peak_rss_bytes: Option<u64>,
    /// 1局の最大常駐量の最大値に同時対局数を掛けた保守的な見積り。単位はbyteである。
    pub(super) conservative_concurrent_peak_rss_bytes: Option<u64>,
    /// 測定機の物理メモリ容量。単位はbyteである。
    pub(super) physical_memory_bytes: u64,
    /// 同時実行時の保守的な常駐量を物理メモリ容量で割った比。
    pub(super) conservative_memory_fraction: Option<f64>,
    /// 測定機の物理コア数。
    pub(super) physical_cores: usize,
    /// 候補と基準の`Threads`が欠測かどうかを表す。
    pub(super) missing_engine_threads: MissingEngineThreads,
    /// 候補と基準の`Threads`の大きい方。単位は探索ワーカーである。
    pub(super) maximum_engine_threads: Option<u32>,
    /// 同時対局数と最大`Threads`の積が物理コア数未満なら真。先読みの倍数は掛けない。
    pub(super) leaves_one_physical_core: Option<bool>,
    /// [`report`]で正規化した比較条件。出力JSONには含めない。
    #[serde(skip)]
    pub(super) comparison_manifest: serde_json::Value,
    /// 保存した全ペアの番号を昇順に並べた列。出力JSONには含めない。
    #[serde(skip)]
    pub(super) pair_numbers: Vec<u64>,
}

/// 異常理由別の件数。
#[derive(Default, Serialize)]
pub(super) struct FailureCounts {
    illegal_moves: u64,
    crashes: u64,
    timeouts: u64,
    time_forfeits: u64,
    rejected_moves: u64,
}

/// エンジン別、資源別の欠測数。
#[derive(Default, Serialize)]
pub(super) struct MissingResourceCounts {
    candidate_cpu_time: u64,
    baseline_cpu_time: u64,
    candidate_peak_rss: u64,
    baseline_peak_rss: u64,
}

/// エンジン別の探索ワーカー数の欠測状態。
#[derive(Serialize)]
pub(super) struct MissingEngineThreads {
    pub(super) candidate: bool,
    pub(super) baseline: bool,
}

/// 最近傍順位によるパーセンタイルを返す。
fn nearest_rank(sorted: &[u64], numerator: usize, denominator: usize) -> u64 {
    let rank = sorted
        .len()
        .checked_mul(numerator)
        .expect("sample count must fit usize")
        .div_ceil(denominator);
    sorted[rank.saturating_sub(1)]
}

/// 整列済み標本の中央値を整数ナノ秒で返す。
fn median(sorted: &[u64]) -> u64 {
    let middle = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        sorted[middle]
    } else {
        let sum = u128::from(sorted[middle - 1]) + u128::from(sorted[middle]);
        u64::try_from(sum / 2).expect("the average of two u64 values fits u64")
    }
}

/// 反則負けの理由を1件加算する。
fn record_failure(counts: &mut FailureCounts, reason: FailureKind) {
    match reason {
        FailureKind::IllegalMove => counts.illegal_moves += 1,
        FailureKind::Crash => counts.crashes += 1,
        FailureKind::Timeout => counts.timeouts += 1,
        FailureKind::TimeForfeit => counts.time_forfeits += 1,
        FailureKind::RejectedMove => counts.rejected_moves += 1,
    }
}

/// 無限大を含むEloをJSONで失われない文字列へ変換する。
fn elo_text(value: f64) -> String {
    if value == f64::INFINITY {
        "+inf".to_owned()
    } else if value == f64::NEG_INFINITY {
        "-inf".to_owned()
    } else {
        format!("{value:.12}")
    }
}

/// 候補側から見た1局の得点を半点単位で返す。
fn candidate_half_points(game: &GameRecord) -> Option<u8> {
    let winner = match game.termination {
        TerminationRecord::AdjudicatedWin { winner, .. } => Some(winner),
        TerminationRecord::AdjudicatedDraw { .. } => return Some(1),
        TerminationRecord::Resigned { loser } | TerminationRecord::Forfeit { loser, .. } => {
            Some(match loser {
                StoredColor::Black => StoredColor::White,
                StoredColor::White => StoredColor::Black,
            })
        }
        TerminationRecord::Cutoff => return None,
    };
    Some(u8::from(winner == Some(game.candidate_color)) * 2)
}

/// 保存済み実行を時間制御の診断用に集計する。採否の判定には使わない。
///
/// 共有ロックが取れない実行中のディレクトリ、現行版以外の形式、
/// 起動ごとの測定機の不一致、固定ペア数Elo以外のモード、
/// 両エンジンの時間制御の不一致または固定制限を拒否する。
/// 強制終了または実行中の記録、累計実行時間0、有効ペア0、
/// 欠測ではない総CPU時間0、およびペア得点の分散0も拒否する。
/// 必要な欄や測定機の物理コア数とメモリ容量が欠ける場合、数値があふれる場合、
/// ペア番号の不連続やファイル名との不一致、先後入替や得点と終局理由の矛盾もエラーとする。
///
/// 比較条件はmanifestから思考制限と記録形式の版を除き、検査済みの測定機を加えたものである。
/// 資源の欠測の扱いと各指標の定義は[`Report`]に従う。
pub(super) fn report(run_dir: &Path) -> Result<Report, ReportError> {
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .open(run_dir.join(".match_runner.lock"))?;
    FileExt::try_lock_shared(&lock).map_err(ReportError::ActiveDirectory)?;
    let mut comparison_manifest: serde_json::Value = read_json(&run_dir.join("manifest.json"))?;
    if comparison_manifest["format_version"]
        .as_u64()
        .is_none_or(|version| version != u64::from(FORMAT_VERSION))
    {
        return Err(ReportError::FormatVersion(
            comparison_manifest["format_version"].clone(),
        ));
    }
    let cpu = super::run_dir::measurement_machine(run_dir)?;
    let manifest: Manifest = serde_json::from_value(comparison_manifest.clone())
        .map_err(ReportError::InvalidManifest)?;
    for pointer in [
        "/candidate/identity",
        "/baseline/identity",
        "/rules_source",
        "/canonical_rules",
        "/seed",
        "/max_ply",
        "/response_timeout_secs",
        "/engine_threads",
        "/hash_mb",
        "/concurrency",
    ] {
        if comparison_manifest.pointer(pointer).is_none() {
            return Err(ReportError::MissingManifestField(pointer));
        }
    }
    if !matches!(manifest.mode, Mode::Elo) {
        return Err(ReportError::ModeMismatch);
    }
    if manifest.candidate.limit != manifest.baseline.limit
        || !matches!(manifest.candidate.limit, SearchLimit::Time { .. })
    {
        return Err(ReportError::TimeControlMismatch);
    }
    comparison_manifest
        .pointer_mut("/candidate")
        .and_then(serde_json::Value::as_object_mut)
        .and_then(|candidate| candidate.remove("limit"))
        .ok_or(ReportError::MissingCandidateLimit)?;
    comparison_manifest
        .pointer_mut("/baseline")
        .and_then(serde_json::Value::as_object_mut)
        .and_then(|baseline| baseline.remove("limit"))
        .ok_or(ReportError::MissingBaselineLimit)?;
    // 版を除き、検査済みの測定機を比較条件へ加える。
    let conditions = comparison_manifest
        .as_object_mut()
        .ok_or(ReportError::ManifestNotObject)?;
    conditions.remove("format_version");
    conditions.insert(
        "cpu".to_owned(),
        serde_json::to_value(&cpu).map_err(ReportError::SerializeCpu)?,
    );
    let summary: RunSummary = read_json(&run_dir.join("summary.json"))?;
    if summary.invocation_active || summary.interrupted {
        return Err(ReportError::IncompleteRun);
    }
    if summary.active_wall_time_ns == 0 {
        return Err(ReportError::ZeroWallTime);
    }
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(run_dir.join("pairs"))? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| ReportError::NonUtf8PairFilename)?;
        let pair_number = name.strip_suffix(".json").and_then(|digits| {
            (digits.len() == 20 && digits.bytes().all(|byte| byte.is_ascii_digit()))
                .then(|| digits.parse::<u64>().ok())
                .flatten()
        });
        let is_temporary = name
            .strip_prefix('.')
            .and_then(|name| name.strip_suffix(".json.tmp"))
            .is_some_and(|digits| {
                digits.len() == 20 && digits.bytes().all(|byte| byte.is_ascii_digit())
            });
        if pair_number.is_some_and(|number| number != 0) && entry.file_type()?.is_file() {
            paths.push((
                pair_number.expect("the condition requires a number"),
                entry.path(),
            ));
        } else if !is_temporary {
            return Err(ReportError::UnexpectedPairEntry(name));
        }
    }
    paths.sort_by_key(|(number, _)| *number);
    if paths.is_empty() {
        return Err(ReportError::NoPairRecords);
    }

    let mut pentanomial = [0_u64; 5];
    let mut game_times = Vec::with_capacity(paths.len() * 2);
    let mut total_cpu_time_ns = Some(0_u128);
    let mut maximum_game_peak_rss_bytes = Some(0_u64);
    let mut cutoffs = 0_u64;
    let mut engine_failures = FailureCounts::default();
    let mut missing_resource_observations = MissingResourceCounts::default();
    let mut pair_numbers = Vec::with_capacity(paths.len());
    for (index, (file_number, path)) in paths.iter().enumerate() {
        let expected_number = u64::try_from(index + 1).expect("pair count fits u64");
        if *file_number != expected_number {
            return Err(ReportError::MissingPairNumber(expected_number));
        }
        let pair: PairRecord = read_json(path)?;
        if pair.pair_number != *file_number {
            return Err(ReportError::PairNumberMismatch {
                filename: *file_number,
                record: pair.pair_number,
            });
        }
        pair_numbers.push(*file_number);
        if pair.games[0].candidate_color == pair.games[1].candidate_color {
            return Err(ReportError::UnswappedCandidateColors(*file_number));
        }
        let expected_category = pair.games.iter().try_fold(0_u8, |score, game| {
            candidate_half_points(game).map(|points| score + points)
        });
        if pair.category != expected_category {
            return Err(ReportError::PairCategoryMismatch(*file_number));
        }
        if let Some(category) = pair.category {
            let count = pentanomial
                .get_mut(usize::from(category))
                .ok_or(ReportError::PairCategoryOutOfRange)?;
            *count += 1;
        }
        for game in pair.games {
            game_times.push(game.wall_time_ns);
            if game.candidate_cpu_time_ns.is_none() {
                missing_resource_observations.candidate_cpu_time += 1;
            }
            if game.baseline_cpu_time_ns.is_none() {
                missing_resource_observations.baseline_cpu_time += 1;
            }
            if let (Some(candidate), Some(baseline), Some(total)) = (
                game.candidate_cpu_time_ns,
                game.baseline_cpu_time_ns,
                total_cpu_time_ns.as_mut(),
            ) {
                *total = total
                    .checked_add(u128::from(candidate) + u128::from(baseline))
                    .ok_or(ReportError::CpuTimeOverflow)?;
            } else {
                total_cpu_time_ns = None;
            }

            if game.candidate_peak_rss_bytes.is_none() {
                missing_resource_observations.candidate_peak_rss += 1;
            }
            if game.baseline_peak_rss_bytes.is_none() {
                missing_resource_observations.baseline_peak_rss += 1;
            }
            if let (Some(candidate), Some(baseline)) =
                (game.candidate_peak_rss_bytes, game.baseline_peak_rss_bytes)
            {
                let game_peak = candidate
                    .checked_add(baseline)
                    .ok_or(ReportError::GameRssOverflow)?;
                if let Some(maximum) = maximum_game_peak_rss_bytes.as_mut() {
                    *maximum = (*maximum).max(game_peak);
                }
            } else {
                maximum_game_peak_rss_bytes = None;
            }
            match game.termination {
                TerminationRecord::Cutoff => cutoffs += 1,
                TerminationRecord::Forfeit { reason, .. } => {
                    record_failure(&mut engine_failures, reason);
                }
                _ => {}
            }
        }
    }

    let valid_pairs = pentanomial.iter().sum::<u64>();
    if valid_pairs == 0 {
        return Err(ReportError::NoValidPairs);
    }
    let total_cpu_time_ns = total_cpu_time_ns
        .map(u64::try_from)
        .transpose()
        .map_err(|_| ReportError::CpuTimeOverflow)?;
    if total_cpu_time_ns == Some(0) {
        return Err(ReportError::ZeroCpuTime);
    }
    let count = valid_pairs as f64;
    let normalized_mean_score = pentanomial
        .iter()
        .enumerate()
        .map(|(category, &frequency)| category as f64 / 4.0 * frequency as f64)
        .sum::<f64>()
        / count;
    let normalized_pair_variance = pentanomial
        .iter()
        .enumerate()
        .map(|(category, &frequency)| {
            let difference = category as f64 / 4.0 - normalized_mean_score;
            difference * difference * frequency as f64
        })
        .sum::<f64>()
        / count;
    if normalized_pair_variance == 0.0 {
        return Err(ReportError::ZeroPairVariance);
    }
    let standard_error = (normalized_pair_variance / count).sqrt();
    let average_cpu_time_per_valid_pair_ns = total_cpu_time_ns.map(|total| total as f64 / count);
    let variance_time_product =
        average_cpu_time_per_valid_pair_ns.map(|average| normalized_pair_variance * average);
    let z = (normalized_mean_score - 0.5) / standard_error;
    let evidence_per_cpu_second =
        total_cpu_time_ns.map(|total| z * z / (total as f64 / 1_000_000_000.0));
    let estimate = estimate_elo(&pentanomial);
    game_times.sort_unstable();

    let missing_engine_threads = MissingEngineThreads {
        candidate: manifest.engine_threads.candidate.is_none(),
        baseline: manifest.engine_threads.baseline.is_none(),
    };
    let maximum_engine_threads = manifest
        .engine_threads
        .candidate
        .zip(manifest.engine_threads.baseline)
        .map(|(candidate, baseline)| candidate.max(baseline));
    let physical_cores = cpu
        .physical_cores
        .ok_or(ReportError::MissingPhysicalCores)?;
    let physical_memory_bytes = cpu
        .physical_memory_bytes
        .ok_or(ReportError::MissingPhysicalMemory)?;
    let concurrency =
        u64::try_from(manifest.concurrency).map_err(|_| ReportError::ConcurrencyOutOfRange)?;
    let conservative_concurrent_peak_rss_bytes = maximum_game_peak_rss_bytes
        .map(|maximum| {
            maximum
                .checked_mul(concurrency)
                .ok_or(ReportError::ConcurrentRssOverflow)
        })
        .transpose()?;
    let used_search_cores = maximum_engine_threads
        .map(|threads| {
            let threads =
                usize::try_from(threads).map_err(|_| ReportError::ThreadCountOutOfRange)?;
            manifest
                .concurrency
                .checked_mul(threads)
                .ok_or(ReportError::SearchCoreCountOverflow)
        })
        .transpose()?;

    Ok(Report {
        pentanomial,
        valid_pairs,
        discarded_pairs: u64::try_from(paths.len()).expect("path count fits u64") - valid_pairs,
        normalized_mean_score,
        normalized_pair_variance,
        standard_error,
        elo: elo_text(estimate.elo),
        elo_ci95: [elo_text(estimate.lower), elo_text(estimate.upper)],
        total_cpu_time_ns,
        average_cpu_time_per_valid_pair_ns,
        variance_time_product,
        evidence_per_cpu_second,
        active_wall_time_ns: summary.active_wall_time_ns,
        valid_pairs_per_hour: count * 3_600_000_000_000.0 / summary.active_wall_time_ns as f64,
        game_wall_time_median_ns: median(&game_times),
        game_wall_time_p95_ns: nearest_rank(&game_times, 95, 100),
        cutoffs,
        engine_failures,
        missing_resource_observations,
        maximum_game_peak_rss_bytes,
        conservative_concurrent_peak_rss_bytes,
        physical_memory_bytes,
        conservative_memory_fraction: conservative_concurrent_peak_rss_bytes
            .map(|bytes| bytes as f64 / physical_memory_bytes as f64),
        physical_cores,
        missing_engine_threads,
        maximum_engine_threads,
        leaves_one_physical_core: used_search_cores.map(|cores| cores < physical_cores),
        comparison_manifest,
        pair_numbers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_report::compare::compare;
    use std::fs::File;

    #[test]
    fn report_errors_preserve_calibration_diagnostics() {
        use ReportError::*;
        let io_error = || io::Error::other("lock failure");
        // Pin the report's formatting, not serde_json's internal wording.
        let json_error = || <serde_json::Error as serde::de::Error>::custom("bad record");
        for (error, diagnostic) in [
            (Io(io_error()), "lock failure"),
            (
                ActiveDirectory(io_error()),
                "run directory is still active: lock failure",
            ),
            (
                InvalidJson {
                    path: "run/pair.json".into(),
                    source: json_error(),
                },
                "invalid JSON in run/pair.json: bad record",
            ),
            (
                FormatVersion(serde_json::json!(7)),
                "match_report requires format version 9, found 7",
            ),
            (EmptyInvocations, "invocations must not be empty"),
            (
                MixedMachines,
                "measurement machines differ across invocations",
            ),
            (
                InvalidManifest(json_error()),
                "invalid calibration manifest: bad record",
            ),
            (
                MissingManifestField("/candidate/identity"),
                "calibration manifest is missing /candidate/identity",
            ),
            (
                ModeMismatch,
                "calibration report requires fixed-pair Elo mode",
            ),
            (
                TimeControlMismatch,
                "calibration report requires equal time controls for both engines",
            ),
            (MissingCandidateLimit, "candidate limit is missing"),
            (MissingBaselineLimit, "baseline limit is missing"),
            (ManifestNotObject, "manifest must be an object"),
            (SerializeCpu(json_error()), "bad record"),
            (
                IncompleteRun,
                "an interrupted or active run cannot calibrate throughput",
            ),
            (ZeroWallTime, "active wall time is zero"),
            (NonUtf8PairFilename, "pair filename is not UTF-8"),
            (
                UnexpectedPairEntry("other.txt".into()),
                "unexpected entry in pair record directory: other.txt",
            ),
            (NoPairRecords, "run contains no pair records"),
            (MissingPairNumber(4), "pair records are not continuous at 4"),
            (
                PairNumberMismatch {
                    filename: 2,
                    record: 3,
                },
                "pair filename 2 contains record 3",
            ),
            (
                UnswappedCandidateColors(2),
                "pair 2 does not swap candidate colors",
            ),
            (
                PairCategoryMismatch(3),
                "pair 3 category contradicts its game results",
            ),
            (PairCategoryOutOfRange, "pair category is outside 0..=4"),
            (CpuTimeOverflow, "total CPU time overflow"),
            (GameRssOverflow, "game peak RSS overflow"),
            (NoValidPairs, "run has no valid pairs"),
            (ZeroCpuTime, "total CPU time is zero"),
            (ZeroPairVariance, "pair score variance is zero"),
            (MissingPhysicalCores, "physical core count is missing"),
            (MissingPhysicalMemory, "physical memory size is missing"),
            (ConcurrencyOutOfRange, "concurrency does not fit u64"),
            (ConcurrentRssOverflow, "concurrent RSS overflow"),
            (ThreadCountOutOfRange, "thread count does not fit usize"),
            (SearchCoreCountOverflow, "search core count overflow"),
        ] {
            assert_eq!(error.to_string(), diagnostic, "{error:?}");
        }
    }

    #[test]
    fn percentile_and_median_follow_fixed_rank_rules() {
        let run_dir = calibration_with_pairs(&[(2, [10, 20]), (4, [35, 100])]);
        let report = report(&run_dir).unwrap();
        // 中央2値20と35の切り捨て平均。最近傍順位 ceil(4 × 0.95) は4。
        assert_eq!(report.game_wall_time_median_ns, 27);
        assert_eq!(report.game_wall_time_p95_ns, 100);
        assert_eq!(report.elo_ci95[1], "+inf");
    }

    #[test]
    fn report_p95_selects_the_95th_of_100_distinct_game_times() {
        let pairs: [(u8, [u64; 2]); 50] = std::array::from_fn(|index| {
            let category = if index < 25 { 2 } else { 4 };
            (category, [100 - index as u64, 1 + index as u64])
        });
        let run_dir = calibration_with_pairs(&pairs);
        let report = report(&run_dir).unwrap();
        // 100標本の最近傍順位は95。1〜100 nsを並べると95番目は95 ns。
        assert_eq!(report.game_wall_time_p95_ns, 95);
    }

    struct Directory(std::path::PathBuf);
    impl std::ops::Deref for Directory {
        type Target = std::path::Path;
        fn deref(&self) -> &Self::Target {
            &self.0
        }
    }
    impl AsRef<std::path::Path> for Directory {
        fn as_ref(&self) -> &std::path::Path {
            &self.0
        }
    }
    impl Drop for Directory {
        fn drop(&mut self) {
            match std::fs::remove_dir_all(&self.0) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => panic!("cannot remove {}: {error}", self.0.display()),
            }
        }
    }
    fn temporary_directory() -> Directory {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "minase-match-report-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Directory(path)
    }

    fn calibration_directory() -> Directory {
        let run_dir = temporary_directory();
        std::fs::create_dir(run_dir.join("pairs")).unwrap();
        File::create(run_dir.join(".match_runner.lock")).unwrap();
        std::fs::write(
            run_dir.join("manifest.json"),
            serde_json::to_vec(&serde_json::json!({
                "format_version": FORMAT_VERSION,
                "candidate": {
                    "identity": {"kind": "commit", "hash": "a", "sha256": "b", "args": []},
                    "network_sha256": null,
                    "options": [["NnBatchSize", "64"]],
                    "limit": {"kind": "time", "base_ms": 10_000, "increment_ms": 100, "byoyomi_ms": 0}
                },
                "baseline": {
                    "identity": {"kind": "commit", "hash": "c", "sha256": "d", "args": []},
                    "network_sha256": null,
                    "options": [],
                    "limit": {"kind": "time", "base_ms": 10_000, "increment_ms": 100, "byoyomi_ms": 0}
                },
                "mode": {"kind": "elo"},
                "rules_source": "JCSA",
                "canonical_rules": "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard",
                "seed": 20260828_u64,
                "max_ply": 4096,
                "response_timeout_secs": 120,
                "concurrency": 8,
                "engine_threads": {"candidate": 1, "baseline": 1},
                "hash_mb": {"candidate": 256, "baseline": 256}
            }))
            .unwrap(),
        )
        .unwrap();
        std::fs::write(
            run_dir.join("invocations.json"),
            serde_json::to_vec(&serde_json::json!([{"cpu": {
                "model": "test",
                "physical_cores": 20,
                "logical_cores": 20,
                "physical_memory_bytes": 10_000
            }}]))
            .unwrap(),
        )
        .unwrap();
        std::fs::write(
            run_dir.join("summary.json"),
            serde_json::to_vec(&serde_json::json!({
                "active_wall_time_ns": 20_000_000_000_u64,
                "interrupted": false,
                "invocation_active": false
            }))
            .unwrap(),
        )
        .unwrap();
        run_dir
    }

    fn calibration_fixture() -> Directory {
        calibration_with_pairs(&[
            (2, [20, 1]),
            (2, [18, 3]),
            (2, [16, 5]),
            (2, [14, 7]),
            (2, [12, 9]),
            (2, [10, 11]),
            (2, [8, 13]),
            (2, [6, 15]),
            (4, [4, 17]),
            (4, [2, 19]),
        ])
    }

    fn calibration_with_pairs(pairs: &[(u8, [u64; 2])]) -> Directory {
        let run_dir = calibration_directory();
        for (number, &(category, [first_ns, second_ns])) in pairs.iter().enumerate() {
            let game = |candidate_color: &str, loser: &str, wall_time_ns: u64| {
                serde_json::json!({
                    "candidate_color": candidate_color,
                    "candidate_seed": 1,
                    "baseline_seed": 2,
                    "turns": [],
                    "wall_time_ns": wall_time_ns,
                    "candidate_cpu_time_ns": 250_000_000_u64,
                    "baseline_cpu_time_ns": 250_000_000_u64,
                    "candidate_peak_rss_bytes": 100_u64,
                    "baseline_peak_rss_bytes": 200_u64,
                    "termination": {"kind": "resigned", "loser": loser}
                })
            };
            let (black_loser, white_loser) = if category == 2 {
                ("black", "black")
            } else {
                ("white", "black")
            };
            let games = [
                game("black", black_loser, first_ns),
                game("white", white_loser, second_ns),
            ];
            std::fs::write(
                run_dir
                    .join("pairs")
                    .join(format!("{:020}.json", number + 1)),
                serde_json::to_vec(&serde_json::json!({
                    "pair_number": number + 1,
                    "pair_seed": 1,
                    "opening": {"seed": 1, "moves": []},
                    "category": category,
                    "games": games
                }))
                .unwrap(),
            )
            .unwrap();
        }

        run_dir
    }

    fn differing_cpu_fields() -> [(&'static str, serde_json::Value); 4] {
        [
            ("model", serde_json::json!("different")),
            ("physical_cores", serde_json::json!(21)),
            ("logical_cores", serde_json::json!(21)),
            ("physical_memory_bytes", serde_json::json!(20_000)),
        ]
    }

    #[test]
    fn report_rejects_mixed_machines_across_invocations() {
        let dir = calibration_directory();
        let history = dir.join("invocations.json");
        let [original]: [serde_json::Value; 1] = read_json(&history).unwrap();
        for (field, value) in differing_cpu_fields() {
            let mut changed = original.clone();
            changed["cpu"][field] = value;
            std::fs::write(
                &history,
                serde_json::to_vec(&[&original, &changed]).unwrap(),
            )
            .unwrap();

            let error = report(&dir).err().expect("mixed machines must be rejected");
            assert!(
                matches!(error, ReportError::MixedMachines),
                "{field}: {error:?}"
            );
        }
        std::fs::write(&history, b"[]").unwrap();
        let error = report(&dir)
            .err()
            .expect("an empty invocation history must be rejected");
        assert!(matches!(error, ReportError::EmptyInvocations), "{error:?}");
    }

    #[test]
    fn comparison_rejects_reports_from_different_measurement_machines() {
        let dir = calibration_with_pairs(&[(2, [1, 2]), (4, [3, 4])]);
        let history = dir.join("invocations.json");
        let save_repeated = |record: &serde_json::Value| {
            std::fs::write(&history, serde_json::to_vec(&[record, record]).unwrap()).unwrap();
        };
        let [record]: [serde_json::Value; 1] = read_json(&history).unwrap();
        save_repeated(&record);
        let original = report(&dir).unwrap();
        for (field, value) in differing_cpu_fields() {
            let mut changed = record.clone();
            changed["cpu"][field] = value;
            save_repeated(&changed);

            let candidate = report(&dir).unwrap();
            let error = compare(&candidate, &original)
                .err()
                .expect("reports from different machines must not be compared");
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{field}");
        }
    }

    #[test]
    fn report_recomputes_the_documented_metrics_from_pair_records() {
        let run_dir = calibration_fixture();
        let complete_report = report(&run_dir).unwrap();
        assert_eq!(complete_report.pentanomial, [0, 0, 8, 0, 2]);
        assert_eq!(complete_report.valid_pairs, 10);
        assert!((complete_report.normalized_mean_score - 0.6).abs() < 1e-12);
        assert!((complete_report.normalized_pair_variance - 0.04).abs() < 1e-12);
        assert!((complete_report.standard_error - 0.04_f64.sqrt() / 10.0_f64.sqrt()).abs() < 1e-12);
        // 平均0.6と標準誤差 sqrt(0.004) から、ロジスティックEloへ独立に換算した値。
        for (text, expected) in [
            (&complete_report.elo, 70.436_503_622_272),
            (&complete_report.elo_ci95[0], -16.662_769_240_665),
            (&complete_report.elo_ci95[1], 167.498_137_446_258),
        ] {
            let actual = text.parse::<f64>().unwrap();
            assert!(
                (actual - expected).abs() < 1e-9,
                "Elo: {actual} != {expected}"
            );
        }
        assert_eq!(complete_report.total_cpu_time_ns, Some(10_000_000_000));
        assert!((complete_report.variance_time_product.unwrap() - 40_000_000.0).abs() < 1e-6);
        assert!((complete_report.evidence_per_cpu_second.unwrap() - 0.25).abs() < 1e-12);
        assert!((complete_report.valid_pairs_per_hour - 1_800.0).abs() < 1e-12);
        // 1〜20 nsの標本。中央値は中央2値(10, 11)の切り捨て平均、p95は19番目。
        assert_eq!(complete_report.game_wall_time_median_ns, 10);
        assert_eq!(complete_report.game_wall_time_p95_ns, 19);
        assert_eq!(
            complete_report.conservative_concurrent_peak_rss_bytes,
            Some(2_400)
        );
        assert_eq!(complete_report.leaves_one_physical_core, Some(true));

        // docs/guides/sprt.md「異常時の裁定」「測定結果の記録」: クラッシュは反則負けとして
        // Eloと異常件数へ算入する。終了済みプロセスの資源が欠測しても、その統計を
        // 失わず、欠測値へ依存する集計だけをnullとして明示する。
        let pair_path = run_dir.join("pairs/00000000000000000001.json");
        let complete_pair: serde_json::Value = read_json(&pair_path).unwrap();
        let mut missing_rss_pair = complete_pair.clone();
        missing_rss_pair["games"][0]["termination"] = serde_json::json!({
            "kind": "forfeit",
            "loser": "black",
            "reason": "crash"
        });
        missing_rss_pair["games"][0]["baseline_peak_rss_bytes"] = serde_json::Value::Null;
        std::fs::write(&pair_path, serde_json::to_vec(&missing_rss_pair).unwrap()).unwrap();

        let missing_rss_report = report(&run_dir).unwrap();
        assert_eq!(missing_rss_report.pentanomial, [0, 0, 8, 0, 2]);
        assert_eq!(missing_rss_report.engine_failures.crashes, 1);
        assert_eq!(
            missing_rss_report
                .missing_resource_observations
                .baseline_peak_rss,
            1
        );
        assert_eq!(missing_rss_report.total_cpu_time_ns, Some(10_000_000_000));
        assert!((missing_rss_report.variance_time_product.unwrap() - 40_000_000.0).abs() < 1e-6);
        assert_eq!(missing_rss_report.maximum_game_peak_rss_bytes, None);
        assert_eq!(
            missing_rss_report.conservative_concurrent_peak_rss_bytes,
            None
        );
        assert_eq!(missing_rss_report.conservative_memory_fraction, None);
        let output = serde_json::to_value(&missing_rss_report).unwrap();
        assert_eq!(
            output.get("maximum_game_peak_rss_bytes"),
            Some(&serde_json::Value::Null)
        );
        assert_eq!(
            output["missing_resource_observations"]["baseline_peak_rss"],
            1
        );

        // 同じ契約をCPU時間の欠測にも適用する。主指標の比較だけは、算出不能な値を
        // 推測せずに明示エラーとする。
        missing_rss_pair["games"][0]["baseline_cpu_time_ns"] = serde_json::Value::Null;
        std::fs::write(&pair_path, serde_json::to_vec(&missing_rss_pair).unwrap()).unwrap();
        let missing_cpu_report = report(&run_dir).unwrap();
        assert_eq!(missing_cpu_report.engine_failures.crashes, 1);
        assert_eq!(
            missing_cpu_report
                .missing_resource_observations
                .baseline_cpu_time,
            1
        );
        assert_eq!(missing_cpu_report.total_cpu_time_ns, None);
        assert_eq!(missing_cpu_report.average_cpu_time_per_valid_pair_ns, None);
        assert_eq!(missing_cpu_report.variance_time_product, None);
        assert_eq!(missing_cpu_report.evidence_per_cpu_second, None);
        let error = match compare(&missing_cpu_report, &complete_report) {
            Ok(_) => panic!("comparison must reject unavailable primary metrics"),
            Err(error) => error,
        };
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("unavailable"));

        std::fs::write(&pair_path, serde_json::to_vec(&complete_pair).unwrap()).unwrap();

        let mut manifest: serde_json::Value = read_json(&run_dir.join("manifest.json")).unwrap();
        // CECPエンジンはUSIのThreads既定値を報告しない。1ワーカーと推測せず、
        // ワーカー数に依存する補助指標だけをnullとして他の集計を維持する。
        manifest["engine_threads"]["baseline"] = serde_json::Value::Null;
        std::fs::write(
            run_dir.join("manifest.json"),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        let missing_threads_report = report(&run_dir).unwrap();
        assert_eq!(missing_threads_report.pentanomial, [0, 0, 8, 0, 2]);
        assert_eq!(
            missing_threads_report.total_cpu_time_ns,
            Some(10_000_000_000)
        );
        assert_eq!(missing_threads_report.maximum_engine_threads, None);
        assert_eq!(missing_threads_report.leaves_one_physical_core, None);
        assert!(!missing_threads_report.missing_engine_threads.candidate);
        assert!(missing_threads_report.missing_engine_threads.baseline);
        let output = serde_json::to_value(&missing_threads_report).unwrap();
        assert_eq!(
            output.get("maximum_engine_threads"),
            Some(&serde_json::Value::Null)
        );
        assert_eq!(output["missing_engine_threads"]["baseline"], true);
    }

    #[test]
    fn report_rejects_missing_pair_number_between_valid_records() {
        let run_dir = calibration_with_pairs(&[(2, [1, 2]), (2, [3, 4]), (4, [5, 6])]);
        std::fs::remove_file(run_dir.join("pairs/00000000000000000002.json")).unwrap();

        let error = report(&run_dir)
            .err()
            .expect("a missing pair must be rejected");
        assert!(
            matches!(error, ReportError::MissingPairNumber(2)),
            "{error:?}"
        );
    }

    #[test]
    fn report_rejects_pair_record_number_different_from_filename() {
        let run_dir = calibration_with_pairs(&[(2, [1, 2]), (4, [3, 4])]);
        let path = run_dir.join("pairs/00000000000000000002.json");
        let mut pair: serde_json::Value = read_json(&path).unwrap();
        pair["pair_number"] = serde_json::json!(3);
        std::fs::write(&path, serde_json::to_vec(&pair).unwrap()).unwrap();

        let error = report(&run_dir)
            .err()
            .expect("a mismatched record must be rejected");
        assert!(
            matches!(
                error,
                ReportError::PairNumberMismatch {
                    filename: 2,
                    record: 3
                }
            ),
            "{error:?}"
        );
    }

    #[test]
    fn report_rejects_gsprt_before_reading_pair_records() {
        let run_dir = calibration_directory();
        let path = run_dir.join("manifest.json");
        let mut manifest: serde_json::Value = read_json(&path).unwrap();
        manifest["mode"] = serde_json::json!({
            "kind": "gsprt",
            "h0_elo": 0.0,
            "h1_elo": 5.0,
            "alpha": 0.05,
            "beta": 0.05
        });
        std::fs::write(&path, serde_json::to_vec(&manifest).unwrap()).unwrap();

        let error = report(&run_dir)
            .err()
            .expect("GSPRT must not be accepted for calibration");
        assert!(matches!(error, ReportError::ModeMismatch), "{error:?}");
    }

    // docs/plans/archived/movetime-deadline.md: 集計対象は時間制御のままであり、movetimeもdepthも拒否する。
    #[test]
    fn report_rejects_movetime_and_fixed_limits() {
        let run_dir = calibration_directory();
        let manifest_path = run_dir.join("manifest.json");
        let original: serde_json::Value = read_json(&manifest_path).unwrap();
        let movetime =
            serde_json::json!({"kind": "movetime", "movetime_ms": 300, "timemargin_ms": 100});
        let depth = serde_json::json!({"kind": "fixed", "depth": 1, "nodes": null});
        let other_time = serde_json::json!({"kind": "time", "base_ms": 20_000, "increment_ms": 100, "byoyomi_ms": 0});
        for (candidate, baseline) in [
            (movetime.clone(), movetime),
            (depth.clone(), depth),
            (original["candidate"]["limit"].clone(), other_time),
        ] {
            let mut manifest = original.clone();
            manifest["candidate"]["limit"] = candidate;
            manifest["baseline"]["limit"] = baseline;
            std::fs::write(&manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();
            let error = report(&run_dir).err().unwrap();
            assert!(
                matches!(error, ReportError::TimeControlMismatch),
                "{error:?}"
            );
        }
    }

    // [`report`]は現行版だけを受理し、それ以外を版のエラーで拒否する。
    #[test]
    fn report_rejects_old_versions_before_decoding_new_fields() {
        for version in [4, 7, FORMAT_VERSION + 1] {
            let run_dir = temporary_directory();
            File::create(run_dir.join(".match_runner.lock")).unwrap();
            std::fs::write(
                run_dir.join("manifest.json"),
                format!("{{\"format_version\":{version}}}"),
            )
            .unwrap();
            let error = report(&run_dir).err().unwrap();
            assert!(
                matches!(&error, ReportError::FormatVersion(found) if *found == serde_json::json!(version)),
                "{error:?}"
            );
        }
    }

    #[test]
    fn report_rejects_missing_required_engine_fields() {
        let run_dir = calibration_directory();
        let path = run_dir.join("manifest.json");
        let original: serde_json::Value = read_json(&path).unwrap();
        for side in ["candidate", "baseline"] {
            for field in ["options", "network_sha256"] {
                let mut manifest = original.clone();
                manifest[side]
                    .as_object_mut()
                    .unwrap()
                    .remove(field)
                    .unwrap();
                std::fs::write(&path, serde_json::to_vec(&manifest).unwrap()).unwrap();
                let files = || {
                    ["manifest.json", "invocations.json", "summary.json"]
                        .map(|name| std::fs::read(run_dir.join(name)).unwrap())
                };
                let before = files();

                let error = report(&run_dir)
                    .err()
                    .expect("missing required engine field");

                let ReportError::InvalidManifest(source) = error else {
                    panic!("{side}.{field}: {error:?}");
                };
                assert!(source.is_data(), "{side}.{field}: {source:?}");
                assert_eq!(
                    source.to_string(),
                    format!("missing field `{field}`"),
                    "{side}.{field}"
                );
                assert_eq!(files(), before, "{side}.{field}");
            }
        }
    }
}
