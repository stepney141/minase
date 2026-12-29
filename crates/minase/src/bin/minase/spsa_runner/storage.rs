//! 実行条件と起動の保存、および適用順によるθの復元。
//!
//! # SPSAの実行ディレクトリ
//!
//! JSONにはマジックも版欄もなく、UTF-8で各構造体のフィールド名をキーとして保存する。
//! `manifest.json`は[`Manifest`]を1個保存する。
//! `engine`は[`EngineIdentity`]、`engine_sha256`はセッションの開始時の実行ファイル全体のSHA-256文字列である。
//! `options`は固定のUSIオプションの名前と値の組を指定順に並べた配列である。
//! `network_sha256`は準備で報告されたファイル全体のSHA-256文字列で、未報告なら`null`である。
//! `settings`は`parameters`、`alpha`、`gamma`、`a`、`iterations`、`pairs_per_iteration`、`seed`、`concurrency`を持つ。
//! `parameters`は係数順の配列で、各要素の`name`、`start`、`min`、`max`、`c_end`、`r_end`は[`super::params::Parameter`]に従う。
//! `alpha`と`gamma`は利得の減衰指数、`a`は安定化定数、`iterations`は総反復数である。
//! `pairs_per_iteration`は1反復のペア数、`seed`は基本シード、`concurrency`は同時対局ペア数である。
//! `each`は探索制限の文字列、`rules_source`は規則指定の原文（ファイルなら有効な行を`+`でつないだ文字列）、
//! `canonical_rules`は規則の正準文字列である。
//! `max_ply`は手数上限u32、`response_timeout_secs`は応答待ち秒数u64である。
//!
//! `invocations.json`は起動順の配列で、各要素は`runner`と`cpu`を持つ。
//! `runner`は`version`と`sha256`、`cpu`は`model`、`physical_cores`、`logical_cores`、`physical_memory_bytes`を持つ。
//! それぞれの意味と型は[`HarnessRecord`]と[`CpuRecord`]に従い、欠測の任意値は`null`である。
//!
//! `iterations/<20桁の反復番号>.json`は[`IterationRecord`]を1個保存する。
//! `k`は1起算の反復番号u64、`application`は1起算の更新適用番号u64で、並列実行では順序が異なり得る。
//! `flip`は係数順の−1または1の配列、`theta`は更新後の実数係数の配列、`d`は反復内の勝ち数と負け数の差i64である。
//! `pairs`の各要素は`values`、`category`、`terminations`、`failures`、`abnormal_games`を持つ。
//! `values`はペア通し番号u64の`number`と係数順のi32配列`plus`と`minus`を持つ。
//! `category`は候補側であるθ+のペア分類0〜4か`null`、`terminations`は2局の終局理由である。
//! `abnormal_games`は反則負けの局だけを収め、各要素の`opening`と`game`は[`minase::harness::PairRecord`]に従う。
//! `failures`は反復全体と各ペアの両方にあり、`illegal_moves`、`crashes`、`timeouts`、`time_forfeits`、`rejected_moves`の件数をu64で持つ。
//!
//! `.manifest.json.tmp`、`.invocations.json.tmp`、`iterations/.<20桁の反復番号>.json.tmp`は確定前の一時ファイルである。
//! `.match_runner.lock`とJSONの原子的保存は[`minase::harness::lock_run_directory`]に従う。
//! θ専用ファイルや`summary.json`は作らず、反復の保存記録から最終値を再計算する。

use super::model::{IterationRecord, Settings, flips, update};
use minase::harness::{
    CpuRecord, EngineIdentity, FailureCounts, HarnessRecord, ResumeError, RunLock,
    TerminationRecord, atomic_replace_json, atomic_write_json, cpu_record, failure_from_stored,
    harness_record, lock_run_directory, notify_invocation_change,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

/// 新規作成時に固定する実行条件。再開の条件はこの`manifest.json`だけから読む。
/// 調整対象がコミット指定なら完全コミットハッシュを照合し、再ビルドによるSHA-256の変化を認める。
/// 起動コマンド指定なら、セッションの開始時の実行ファイルのSHA-256である`engine_sha256`と照合する。
/// manifestを再開条件の正とする理由は`docs/adr/resume-from-the-manifest-and-accept-rebuilt-tuning-commits.md`にある。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Manifest {
    pub engine: EngineIdentity,
    /// セッションの開始時の実行ファイルのSHA-256。
    pub engine_sha256: String,
    pub options: Vec<(String, String)>,
    #[serde(deserialize_with = "minase::harness::deserialize_network_sha256")]
    pub network_sha256: Option<minase::harness::NetworkSha256>,
    pub settings: Settings,
    pub each: String,
    pub rules_source: String,
    pub canonical_rules: String,
    pub max_ply: u32,
    pub response_timeout_secs: u64,
}

/// 実行プログラムと測定機の起動記録。
/// 初回は作成時に保存し、再開時は未完了の反復がある起動でだけ追記する。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Invocation {
    pub runner: HarnessRecord,
    pub cpu: CpuRecord,
}

impl Invocation {
    fn current() -> io::Result<Self> {
        Ok(Self {
            runner: harness_record()?,
            cpu: cpu_record()?,
        })
    }
}

/// 排他ロックを保持し、実行条件と反復記録を保存する。
///
/// ディレクトリは`manifest.json`、`invocations.json`、および1反復1ファイルの`iterations/`からなる。
/// 反復のファイルは一時ファイルからの改名で原子的に確定する。
/// θの現在値は別ファイルに持たず、反復記録だけを正として[`validate_chain`]で復元するため、
/// 2ファイル間で記録とθが食い違うことはない。
/// 書きかけの一時ファイルを削除するのは再開時だけである。
#[derive(Debug)]
pub(super) struct Store {
    pub manifest: Manifest,
    invocations: Vec<Invocation>,
    resumed: bool,
    root: PathBuf,
    _lock: RunLock,
}

pub(super) fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn read_json<T: for<'a> Deserialize<'a>>(path: &Path) -> io::Result<T> {
    let bytes = fs::read(path)?;
    serde_json::from_slice(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

impl Store {
    pub fn create(root: &Path, manifest: &Manifest) -> io::Result<Self> {
        let invocations = vec![Invocation::current()?];
        fs::create_dir(root)?;
        let lock = lock_run_directory(root)?;
        fs::create_dir(root.join("iterations"))?;
        atomic_write_json(
            root,
            &root.join(".manifest.json.tmp"),
            &root.join("manifest.json"),
            manifest,
        )?;
        atomic_write_json(
            root,
            &root.join(".invocations.json.tmp"),
            &root.join("invocations.json"),
            &invocations,
        )?;
        Ok(Self {
            manifest: manifest.clone(),
            invocations,
            resumed: false,
            root: root.to_owned(),
            _lock: lock,
        })
    }

    pub fn resume(root: &Path) -> io::Result<(Self, BTreeMap<u64, IterationRecord>)> {
        let lock = lock_run_directory(root)?;
        let manifest = read_manifest(root)?;
        let invocations: Vec<Invocation> = read_json(&root.join("invocations.json"))?;
        if invocations.is_empty() {
            return Err(ResumeError::EmptyInvocations.into());
        }
        let records = read_iterations(root, manifest.settings.iterations)?;
        validate_chain(&manifest.settings, &records)?;
        // 書きかけの記録を削除するのは、再開するときだけである。
        for entry in fs::read_dir(root.join("iterations"))? {
            let entry = entry?;
            if entry.file_name().to_str().is_some_and(is_temporary) {
                fs::remove_file(entry.path())?;
            }
        }
        Ok((
            Self {
                manifest,
                invocations,
                resumed: true,
                root: root.to_owned(),
                _lock: lock,
            },
            records,
        ))
    }

    /// 未完了の反復を再開する直前に起動を追記する。
    pub fn begin_invocation(&self) -> io::Result<()> {
        if self.resumed {
            let current = Invocation::current()?;
            let previous = self
                .invocations
                .last()
                .ok_or(ResumeError::EmptyInvocations)?;
            notify_invocation_change(
                &current.runner,
                &current.cpu,
                &previous.runner,
                &previous.cpu,
            );
            let mut invocations = self.invocations.clone();
            invocations.push(current);
            atomic_replace_json(
                &self.root,
                &self.root.join(".invocations.json.tmp"),
                &self.root.join("invocations.json"),
                &invocations,
            )?;
        }
        Ok(())
    }

    pub fn save(&self, record: &IterationRecord) -> io::Result<()> {
        let directory = self.root.join("iterations");
        atomic_write_json(
            &directory,
            &directory.join(format!(".{:020}.json.tmp", record.k)),
            &directory.join(format!("{:020}.json", record.k)),
            record,
        )
    }
}

/// 適用順に更新を再計算し、記録と一致する最後のθを返す。
///
/// 適用番号の連続性、反復番号の範囲と重複、摂動の符号の再現、
/// 各ペアの番号と係数の次元および範囲、手数上限と分類の対応を検査する。
/// 終局理由から数えた異常件数と異常局の記録、反復内の集計値も照合する。
/// 保存θと再計算θは、全成分でビット単位に一致しなければならない。
pub(super) fn validate_chain(
    settings: &Settings,
    records: &BTreeMap<u64, IterationRecord>,
) -> io::Result<Vec<f64>> {
    let mut by_application: Vec<_> = records.values().collect();
    by_application.sort_by_key(|r| r.application);
    let mut theta = settings.initial_theta();
    let mut numbers = BTreeSet::new();
    for (index, record) in by_application.iter().enumerate() {
        if record.application != index as u64 + 1
            || record.k == 0
            || record.k > settings.iterations
            || !numbers.insert(record.k)
        {
            return Err(invalid(
                "application numbers must be unique and contiguous from 1",
            ));
        }
        if record.flip != flips(settings, record.k)
            || record.pairs.len() != settings.pairs_per_iteration
            || record.theta.len() != theta.len()
        {
            return Err(invalid("invalid iteration dimensions or flip"));
        }
        let mut failures = FailureCounts::default();
        for (j, pair) in record.pairs.iter().enumerate() {
            if pair.values.number
                != (record.k - 1) * settings.pairs_per_iteration as u64 + j as u64 + 1
                || pair.category.is_some_and(|c| c > 4)
                || pair.values.plus.len() != theta.len()
                || pair.values.minus.len() != theta.len()
            {
                return Err(invalid("invalid pair number, category or dimensions"));
            }
            for ((p, plus), minus) in settings
                .parameters
                .iter()
                .zip(&pair.values.plus)
                .zip(&pair.values.minus)
            {
                if !(p.min..=p.max).contains(plus) || !(p.min..=p.max).contains(minus) {
                    return Err(invalid("saved integer outside parameter range"));
                }
            }
            // 手数上限で打ち切った局を含むペアだけが破棄され、分類を持たない。
            let cutoff = pair
                .terminations
                .iter()
                .any(|t| matches!(t, TerminationRecord::Cutoff));
            if cutoff != pair.category.is_none() {
                return Err(invalid("pair category does not match cutoff terminations"));
            }
            let mut observed = FailureCounts::default();
            for termination in &pair.terminations {
                if let TerminationRecord::Forfeit { reason, .. } = termination {
                    observed.record(failure_from_stored(*reason));
                }
            }
            if observed != pair.failures {
                return Err(invalid("failure counts do not match terminations"));
            }
            let abnormal: Vec<_> = pair
                .terminations
                .iter()
                .filter(|t| matches!(t, TerminationRecord::Forfeit { .. }))
                .collect();
            if abnormal.len() != pair.abnormal_games.len()
                || abnormal
                    .iter()
                    .zip(&pair.abnormal_games)
                    .any(|(t, saved)| **t != saved.game.termination)
            {
                return Err(invalid("abnormal game records do not match terminations"));
            }
            failures.add(observed);
        }
        if record.d != record.pairs.iter().map(|p| p.difference()).sum::<i64>()
            || record.failures != failures
        {
            return Err(invalid("iteration totals do not match pairs"));
        }
        theta = update(settings, &theta, record.k, &record.flip, record.d);
        if theta
            .iter()
            .zip(&record.theta)
            .any(|(a, b)| a.to_bits() != b.to_bits())
        {
            return Err(invalid("saved theta does not match application chain"));
        }
    }
    Ok(theta)
}

/// ロックを保持する呼び出し側へ、保存された実行条件を返す。
pub(super) fn read_manifest(root: &Path) -> io::Result<Manifest> {
    read_json(&root.join("manifest.json"))
}

fn is_temporary(name: &str) -> bool {
    name.strip_prefix('.')
        .and_then(|s| s.strip_suffix(".json.tmp"))
        .is_some_and(|s| s.len() == 20 && s.bytes().all(|b| b.is_ascii_digit()))
}

/// 反復記録を読む。一時ファイルは変更せずに無視する。
pub(super) fn read_iterations(
    root: &Path,
    iterations: u64,
) -> io::Result<BTreeMap<u64, IterationRecord>> {
    let mut records = BTreeMap::new();
    let directory = root.join("iterations");
    for entry in fs::read_dir(&directory)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            return Err(invalid("unexpected non-file in iterations"));
        }
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| invalid("non-UTF-8 iteration filename"))?;
        if is_temporary(&name) {
            continue;
        }
        let k = name
            .strip_suffix(".json")
            .filter(|s| s.len() == 20 && s.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or_else(|| invalid("invalid iteration filename"))?;
        let record: IterationRecord = read_json(&entry.path())?;
        if record.k != k || k == 0 || k > iterations {
            return Err(invalid("iteration filename or number mismatch"));
        }
        if records.insert(k, record).is_some() {
            return Err(invalid("duplicate iteration"));
        }
    }
    Ok(records)
}
