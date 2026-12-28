//! SPSAで同一エンジンの探索係数と時間管理係数を調整する。

mod apply;
mod cli;
mod engine;
mod model;
mod params;
mod runner;
mod storage;
mod summary;

pub(super) use cli::Arguments;
use cli::Command;
use engine::{resolve_engine, restore_engine};
use minase::harness::*;
use minase_core::Rules;
use model::{ALPHA, GAMMA, Settings, validate_settings};
use params::{declarations, parse_parameters};
use std::{
    collections::BTreeMap,
    fs, io,
    time::{Duration, Instant},
};
use storage::{Manifest, Store};
use summary::{failure_text, parameter_line, print_theta};

fn execute(arguments: Arguments, engine_args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(Command::Apply { run_dir, source }) = &arguments.command {
        let report = apply::apply(run_dir, source)?;
        use std::io::Write;
        io::stdout()
            .lock()
            .write_all(report.as_bytes())
            .map_err(apply::ApplyError::AfterWrite)?;
        return Ok(());
    }
    if let Some(Command::Params { engine, .. }) = arguments.command {
        let (path, args, _) = engine::resolve_command(&engine, engine_args)?;
        for d in declarations(&probe_usi_options(&path, &args, Duration::from_secs(120))?)? {
            println!("{}", parameter_line(&d));
        }
        return Ok(());
    }
    let (store, saved, player, rules) = match (&arguments.run_dir, &arguments.resume) {
        (Some(path), None) => {
            let (manifest, player, rules) = new_session(&arguments, engine_args)?;
            (
                Store::create(path, &manifest)?,
                BTreeMap::new(),
                player,
                rules,
            )
        }
        (None, Some(path)) => {
            let (store, saved) = Store::resume(path)?;
            let rules = crate::match_runner::checked_manifest_rules(
                &store.manifest.rules_source,
                &store.manifest.canonical_rules,
            )?;
            let mut player = restore_engine(&store.manifest)?;
            player.options = store.manifest.options.clone();
            let defaults = probe_engine_defaults(
                &player,
                false,
                Duration::from_secs(store.manifest.response_timeout_secs),
            )?;
            if defaults.network_sha256 != store.manifest.network_sha256 {
                return Err(NetworkError::Mismatch {
                    recorded: store.manifest.network_sha256.clone(),
                    received: defaults.network_sha256,
                }
                .into());
            }
            player.network_sha256 = store.manifest.network_sha256.clone();
            (store, saved, player, rules)
        }
        _ => unreachable!("clap requires exactly one operation"),
    };
    let manifest = &store.manifest;
    let timeout = Duration::from_secs(manifest.response_timeout_secs);
    if (saved.len() as u64) < manifest.settings.iterations {
        store.begin_invocation()?;
    }
    println!("session {}", serde_json::to_string(&manifest)?);
    #[expect(clippy::disallowed_methods, reason = "SPSAの測定開始時刻を記録する")]
    let start = Instant::now();
    let settings = &manifest.settings;
    let summary = runner::run(
        settings,
        &saved,
        |values, stop| {
            let configure = |integers: &[i32]| {
                let mut configured = player.clone();
                configured.options = manifest.options.clone();
                configured.options.extend(
                    settings
                        .parameters
                        .iter()
                        .zip(integers)
                        .map(|(p, value)| (format!("Tune_{}", p.name), value.to_string())),
                );
                configured.network_sha256 = manifest.network_sha256.clone();
                configured
            };
            run_pair(
                rules,
                &manifest.rules_source,
                settings.seed,
                values.number,
                manifest.max_ply,
                &configure(&values.plus),
                &configure(&values.minus),
                timeout,
                false,
                stop,
            )
            .map_err(io::Error::other)
        },
        |record| {
            store.save(record)?;
            println!(
                "iteration {} applied {}: D={} {}",
                record.k,
                record.application,
                record.d,
                failure_text(record.failures)
            );
            if record.application % 100 == 0 {
                print_theta(settings, &record.theta);
            }
            Ok(())
        },
    )?;
    print_theta(settings, &summary.theta);
    for (p, value) in settings.parameters.iter().zip(&summary.theta) {
        println!(
            "{}: start={} start_integer={} final={} final_integer={}",
            p.name,
            p.start,
            p.start.round() as i32,
            value,
            value.round() as i32
        );
    }
    println!(
        "summary: applied={} valid_pairs={} discarded_pairs={}",
        summary.applied, summary.valid_pairs, summary.discarded_pairs
    );
    println!("engine_failures: {}", failure_text(summary.failures));
    #[expect(
        clippy::disallowed_methods,
        reason = "SPSAの測定にかかった時間を報告する"
    )]
    let elapsed = start.elapsed();
    println!("elapsed: {:.6} s", elapsed.as_secs_f64());
    Ok(())
}

fn new_session(
    arguments: &Arguments,
    engine_args: &[String],
) -> Result<(Manifest, PlayerConfig, Rules), Box<dyn std::error::Error>> {
    // 必須引数の存在はclapが検査済み。
    let argument = arguments.rules.as_ref().expect("required rules");
    let rules_source = argument.source.clone();
    let rules = argument.rules;
    let each = arguments.each.expect("required each");
    let mut player = resolve_engine(
        arguments.engine.clone().expect("required engine"),
        engine_args,
        each,
        &rules_source,
    )?;
    let timeout = Duration::from_secs(arguments.response_timeout);
    player.options = arguments.options.clone();
    player.network_sha256 = probe_engine_defaults(&player, true, timeout)?.network_sha256;
    let parameters = parse_parameters(
        &fs::read_to_string(arguments.params.as_ref().expect("required params"))?,
        &declarations(&probe_usi_options(&player.path, &player.args, timeout)?)?,
    )?;
    let iterations = arguments.iterations.expect("required iterations");
    let settings = Settings {
        parameters,
        alpha: ALPHA,
        gamma: GAMMA,
        a: 0.1 * iterations as f64,
        iterations,
        pairs_per_iteration: arguments.pairs_per_iteration.expect("required pairs").get(),
        seed: arguments.seed.expect("required seed"),
        concurrency: arguments.concurrency.expect("required concurrency").get(),
    };
    validate_settings(&settings)?;
    let manifest = Manifest {
        options: player.options.clone(),
        network_sha256: player.network_sha256.clone(),
        engine: player.identity.clone(),
        engine_sha256: sha256_file(&player.path)?,
        settings,
        each: each.cli_text(),
        rules_source,
        canonical_rules: rules.to_string(),
        max_ply: arguments.max_ply,
        response_timeout_secs: arguments.response_timeout,
    };
    Ok((manifest, player, rules))
}

pub(super) fn main(arguments: Arguments) {
    if let Err(error) = arguments.validate_options() {
        super::subcommand_command(&["spsa"])
            .error(clap::error::ErrorKind::ValueValidation, error)
            .exit();
    }
    let engine_args = match arguments.parse_engine_args() {
        Ok(args) => args,
        Err(error) => error.exit(),
    };
    if let Err(error) = execute(arguments, &engine_args) {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests;
