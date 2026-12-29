//! コミット対コミットの自己対局測定ハーネス。
//!
//! 実行ディレクトリのファイルと各欄の仕様は書き手の[`storage`]に定める。

mod cli;
mod manifest;
mod replay;
mod resume;
mod scheduler;
mod storage;
mod summary;

use clap::error::ErrorKind;
pub(super) use cli::Arguments;
pub(crate) use cli::parse_usi_option;
use cli::time_seed;
pub(crate) use cli::{RuleInput, RuleSetArgument};
use manifest::run_manifest;
use minase::harness::*;
use minase::stats::{GSPRT_H1_ELO, GsprtDecision};
use minase_core::Rules;
use replay::{completed_pair_from_record, ponder_summary};
use scheduler::{WorkerError, accept_completed_pair, run_worker_pool};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::process;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
pub(super) use storage::FORMAT_VERSION;

#[derive(Debug)]
struct CanonicalRulesMismatch;

impl std::fmt::Display for CanonicalRulesMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("canonical_rules does not match rules_source")
    }
}

impl std::error::Error for CanonicalRulesMismatch {}

pub(super) fn checked_manifest_rules(source: &str, canonical: &str) -> std::io::Result<Rules> {
    use std::io::{Error, ErrorKind};

    let rules: Rules = source
        .parse()
        .map_err(|error| Error::new(ErrorKind::InvalidData, error))?;
    if rules.to_string() != canonical {
        return Err(Error::new(ErrorKind::InvalidData, CanonicalRulesMismatch));
    }
    Ok(rules)
}
use storage::{ManifestMode, RunStore};
use summary::{integrate_pair_statistics, print_elo_summary, print_gsprt_summary};

/// 単独のプリセットは規則コードの版とも共有できるので、入力時の綴りを保つ。
/// それ以外は差分指定を持たない版でも読める正準文字列で送る。
pub(super) fn rule_set_text<'a>(source: &'a str, canonical: &'a str) -> &'a str {
    if source.contains('+') {
        canonical
    } else {
        source
    }
}

/// 新規実行の両エンジンの設定を、事前照会や対局の起動より前に解決する。
fn resolve_new_players(
    arguments: &Arguments,
    rule_argument: &RuleSetArgument,
) -> Result<(PlayerConfig, PlayerConfig), (EngineSide, std::io::Error)> {
    let rule_set_text = rule_set_text(&rule_argument.source, &rule_argument.canonical);
    let (candidate_limit, baseline_limit) = arguments.search_limits();
    let candidate = resolve_player(
        arguments.candidate.clone(),
        candidate_limit,
        arguments.candidate_hash,
        rule_set_text,
        arguments.options.candidate_option.clone(),
        arguments
            .candidate_args
            .as_ref()
            .map(|args| args.split_whitespace().map(str::to_owned).collect()),
    )
    .map_err(|error| (EngineSide::Candidate, error))?;
    let baseline = resolve_player(
        arguments.baseline.clone(),
        baseline_limit,
        arguments.baseline_hash,
        rule_set_text,
        arguments.options.baseline_option.clone(),
        arguments
            .baseline_args
            .as_ref()
            .map(|args| args.split_whitespace().map(str::to_owned).collect()),
    )
    .map_err(|error| (EngineSide::Baseline, error))?;
    Ok((candidate, baseline))
}

/// 引数を検証し、ワーカープールでペア対局を実行して集計を出力する。
pub(super) fn main(mut arguments: Arguments) {
    if let Err(error) = arguments.validate_options() {
        error.exit();
    }
    if let Err(error) = arguments.validate_startup_args() {
        error.exit();
    }
    if let Err(error) = arguments.validate_ponder() {
        crate::subcommand_command(&["match", "run"])
            .error(ErrorKind::ValueValidation, error)
            .exit();
    }
    if let Err(error) = arguments.validate_resume_mode() {
        error.exit();
    }
    if arguments.run_dir.is_some() && arguments.mode.is_none() {
        crate::subcommand_command(&["match", "run"])
            .error(
                ErrorKind::MissingSubcommand,
                "a new run requires a mode subcommand",
            )
            .exit();
    }
    let (store, saved_records, rules, candidate, baseline) = if let Some(path) = &arguments.resume {
        let (store, records) =
            RunStore::resume(path, arguments.target_pairs).unwrap_or_else(|error| {
                eprintln!("failed to resume run directory {}: {error}", path.display());
                process::exit(1);
            });
        resume::verify_mode(arguments.mode.as_ref(), &store.manifest.mode).unwrap_or_else(
            |error| {
                eprintln!("failed to restore experiment: {error}");
                process::exit(1);
            },
        );
        let (rules, candidate, baseline) =
            resume::restore(&store.manifest).unwrap_or_else(|error| {
                eprintln!("failed to restore experiment: {error}");
                process::exit(1);
            });
        (store, records, rules, candidate, baseline)
    } else {
        let rule_argument = arguments.rule_input.load().unwrap_or_else(|error| {
            eprintln!("failed to load rules: {error}");
            process::exit(1);
        });
        let rules = rule_argument.rules;
        let base_seed = match arguments.seed {
            Some(seed) => seed,
            None => match time_seed() {
                Ok(seed) => seed,
                Err(error) => {
                    eprintln!("failed to generate a seed from the current time: {error}");
                    process::exit(1);
                }
            },
        };
        let (target_pairs, manifest_mode) = arguments
            .mode
            .as_ref()
            .expect("new run mode was validated")
            .new_run_settings()
            .unwrap_or_else(|error| {
                crate::subcommand_command(&["match", "run", "gsprt"])
                    .error(ErrorKind::ValueValidation, error.to_string())
                    .exit()
            });
        let (candidate, baseline) =
            resolve_new_players(&arguments, &rule_argument).unwrap_or_else(|(side, error)| {
                eprintln!("failed to resolve {side} engine: {error}");
                process::exit(1);
            });
        let manifest = match run_manifest(
            &candidate,
            &baseline,
            rule_argument,
            manifest_mode,
            base_seed,
            arguments.max_ply,
            arguments.response_timeout,
            arguments.concurrency,
            arguments.ponder,
        ) {
            Ok(manifest) => manifest,
            Err(error) => {
                eprintln!("failed to identify the experiment environment: {error}");
                process::exit(1);
            }
        };
        let path = arguments
            .run_dir
            .as_ref()
            .expect("clap requires a run directory");
        let store = RunStore::create(path, manifest, target_pairs).unwrap_or_else(|error| {
            eprintln!("failed to create run directory {}: {error}", path.display());
            process::exit(1);
        });
        (store, BTreeMap::new(), rules, candidate, baseline)
    };
    let manifest = &store.manifest;
    let mut candidate = candidate;
    let mut baseline = baseline;
    candidate.network_sha256 = manifest.candidate.network_sha256.clone();
    baseline.network_sha256 = manifest.baseline.network_sha256.clone();
    let target_pairs = store.target_pairs;
    let concurrency = manifest.concurrency;
    let base_seed = manifest.seed;
    let max_ply = manifest.max_ply;
    let ponder = manifest.ponder;
    let use_gsprt = matches!(manifest.mode, ManifestMode::Gsprt { .. });
    let rules_text = &manifest.canonical_rules;
    let response_timeout = Duration::from_secs(manifest.response_timeout_secs);
    println!("run_dir: {}", store.path().display());
    println!("rules: {rules_text}");
    println!("seed: {base_seed}");
    if let ManifestMode::Gsprt { hypotheses, .. } = manifest.mode {
        let (h0_elo, h1_elo) = hypotheses.elo();
        if h0_elo != 0.0 || h1_elo != GSPRT_H1_ELO {
            println!("hypotheses: elo0={h0_elo} elo1={h1_elo}");
        }
    }
    println!("max_ply: {max_ply}");
    println!("candidate: {}", candidate.name());
    println!("baseline: {}", baseline.name());
    println!("response_timeout: {} s", manifest.response_timeout_secs);

    let mut results = [0; 5];
    let mut valid_pairs = 0;
    let mut discarded_pairs = 0;
    let mut failures = FailureCounts::default();
    let mut decision = GsprtDecision::Continue;
    let stop = AtomicBool::new(false);
    let saved_numbers = saved_records.keys().copied().collect::<BTreeSet<_>>();
    let mut completed = BTreeMap::new();
    for (number, record) in saved_records {
        let pair = match completed_pair_from_record(
            record,
            rules,
            base_seed,
            max_ply,
            response_timeout,
            &candidate,
            &baseline,
        ) {
            Ok(pair) => pair,
            Err(error) => {
                eprintln!("saved pair {number} is invalid: {error}");
                process::exit(1);
            }
        };
        completed.insert(number, pair);
    }
    let mut next_to_integrate = 1_u64;
    while let Some(pair) = completed.remove(&next_to_integrate) {
        next_to_integrate = next_to_integrate
            .checked_add(1)
            .expect("pair number overflow");
        if !integrate_pair_statistics(
            pair,
            &mut results,
            &mut valid_pairs,
            &mut discarded_pairs,
            &mut failures,
            &mut decision,
            &manifest.mode,
            &stop,
            &mut std::io::stdout(),
        ) {
            break;
        }
    }
    let pending_jobs = (1..=target_pairs)
        .filter(|number| !saved_numbers.contains(number))
        .collect::<VecDeque<_>>();
    let has_new_work = !stop.load(Ordering::Acquire) && !pending_jobs.is_empty();
    if has_new_work && let Err(error) = store.begin_invocation() {
        eprintln!("failed to begin active wall time recording: {error}");
        process::exit(1);
    }
    #[expect(clippy::disallowed_methods, reason = "対局測定の開始時刻を記録する")]
    let start = Instant::now();
    let pool_result = run_worker_pool(
        concurrency,
        pending_jobs,
        &stop,
        (next_to_integrate, &mut decision),
        |pair_number, stop| {
            let pair = run_pair(
                rules,
                rules_text,
                base_seed,
                pair_number,
                max_ply,
                &candidate,
                &baseline,
                response_timeout,
                ponder,
                stop,
            )
            .map_err(WorkerError::Match)?;
            let Some(pair) = pair else {
                return Ok(None);
            };
            store
                .save_pair(&pair.record)
                .map_err(|source| WorkerError::SavePair {
                    number: pair_number,
                    source,
                })?;
            Ok(Some(pair))
        },
        |(next_to_integrate, decision)| {
            *next_to_integrate <= target_pairs
                && (!use_gsprt || **decision == GsprtDecision::Continue)
        },
        |pair, (next_to_integrate, decision), pending_jobs| {
            accept_completed_pair(
                pair,
                &mut completed,
                next_to_integrate,
                pending_jobs,
                |pair| {
                    integrate_pair_statistics(
                        pair,
                        &mut results,
                        &mut valid_pairs,
                        &mut discarded_pairs,
                        &mut failures,
                        decision,
                        &manifest.mode,
                        &stop,
                        &mut std::io::stdout(),
                    )
                },
            )
        },
        || store.checkpoint(invocation_elapsed(start)),
    );
    if let Err(errors) = pool_result {
        for error in errors.later {
            eprintln!("match execution failed: {error}");
        }
        eprintln!("match execution failed: {}", errors.first);
        process::exit(1);
    }
    if has_new_work && let Err(error) = store.finish_invocation(invocation_elapsed(start)) {
        eprintln!("failed to finalize active wall time: {error}");
        process::exit(1);
    }

    let ponder_counts = match ponder_summary(&store, rules, ponder, max_ply, target_pairs) {
        Ok(counts) => counts,
        Err(error) => {
            eprintln!("failed to replay ponder statistics: {error}");
            process::exit(1);
        }
    };
    for (name, counts) in ["candidate", "baseline"].into_iter().zip(ponder_counts) {
        println!(
            "ponder {name}: predictions={} illegal_predictions={} go_ponder={} hits={} moves={}",
            counts.predictions,
            counts.illegal_predictions,
            counts.starts,
            counts.hits,
            counts.moves
        );
    }

    if use_gsprt {
        print_gsprt_summary(
            &results,
            discarded_pairs,
            failures,
            decision,
            &manifest.mode,
            invocation_elapsed(start),
        );
    } else {
        print_elo_summary(
            &results,
            discarded_pairs,
            failures,
            invocation_elapsed(start),
        );
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "対局測定の経過時間を記録・報告する"
)]
fn invocation_elapsed(start: Instant) -> std::time::Duration {
    start.elapsed()
}

#[cfg(test)]
mod tests {
    use super::{Arguments, resolve_new_players, rule_set_text};
    use clap::Parser;

    #[test]
    fn new_match_applies_rule_set_text_to_both_players() {
        for (source, expected) in [
            (
                "jCsA+exhaustion:none",
                "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none",
            ),
            ("jCsA", "jCsA"),
        ] {
            let mut arguments =
                Arguments::try_parse_from(["match_runner", "--run-dir", "run", "--rules", source])
                    .unwrap();
            let rules = arguments.rule_input.load().unwrap();
            let (candidate, baseline) = resolve_new_players(&arguments, &rules).unwrap();
            assert_eq!(candidate.rule_set_text, expected, "candidate: {source}");
            assert_eq!(baseline.rule_set_text, expected, "baseline: {source}");
        }
    }

    #[test]
    fn engine_rule_set_text_keeps_only_standalone_presets_verbatim() {
        let jcsa = "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard";
        let no_exhaustion =
            "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none";
        for (source, canonical, expected) in [
            ("JCSA", jcsa, "JCSA"),
            ("jCsA", jcsa, "jCsA"),
            ("JCSA+exhaustion:none", no_exhaustion, no_exhaustion),
            (
                "exhaustion:standard+repetition:fourfold-draw+lion-counter:protected+promotion:standard",
                jcsa,
                jcsa,
            ),
        ] {
            assert_eq!(rule_set_text(source, canonical), expected, "{source}");
        }
    }
}
