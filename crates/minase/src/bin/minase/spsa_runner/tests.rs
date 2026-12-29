//! 更新則の参照値、摂動の符号、確率的な丸め、および再開を検査する。
//! 期待する契約は[`super::model::rates`]、[`super::model::issue`]、[`super::model::update`]、
//! および[`super::storage::validate_chain`]に従う。

use clap::Parser;

use super::engine::tuning_spec;
use super::*;
use minase::test_util::{receive, wait_until};
use minase_core::{Color, DrawReason, GameResult};
use model::*;
use params::{Declaration, Parameter, ParameterError};
use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

fn parameter() -> Parameter {
    Parameter {
        name: "X".to_owned(),
        start: 250.0,
        min: 100,
        max: 400,
        c_end: 15.0,
        r_end: 0.002,
    }
}
pub(super) fn settings(n: u64, pairs: usize, concurrency: usize) -> Settings {
    Settings {
        parameters: vec![parameter()],
        alpha: 0.602,
        gamma: 0.101,
        a: 0.1 * n as f64,
        iterations: n,
        pairs_per_iteration: pairs,
        seed: 42,
        concurrency,
    }
}
pub(super) fn manifest(s: Settings) -> Manifest {
    Manifest {
        options: Vec::new(),
        network_sha256: None,
        engine: EngineIdentity::Commit {
            hash: "a".repeat(40),
            sha256: "b".repeat(64),
            args: Vec::new(),
            working_directory: std::env::current_dir().unwrap(),
        },
        engine_sha256: "b".repeat(64),
        settings: s,
        each: "nodes=1".to_owned(),
        rules_source: "JCSA".to_owned(),
        canonical_rules: minase_core::Rules::JCSA.to_string(),
        max_ply: 4096,
        response_timeout_secs: 120,
    }
}

struct Directory(PathBuf);
impl Directory {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/spsa-test");
        fs::create_dir_all(&parent).unwrap();
        Self(parent.join(format!(
            "{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )))
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// 先後を入れ替えた2局をharnessの得点変換へ渡す。signは候補側の勝敗。
fn pair(number: u64, signs: [i8; 2]) -> CompletedPair {
    let mut category = Some(0_u8);
    let games = [Color::Black, Color::White]
        .into_iter()
        .zip(signs)
        .map(|(color, sign)| {
            let termination = match sign {
                1 | -1 => {
                    let winner = if sign == 1 { color } else { color.opposite() };
                    if let Some(total) = &mut category {
                        *total += half_points(GameOutcome::Resigned { winner }, color);
                    }
                    TerminationRecord::Resigned {
                        loser: stored_color(winner.opposite()),
                    }
                }
                0 => {
                    if let Some(total) = &mut category {
                        *total += half_points(
                            GameOutcome::Adjudicated(GameResult::Draw {
                                reason: DrawReason::Repetition,
                            }),
                            color,
                        );
                    }
                    TerminationRecord::AdjudicatedDraw {
                        reason: "Repetition".to_owned(),
                    }
                }
                2 => {
                    category = None;
                    TerminationRecord::Cutoff
                }
                _ => panic!("invalid fixture outcome"),
            };
            GameRecord {
                candidate_color: stored_color(color),
                candidate_seed: 1,
                baseline_seed: 2,
                wall_time_ns: 1,
                candidate_cpu_time_ns: None,
                baseline_cpu_time_ns: None,
                candidate_peak_rss_bytes: None,
                baseline_peak_rss_bytes: None,
                turns: Vec::new(),
                termination,
            }
        })
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    CompletedPair {
        number,
        output: String::new(),
        result: PairResult {
            category: category.map(usize::from),
            failures: FailureCounts::default(),
        },
        record: PairRecord {
            pair_number: number,
            pair_seed: 1,
            opening: OpeningRecord {
                seed: 1,
                moves: vec![],
            },
            games,
            category,
        },
    }
}

#[test]
fn params_generate_calibrated_defaults() {
    // [`super::summary::parameter_line`]と`docs/adr/decay-spsa-gains-over-30000-pair-sessions.md`の終端利得に従う。
    for (min, max, default, expected) in [
        (100, 400, 250, "X, 250, 100, 400, 50, 0.002"),
        (-20, 55, 10, "X, 10, -20, 55, 12.5, 0.002"),
    ] {
        let declaration = Declaration {
            name: "X".to_owned(),
            default,
            min,
            max,
        };
        assert_eq!(parameter_line(&declaration), expected);
    }
}

#[test]
fn rates_match_independent_fishtest_reference() {
    for (n, c, r, k, expected_c, expected_a, expected_ratio) in [
        (
            1500,
            15.0,
            0.002,
            1,
            31.396155848051,
            1.898426230660,
            0.060466836763,
        ),
        (
            1500,
            15.0,
            0.002,
            750,
            16.087749252269,
            0.648162435180,
            0.040289193039,
        ),
        (1500, 15.0, 0.002, 1500, 15.0, 0.45, 0.03),
        (
            30000,
            2.4,
            0.002,
            1,
            6.798302550397,
            0.048784711569,
            0.007176013602,
        ),
        (
            30000,
            2.4,
            0.002,
            12345,
            2.625184841829,
            0.018266098761,
            0.006958023858,
        ),
        (
            100,
            100.0,
            0.005,
            50,
            107.251661681794,
            72.018048353349,
            0.671486550642,
        ),
    ] {
        let p = Parameter {
            c_end: c,
            r_end: r,
            ..parameter()
        };
        let s = Settings {
            alpha: ALPHA,
            gamma: GAMMA,
            ..settings(n, 8, 1)
        };
        let (c, a) = rates(&s, &p, k);
        for (actual, expected) in [(c, expected_c), (a, expected_a), (a / c, expected_ratio)] {
            assert!(
                (actual - expected).abs() / expected < 1e-9,
                "{actual} != {expected}"
            );
        }
    }
}

#[test]
fn stochastic_rounding_clamps_at_parameter_bounds() {
    let p = parameter();
    assert_eq!(round_pair(&p, 100.0, 10.0, 1, 0.99), (110, 100));
    assert_eq!(round_pair(&p, 400.0, 10.0, 1, 0.99), (400, 390));
}

#[test]
fn candidate_scores_drive_signed_updates_and_discard_whole_pairs() {
    for (signs, d) in [([1, 1], 16), ([-1, -1], -16), ([0, 0], 0), ([1, 2], 0)] {
        let mut s = settings(1, 8, 1);
        s.parameters = (0..3)
            .map(|i| Parameter {
                name: format!("X{i}"),
                ..parameter()
            })
            .collect();
        let saved = Mutex::new(Vec::new());
        let summary = runner::run(
            &s,
            &BTreeMap::new(),
            |v, _| Ok(Some(pair(v.number, signs))),
            |r| {
                saved.lock().unwrap().push(r.clone());
                Ok(())
            },
        )
        .unwrap();
        let records = saved.into_inner().unwrap();
        assert_eq!(records.len(), 1, "{signs:?}");
        assert_eq!(records[0].d, d, "{signs:?}");
        assert_eq!(summary.theta.len(), 3, "{signs:?}");
        assert_eq!(records[0].theta.len(), 3, "{signs:?}");
        assert_eq!(records[0].flip.len(), 3, "{signs:?}");
        for (value, flip) in summary.theta.iter().zip(&records[0].flip) {
            let movement = (value - 250.0) * f64::from(*flip);
            assert!((movement - 0.03 * d as f64).abs() < 1e-12);
        }
        assert_eq!(
            summary.discarded_pairs,
            if signs.contains(&2) { 8 } else { 0 }
        );
    }
    let s = settings(1, 8, 1);
    let records = Mutex::new(Vec::new());
    runner::run(
        &s,
        &BTreeMap::new(),
        |v, _| {
            Ok(Some(pair(
                v.number,
                if v.number == 1 { [1, 2] } else { [1, 1] },
            )))
        },
        |r| {
            records.lock().unwrap().push(r.clone());
            Ok(())
        },
    )
    .unwrap();
    let records = records.into_inner().unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].d, 14);
}

#[test]
fn parameter_errors_preserve_their_classification() {
    let d = vec![Declaration {
        name: "X".to_owned(),
        default: 200,
        min: 100,
        max: 400,
    }];
    let valid = "# comment\n\n X, 250.25, 100, 400, 15, 0.002\n";
    assert_eq!(parse_parameters(valid, &d).unwrap()[0].start, 250.25);
    assert!(matches!(
        parse_parameters("Other,200,100,400,15,0.002", &d),
        Err(ParameterError::UnknownName(_))
    ));
    for invalid in [
        "X,99,100,400,15,0.002",
        "X,200,0,400,15,0.002",
        "X,200,100,401,15,0.002",
        "X,NaN,100,400,15,0.002",
    ] {
        assert!(matches!(
            parse_parameters(invalid, &d),
            Err(ParameterError::Range(_))
        ));
    }
    assert!(matches!(
        parse_parameters(&format!("{valid}{valid}"), &d),
        Err(ParameterError::Duplicate(_))
    ));
    assert!(matches!(
        parse_parameters("X,200,100", &d),
        Err(ParameterError::FieldCount { .. })
    ));
    assert!(matches!(
        parse_parameters("X,200,100,400,0,0.002", &d),
        Err(ParameterError::NonPositiveRate(_))
    ));
    assert!(matches!(
        parse_parameters("X,200,100,400,15,inf", &d),
        Err(ParameterError::NonPositiveRate(_))
    ));
    assert!(matches!(
        parse_parameters("X,200,100,400,text,0.002", &d),
        Err(ParameterError::Float { .. })
    ));
    assert!(matches!(
        parse_parameters("X,200,bad,400,15,0.002", &d),
        Err(ParameterError::Integer { .. })
    ));
    assert!(matches!(
        declarations(&[]),
        Err(ParameterError::NoDeclarations)
    ));
    assert!(matches!(
        declarations(&["option name Tune_X type check default true".to_owned()]),
        Err(ParameterError::InvalidDeclaration(_))
    ));
    let parsed = declarations(&[
        "option name Threads type spin default 1 min 1 max 32".to_owned(),
        "option name Tune_X type spin default 200 min 100 max 400".to_owned(),
    ])
    .unwrap();
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].name, "X");
}

#[test]
fn cli_requires_explicit_session_conditions_and_excludes_other_protocols() {
    let args = [
        "spsa_runner",
        "--run-dir",
        "run",
        "--seed",
        "0",
        "--engine",
        "./engine",
        "--params",
        "params.txt",
        "--rules",
        "JCSA",
        "--each",
        "nodes=1",
        "--concurrency",
        "2",
        "--iterations",
        "3",
        "--pairs-per-iteration",
        "8",
    ];
    let parsed = Arguments::try_parse_from(args).unwrap();
    assert_eq!(parsed.max_ply, 4096);
    assert_eq!(parsed.response_timeout, 120);
    for flag in [
        "--run-dir",
        "--seed",
        "--engine",
        "--params",
        "--rules",
        "--each",
        "--concurrency",
        "--iterations",
        "--pairs-per-iteration",
    ] {
        let index = args.iter().position(|s| *s == flag).unwrap();
        let mut missing = args.to_vec();
        missing.drain(index..index + 2);
        assert!(Arguments::try_parse_from(missing).is_err(), "{flag}");
    }
    assert!(Arguments::try_parse_from(["spsa_runner", "params", "--engine", "./engine",]).is_ok());
    for spec in ["random", "cecp:engine"] {
        assert!(tuning_spec(spec).is_err());
    }
    let mut both = args.to_vec();
    both.extend(["--resume", "other"]);
    assert!(Arguments::try_parse_from(both).is_err());
}

// [`runner::run`]に従い、完了順の逆転、反復ファイルの書き込み途中、確定直後で再開しても更新の重複と欠落がないことを検査する。
#[test]
fn resume_reissues_only_missing_iterations_at_all_three_crash_boundaries() {
    for boundary in ["reversed", "temporary", "committed"] {
        let directory = Directory::new();
        let m = manifest(settings(4, 1, if boundary == "reversed" { 2 } else { 1 }));
        let store = Store::create(&directory.0, &m).unwrap();
        let (sender, receiver) = std::sync::mpsc::channel();
        let receiver = Mutex::new(receiver);
        let stopped = AtomicBool::new(false);
        let run = runner::run(
            &m.settings,
            &BTreeMap::new(),
            |v, stop| {
                if boundary == "reversed" && v.number == 1 {
                    receive(&receiver.lock().unwrap(), Duration::from_secs(5)).unwrap();
                    // 反復2を確定させた保存関数がエラーを返すまで、反復1は未完了。
                    wait_until(
                        Duration::from_secs(5),
                        "interrupted worker did not receive stop",
                        || stop.load(Ordering::Acquire),
                    );
                    stopped.store(true, Ordering::Release);
                    return Ok(None);
                }
                Ok(Some(pair(v.number, [1, 1])))
            },
            |record| {
                if boundary == "temporary" {
                    fs::write(
                        directory
                            .0
                            .join("iterations")
                            .join(format!(".{:020}.json.tmp", record.k)),
                        b"{\"partial\":",
                    )?;
                } else {
                    store.save(record)?;
                }
                if boundary == "reversed" {
                    assert_eq!(record.k, 2);
                    sender.send(()).unwrap();
                }
                Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "simulated interruption",
                ))
            },
        );
        let error = run.expect_err("the simulated interruption must be returned");
        assert_eq!(
            error.kind(),
            io::ErrorKind::Interrupted,
            "{boundary}: {error}"
        );
        assert_eq!(
            stopped.load(Ordering::Acquire),
            boundary == "reversed",
            "{boundary}"
        );
        drop(store);
        let (store, records) = Store::resume(&directory.0).unwrap();
        assert_eq!(
            records.keys().copied().collect::<Vec<_>>(),
            match boundary {
                "reversed" => vec![2],
                "temporary" => vec![],
                _ => vec![1],
            }
        );
        assert!(
            !directory
                .0
                .join("iterations/.00000000000000000001.json.tmp")
                .exists()
        );
        let executed = Mutex::new(Vec::new());
        let summary = runner::run(
            &m.settings,
            &records,
            |v, _| {
                executed.lock().unwrap().push(v.number);
                Ok(Some(pair(v.number, [1, 1])))
            },
            |r| store.save(r),
        );
        let mut executed = executed.into_inner().unwrap();
        executed.sort_unstable();
        let expected = match boundary {
            "reversed" => &[1, 3, 4][..],
            "temporary" => &[1, 2, 3, 4],
            _ => &[2, 3, 4],
        };
        assert_eq!(executed, expected, "{boundary}");
        let summary = summary.unwrap();
        assert_eq!(summary.applied, 4);
        drop(store);
        let (_, records) = Store::resume(&directory.0).unwrap();
        assert_eq!(
            records.keys().copied().collect::<Vec<_>>(),
            vec![1, 2, 3, 4]
        );
        assert_eq!(
            storage::validate_chain(&m.settings, &records).unwrap(),
            summary.theta
        );
        let mut order: Vec<_> = records.values().map(|r| r.application).collect();
        order.sort();
        assert_eq!(order, [1, 2, 3, 4]);
    }
}

#[test]
fn resume_rejects_double_updates_and_missing_applications() {
    let directory = Directory::new();
    let m = manifest(settings(3, 1, 1));
    let store = Store::create(&directory.0, &m).unwrap();
    runner::run(
        &m.settings,
        &BTreeMap::new(),
        |v, _| Ok(Some(pair(v.number, [1, 1]))),
        |r| store.save(r),
    )
    .unwrap();
    assert_eq!(
        Store::resume(&directory.0).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    drop(store);
    let (_, records) = Store::resume(&directory.0).unwrap();
    let file = directory.0.join("iterations/00000000000000000002.json");
    let mut doubled = records[&2].clone();
    doubled.theta = update(
        &m.settings,
        &doubled.theta,
        doubled.k,
        &doubled.flip,
        doubled.d,
    );
    fs::write(&file, serde_json::to_vec(&doubled).unwrap()).unwrap();
    assert!(Store::resume(&directory.0).is_err());
    fs::remove_file(&file).unwrap();
    assert!(Store::resume(&directory.0).is_err());
    let mut duplicate = records[&2].clone();
    duplicate.application = 1;
    fs::write(&file, serde_json::to_vec(&duplicate).unwrap()).unwrap();
    assert!(Store::resume(&directory.0).is_err());
    // 打ち切りの局を含むペアが分類を持つ記録は、破棄の規則と矛盾する。
    let mut cutoff = records[&2].clone();
    cutoff.pairs[0].terminations[0] = TerminationRecord::Cutoff;
    fs::write(&file, serde_json::to_vec(&cutoff).unwrap()).unwrap();
    assert!(Store::resume(&directory.0).is_err());
    fs::write(&file, serde_json::to_vec(&records[&2]).unwrap()).unwrap();
    assert!(Store::resume(&directory.0).is_ok());
}

// 後発反復も発行時のθを使い、完了時には最新のθへ加算する。
#[test]
fn asynchronous_updates_use_issue_index_and_current_theta() {
    let s = settings(2, 1, 2);
    let (sender, receiver) = std::sync::mpsc::channel();
    let receiver = Mutex::new(receiver);
    let records = Mutex::new(Vec::new());
    let summary = runner::run(
        &s,
        &BTreeMap::new(),
        |v, _| {
            if v.number == 1 {
                receive(&receiver.lock().unwrap(), Duration::from_secs(5)).unwrap();
            }
            // SplitMix64 / xorshiftと共有丸めを別計算した、θ=250での整数摂動。
            let (plus, minus) = match v.number {
                1 => (233, 266),
                2 => (235, 265),
                number => panic!("unexpected pair {number}"),
            };
            assert_eq!(v.plus, [plus]);
            assert_eq!(v.minus, [minus]);
            Ok(Some(pair(v.number, [1, 1])))
        },
        |r| {
            records.lock().unwrap().push(r.clone());
            if r.k == 2 {
                sender.send(()).unwrap();
            }
            Ok(())
        },
    )
    .unwrap();
    let records = records.into_inner().unwrap();
    assert_eq!(
        records
            .iter()
            .map(|r| (r.k, r.application))
            .collect::<Vec<_>>(),
        [(2, 1), (1, 2)]
    );
    // N=2の利得とD=2から独立計算した、反復2→1の適用途中と最終のθ。
    for (r, expected) in records.iter().zip([249.94, 249.859_421_613_922_93]) {
        assert_eq!(r.flip, [-1]);
        assert!((r.theta[0] - expected).abs() < 1e-12, "iteration {}", r.k);
    }
    assert!((summary.theta[0] - 249.859_421_613_922_93).abs() < 1e-12);
}

#[test]
fn abnormal_games_keep_opening_and_think_times_without_normal_movelist() {
    let s = settings(1, 1, 1);
    let values = issue(&s, &[250.0], 1).pending.pop_front().unwrap();
    let mut p = pair(1, [1, 1]);
    p.record.opening.moves.push("1a1b".to_owned());
    p.record.games[0].termination = TerminationRecord::Forfeit {
        loser: StoredColor::White,
        reason: FailureKind::TimeForfeit,
    };
    p.record.games[0].turns.push(TurnRecord {
        side: StoredColor::White,
        think_time_ns: 1_234_567,
        evaluation: None,
        stop_reason: None,
        completed_time_ms: None,
        ponder: None,
        response: TurnResponse::Failure {
            reason: FailureKind::TimeForfeit,
        },
    });
    p.result.failures.time_forfeits = 1;
    let observation = PairObservation::from_completed(values, p);
    assert_eq!(observation.difference(), 2);
    assert_eq!(observation.failures.time_forfeits, 1);
    let value = serde_json::to_value(&observation).unwrap();
    assert_eq!(value["abnormal_games"].as_array().unwrap().len(), 1);
    assert_eq!(value["abnormal_games"][0]["opening"]["moves"][0], "1a1b");
    assert_eq!(
        value["abnormal_games"][0]["game"]["turns"][0]["think_time_ns"],
        1_234_567
    );
    assert!(value.get("games").is_none());
}

// 偽エンジンをUnixのpython3コマンド名で起動する。
#[cfg(unix)]
#[test]
fn command_engine_runs_resumes_and_sets_only_listed_parameters() {
    let directory = Directory::new();
    fs::create_dir(&directory.0).unwrap();
    let script = directory.0.join("engine.py");
    let transcript = directory.0.join("commands.txt");
    fs::write(
        &script,
        r#"
import os, sys, hashlib
network = None
with open(sys.argv[1], 'a', buffering=1) as log:
    for line in sys.stdin:
        log.write(f'{os.getpid()} {line}')
        if line.strip() == 'usi':
            print('option name EvalFile type string default <empty>')
            print('option name Tune_X type spin default 250 min 100 max 400')
            print('option name Tune_Y type spin default 50 min 0 max 100')
            print('usiok', flush=True)
        elif line.startswith('setoption name EvalFile value '):
            network = line.strip().split(' value ', 1)[1]
        elif line.strip() == 'isready':
            assert network is not None
            with open(network, 'rb') as net:
                print('info string network_sha256 ' + hashlib.sha256(net.read()).hexdigest())
            print('readyok', flush=True)
        elif line.startswith('go '):
            print('bestmove resign', flush=True)
"#,
    )
    .unwrap();
    let network = directory.0.join("network.bin");
    fs::write(&network, b"first network").unwrap();
    let option = format!("EvalFile={}", network.display());
    let params_file = directory.0.join("params.txt");
    fs::write(&params_file, "X,250.25,100,400,15,0.002\n").unwrap();
    let engine = format!("python3 -u {} {}", script.display(), transcript.display());
    let run_dir = directory.0.join("run");
    {
        let args = Arguments::try_parse_from([
            "spsa_runner",
            "--run-dir",
            run_dir.to_str().unwrap(),
            "--seed",
            "42",
            "--engine",
            &engine,
            "--option",
            &option,
            "--params",
            params_file.to_str().unwrap(),
            "--rules",
            "JCSA",
            "--each",
            "nodes=1",
            "--concurrency",
            "1",
            "--iterations",
            "2",
            "--pairs-per-iteration",
            "1",
        ])
        .unwrap();
        execute(args, &[]).unwrap();
    }
    let manifest_before = fs::read(run_dir.join("manifest.json")).unwrap();
    let invocations_before = fs::read(run_dir.join("invocations.json")).unwrap();
    let invocations: Vec<storage::Invocation> =
        serde_json::from_slice(&invocations_before).unwrap();
    assert_eq!(invocations.len(), 1);
    fs::remove_file(&params_file).unwrap();
    // 握手の宣言がなくなっても、保存した係数を再開に使う。
    let script_text = fs::read_to_string(&script).unwrap();
    fs::write(
        &script,
        script_text
            .lines()
            .filter(|line| !line.contains("option name Tune_"))
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
    let resume = || {
        execute(
            Arguments::try_parse_from(["spsa_runner", "--resume", run_dir.to_str().unwrap()])
                .unwrap(),
            &[],
        )
    };
    // 完了済みでもネットを照合するが、起動記録は増やさない。
    let commands_before = fs::read_to_string(&transcript).unwrap();
    resume().unwrap();
    let probe = fs::read_to_string(&transcript).unwrap();
    assert!(probe[commands_before.len()..].contains("isready\n"));
    assert!(!probe[commands_before.len()..].contains("go "));
    assert_eq!(
        fs::read(run_dir.join("invocations.json")).unwrap(),
        invocations_before
    );
    // 最終反復の保存直前に中断した状態を再現する。
    let last = run_dir.join("iterations/00000000000000000002.json");
    let expected_last = fs::read(&last).unwrap();
    fs::remove_file(&last).unwrap();
    let first_before = fs::read(run_dir.join("iterations/00000000000000000001.json")).unwrap();
    let mut previous = invocations;
    previous[0].runner.sha256 = "0".repeat(64);
    previous[0].cpu.model = "previous machine".to_owned();
    fs::write(
        run_dir.join("invocations.json"),
        serde_json::to_vec(&previous).unwrap(),
    )
    .unwrap();
    // 未確定の起動履歴は原子的な置換時に除去する。
    fs::write(run_dir.join(".invocations.json.tmp"), b"partial").unwrap();
    resume().unwrap();
    let invocations: Vec<storage::Invocation> =
        serde_json::from_slice(&fs::read(run_dir.join("invocations.json")).unwrap()).unwrap();
    assert_eq!(invocations.len(), 2);
    assert_eq!(invocations[0], previous[0]);
    assert_ne!(invocations[0].runner.sha256, invocations[1].runner.sha256);
    assert_ne!(invocations[0].cpu, invocations[1].cpu);
    assert_eq!(
        fs::read(run_dir.join("manifest.json")).unwrap(),
        manifest_before
    );
    assert_eq!(
        fs::read(run_dir.join("iterations/00000000000000000001.json")).unwrap(),
        first_before
    );
    assert_eq!(fs::read(&last).unwrap(), expected_last);
    let m: Manifest = serde_json::from_slice(&manifest_before).unwrap();
    let all_commands = fs::read_to_string(&transcript).unwrap();
    let fixed_option = format!("setoption name EvalFile value {}", network.display());
    let check_sessions = |trace: &str, pairs: &[&PairValues]| {
        let mut sessions = BTreeMap::<&str, Vec<&str>>::new();
        let mut search_order = Vec::new();
        for line in trace.lines() {
            let (pid, command) = line.split_once(' ').unwrap();
            sessions.entry(pid).or_default().push(command);
            if command.starts_with("go ") {
                search_order.push(pid);
            }
        }
        let mut actual = Vec::new();
        for commands in sessions.values() {
            let options: Vec<_> = commands
                .iter()
                .copied()
                .filter(|line| line.starts_with("setoption "))
                .collect();
            for forbidden in [
                "setoption name Tune_Y ",
                "setoption name Threads ",
                "setoption name USI_Hash ",
            ] {
                assert!(!options.iter().any(|line| line.starts_with(forbidden)));
            }
            let fixed = commands.iter().position(|line| *line == fixed_option);
            let mut tune = commands.iter().enumerate().filter_map(|(index, line)| {
                Some((index, line.strip_prefix("setoption name Tune_X value ")?))
            });
            let mut go = commands.iter().filter(|line| line.starts_with("go "));
            if let Some((tune_index, value)) = tune.next() {
                assert!(tune.next().is_none());
                let ready = commands.iter().position(|line| *line == "isready").unwrap();
                assert!(fixed.unwrap() < tune_index && tune_index < ready);
                actual.push(value.parse::<i32>().unwrap());
                if let Some(command) = go.next() {
                    assert_eq!(*command, "go nodes 1");
                    assert!(go.next().is_none());
                }
            } else {
                assert!(!commands.contains(&"usinewgame"));
                assert!(go.next().is_none());
            }
        }
        // 各反復の1ペアは先後を入れ替えるので、両方の係数で2局ずつ初期化する。
        let mut expected: Vec<_> = pairs
            .iter()
            .flat_map(|v| [v.plus[0], v.minus[0], v.plus[0], v.minus[0]])
            .collect();
        actual.sort_unstable();
        expected.sort_unstable();
        assert_eq!(actual, expected);
        assert_eq!(search_order.len(), 2 * pairs.len());
        let searches = search_order.into_iter().map(|pid| {
            let commands = &sessions[pid];
            let opening = commands
                .iter()
                .find_map(|line| line.strip_prefix("position startpos moves "))
                .expect("the searching engine received the opening");
            let tune = commands
                .iter()
                .find_map(|line| line.strip_prefix("setoption name Tune_X value "))
                .expect("the searching engine received its coefficient");
            (opening, tune.parse::<i32>().unwrap())
        });
        let actual: Vec<_> = searches.collect();
        let expected: Vec<_> = actual
            .as_chunks::<2>()
            .0
            .iter()
            .zip(pairs)
            .flat_map(|(games, values)| {
                let opening = games[0].0;
                let candidate = (opening, values.plus[0]);
                let baseline = (opening, values.minus[0]);
                // run_pairでは第1局の候補が先手、第2局の候補が後手。
                // 開始手順の手数の偶奇で、どちらが最初にgoを受けるかが決まる。
                if opening.split_whitespace().count().is_multiple_of(2) {
                    [candidate, baseline]
                } else {
                    [baseline, candidate]
                }
            })
            .collect();
        assert_eq!(
            actual, expected,
            "ordered games must use θ+ for the candidate"
        );
    };
    let first: IterationRecord = serde_json::from_slice(&first_before).unwrap();
    let second: IterationRecord = serde_json::from_slice(&expected_last).unwrap();
    check_sessions(
        &commands_before,
        &[&first.pairs[0].values, &second.pairs[0].values],
    );
    check_sessions(&all_commands[commands_before.len()..probe.len()], &[]);
    check_sessions(&all_commands[probe.len()..], &[&second.pairs[0].values]);
    assert_eq!(
        m.options,
        [("EvalFile".to_owned(), network.to_str().unwrap().to_owned())]
    );
    use sha2::{Digest, Sha256};
    let executable = std::process::Command::new("python3")
        .args([
            "-c",
            "import os, sys; print(os.path.realpath(sys.executable))",
        ])
        .output()
        .unwrap();
    assert!(executable.status.success());
    let executable = String::from_utf8(executable.stdout).unwrap();
    let engine_bytes = fs::read(executable.trim()).unwrap();
    assert_eq!(
        m.engine_sha256,
        format!("{:x}", Sha256::digest(engine_bytes))
    );
    assert_eq!(
        m.network_sha256.as_ref().unwrap().to_string(),
        format!("{:x}", Sha256::digest(b"first network"))
    );
    fs::write(&network, b"replacement network").unwrap();
    let commands_before = fs::read_to_string(&transcript).unwrap();
    let error = resume().unwrap_err();
    assert!(matches!(
        error.downcast_ref::<NetworkError>(),
        Some(NetworkError::Mismatch { .. })
    ));
    let commands_after = fs::read_to_string(&transcript).unwrap();
    assert!(!commands_after[commands_before.len()..].contains("go "));

    let (_, records) = Store::resume(&run_dir).unwrap();
    assert_eq!(records.len(), 2);
    assert!(
        records
            .values()
            .all(|r| r.failures == FailureCounts::default())
    );
    assert_eq!(records[&2].theta, [250.25]);
}

#[test]
fn runner_accumulates_failure_counts() {
    let kind = FailureKind::Crash;
    let failure = EngineFailure::Crash;
    let s = settings(1, 8, 1);
    let saved = Mutex::new(Vec::new());
    let summary = runner::run(
        &s,
        &BTreeMap::new(),
        |v, _| {
            let mut p = pair(v.number, [1, 1]);
            for (g, color) in p.record.games.iter_mut().zip([Color::Black, Color::White]) {
                g.termination = TerminationRecord::Forfeit {
                    loser: stored_color(color.opposite()),
                    reason: kind,
                };
                p.result.failures.record(failure);
            }
            Ok(Some(p))
        },
        |r| {
            let pairs: Vec<_> = r
                .pairs
                .iter()
                .map(|p| (p.values.number, p.abnormal_games.len()))
                .collect();
            saved.lock().unwrap().push((r.failures, pairs));
            Ok(())
        },
    )
    .unwrap();
    let failures = FailureCounts {
        crashes: 16,
        ..FailureCounts::default()
    };
    let saved = saved.into_inner().unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(
        saved[0].1,
        [
            (1, 2),
            (2, 2),
            (3, 2),
            (4, 2),
            (5, 2),
            (6, 2),
            (7, 2),
            (8, 2)
        ]
    );
    assert_eq!(saved[0].0, failures);
    assert_eq!(summary.failures, failures);
}

#[test]
fn worker_panics_cancel_other_workers_and_return_an_error() {
    use std::sync::{atomic::AtomicBool, mpsc};
    use std::thread;
    let s = settings(3, 1, 2);
    let (arrive, arrivals) = mpsc::channel();
    let (release, released) = mpsc::channel::<()>();
    let released = Mutex::new(released);
    let stopped = AtomicBool::new(false);
    let result = thread::scope(|scope| {
        let gate = scope.spawn(move || {
            let mut jobs = [0; 2];
            for job in &mut jobs {
                *job = receive(&arrivals, Duration::from_secs(2)).unwrap();
            }
            jobs.sort_unstable();
            assert_eq!(jobs, [1, 2]);
            drop(release);
        });
        let result = runner::run(
            &s,
            &BTreeMap::new(),
            |v, stop| {
                assert!(matches!(v.number, 1 | 2), "later work must not run");
                arrive.send(v.number).unwrap();
                assert!(matches!(
                    receive(&released.lock().unwrap(), Duration::from_secs(3)),
                    Err(mpsc::RecvError)
                ));
                if v.number == 2 {
                    panic!("injected worker panic");
                }
                wait_until(
                    Duration::from_secs(2),
                    "other worker was not cancelled",
                    || stop.load(Ordering::Acquire),
                );
                stopped.store(true, Ordering::Release);
                Ok(None)
            },
            |_| panic!("an interrupted iteration must not be saved"),
        );
        gate.join().unwrap();
        result
    });
    assert!(stopped.load(Ordering::Acquire));
    assert_eq!(result.unwrap_err().to_string(), "SPSA worker panicked");
}

// [`issue`]の符号を先に引く消費順を、独立したPython計算の参照値で固定する。
#[test]
fn iteration_stream_draws_all_flips_before_per_pair_rounding() {
    let mut s = settings(1500, 2, 1);
    s.parameters = (0..3)
        .map(|i| Parameter {
            name: format!("X{i}"),
            ..parameter()
        })
        .collect();
    let issued = issue(&s, &[250.25; 3], 721);
    assert_eq!(issued.flip, [-1, 1, -1]);
    assert_eq!(
        issued.pending[0],
        PairValues {
            number: 1441,
            plus: vec![234, 266, 234],
            minus: vec![266, 234, 267]
        }
    );
    assert_eq!(
        issued.pending[1],
        PairValues {
            number: 1442,
            plus: vec![234, 267, 234],
            minus: vec![267, 234, 266]
        }
    );
}

// 保存記録はrunnerのテストと同じ構築手順で作り、エンジンを起動しない。
pub(super) const APPLY_TABLE: &str = "// outside X(x): 250, 100, 400;\nparameters! {\n    /// X の説明。250 は変更しない。\n    #[cfg_attr(not(feature = \"tuning\"), allow(dead_code))]\n    X(x): +250, 100, 400;\n    Y(y): -2, -10, 10;\n    Z(z): 9, 0, 20;\n}\n// end\n";

fn apply_session(s: Settings, completed: u64, signs: [i8; 2]) -> Directory {
    let directory = Directory::new();
    let m = manifest(s);
    let store = Store::create(&directory.0, &m).unwrap();
    let mut theta = m.settings.initial_theta();
    for k in 1..=completed {
        let mut issued = issue(&m.settings, &theta, k);
        while let Some(values) = issued.pending.pop_front() {
            let observation = pair(values.number, signs);
            issued
                .finished
                .push(PairObservation::from_completed(values, observation));
        }
        let record = issued.complete(&m.settings, &theta, k);
        store.save(&record).unwrap();
        theta = record.theta;
    }
    directory
}

fn apply_source(directory: &Directory, text: &str) -> PathBuf {
    let source = directory.0.join("params.rs");
    fs::write(&source, text).unwrap();
    source
}

fn apply_error(directory: &Directory, text: &str) -> apply::ApplyError {
    let source = apply_source(directory, text);
    let result = apply::apply(&directory.0, &source).unwrap_err();
    assert_eq!(fs::read(&source).unwrap(), text.as_bytes());
    result
}

#[test]
fn apply_changes_only_default_literals_and_preserves_all_session_files() {
    let mut s = settings(1, 1, 1);
    s.alpha = 0.0;
    s.gamma = 0.0;
    s.parameters = vec![
        Parameter {
            c_end: 1.0,
            r_end: 0.25,
            ..parameter()
        },
        Parameter {
            name: "Y".to_owned(),
            start: -2.0,
            min: -10,
            max: 10,
            c_end: 1.0,
            r_end: 0.25,
        },
        Parameter {
            name: "Z".to_owned(),
            start: 9.0,
            min: 0,
            max: 20,
            c_end: 1.0,
            r_end: 0.125,
        },
    ];
    s.seed = (1..1000)
        .find(|seed| {
            let candidate = Settings {
                seed: *seed,
                ..s.clone()
            };
            flips(&candidate, 1) == [1, -1, 1]
        })
        .unwrap();
    let directory = apply_session(s, 1, [1, 1]);
    let source = apply_source(&directory, APPLY_TABLE);
    let temporary = directory
        .0
        .join("iterations/.00000000000000000002.json.tmp");
    fs::write(&temporary, b"{partial\r\n").unwrap();
    let saved: Vec<_> = [
        directory.0.join("manifest.json"),
        directory.0.join("iterations/00000000000000000001.json"),
        temporary,
    ]
    .into_iter()
    .map(|path| {
        let bytes = fs::read(&path).unwrap();
        (path, bytes)
    })
    .collect();
    let report = apply::apply(&directory.0, &source).unwrap();
    let expected = APPLY_TABLE
        .replace("X(x): +250", "X(x): 251")
        .replace("Y(y): -2", "Y(y): -3");
    assert_eq!(fs::read(&source).unwrap(), expected.as_bytes());
    assert_eq!(
        report,
        format!(
            "X: start=250 final=250.5 integer=251 changed\nY: start=-2 final=-2.5 integer=-3 changed\nZ: start=9 final=9.25 integer=9 unchanged\nchanged=2 unchanged=1 source={}\n",
            source.display()
        )
    );
    for (path, bytes) in saved {
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}

#[test]
fn apply_rejects_empty_and_truncated_sessions_before_chain_validation() {
    for (completed, corrupted) in [(0, false), (2, false), (2, true)] {
        let directory = apply_session(settings(3, 1, 1), completed, [0, 0]);
        if corrupted {
            let path = directory.0.join("iterations/00000000000000000002.json");
            let mut record: IterationRecord =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            record.theta[0] = 251.0;
            fs::write(path, serde_json::to_vec(&record).unwrap()).unwrap();
        }
        let error = apply_error(&directory, APPLY_TABLE);
        assert!(
            matches!(error, apply::ApplyError::Incomplete { completed: actual, total: 3 } if actual == completed),
            "completed {completed}, corrupted {corrupted}: {error:?}"
        );
    }
}

#[test]
fn apply_rejects_a_complete_session_with_corrupted_theta() {
    let directory = apply_session(settings(2, 1, 1), 2, [0, 0]);
    let path = directory.0.join("iterations/00000000000000000002.json");
    let mut record: IterationRecord = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    record.theta[0] = 251.0;
    fs::write(path, serde_json::to_vec(&record).unwrap()).unwrap();
    assert!(matches!(
        apply_error(&directory, APPLY_TABLE),
        apply::ApplyError::Chain(_)
    ));
}

#[test]
fn apply_validates_manifest_settings_before_reading_iterations() {
    let base = settings(1, 1, 1);
    let mut invalid = Vec::new();
    let mut s = base.clone();
    s.pairs_per_iteration = 0;
    invalid.push(s);
    let mut s = base.clone();
    s.parameters[0].min = 401;
    invalid.push(s);
    let mut s = base.clone();
    s.parameters.clear();
    invalid.push(s);
    let mut s = base.clone();
    s.iterations = 0;
    invalid.push(s);
    let mut s = base.clone();
    s.iterations = u64::MAX;
    invalid.push(s);
    let mut s = base.clone();
    s.concurrency = 0;
    invalid.push(s);
    let mut s = base.clone();
    s.parameters[0].c_end = f64::MIN_POSITIVE;
    invalid.push(s);
    let mut s = base;
    s.parameters[0].r_end = f64::MAX;
    invalid.push(s);
    for s in invalid {
        let directory = apply_session(s, 0, [0, 0]);
        // 実行条件が壊れていれば、反復ディレクトリの読み込みまで進まない。
        fs::remove_dir(directory.0.join("iterations")).unwrap();
        let error = apply_error(&directory, APPLY_TABLE);
        assert!(
            matches!(error, apply::ApplyError::InvalidSettings(_)),
            "{error:?}"
        );
        assert!(std::error::Error::source(&error).is_some());
    }
}

#[test]
fn rejected_table_leaves_source_bytes_unchanged() {
    let directory = apply_session(settings(1, 1, 1), 1, [0, 0]);
    let text = "parameters! {\r\n    X(x): 250, 100, 400; // comment\r\n}\r\n   \r\n";
    assert!(matches!(
        apply_error(&directory, text),
        apply::ApplyError::InvalidLine { line: 2, .. }
    ));

    let wrong_start = APPLY_TABLE.replace("X(x): +250,", "X(x): 251,");
    assert!(matches!(
        apply_error(&directory, &wrong_start),
        apply::ApplyError::StartMismatch { name, default: 251, start }
            if name == "X" && start == 250.0
    ));
}

#[test]
fn apply_preserves_indentation_trailing_space_and_crlf() {
    let directory = apply_session(settings(1, 1, 1), 1, [0, 0]);
    let text = "outside\r\n    parameters! { \r\n/// 説明\r\n X(x): +0250, +100, 400; \t\r\n \r\n  } \r\noutside\r\n";
    let source = apply_source(&directory, text);
    apply::apply(&directory.0, &source).unwrap();
    assert_eq!(
        fs::read(source).unwrap(),
        text.replace("+0250", "250").as_bytes()
    );
}

#[test]
fn apply_rejects_locked_sessions_and_keeps_io_sources() {
    let directory = apply_session(settings(1, 1, 1), 1, [0, 0]);
    let _lock = lock_run_directory(&directory.0).unwrap();
    let error = apply_error(&directory, APPLY_TABLE);
    assert!(
        matches!(error, apply::ApplyError::Lock(ref e) if e.kind() == io::ErrorKind::WouldBlock)
    );
    assert!(std::error::Error::source(&error).is_some());
}

#[test]
fn apply_reports_and_preserves_parameters_not_in_session() {
    let directory = apply_session(settings(1, 1, 1), 1, [0, 0]);
    let source = apply_source(&directory, APPLY_TABLE);
    let report = apply::apply(&directory.0, &source).unwrap();
    assert_eq!(
        fs::read(source.clone()).unwrap(),
        APPLY_TABLE.replace("+250", "250").as_bytes()
    );
    assert_eq!(
        report,
        format!(
            "X: start=250 final=250 integer=250 unchanged\nY: not in session\nZ: not in session\nchanged=0 unchanged=1 source={}\n",
            source.display()
        )
    );
}

#[test]
fn apply_rounds_half_values_away_from_zero_including_negative_values() {
    for (start, delta, expected_final, integer) in [
        (2, 0.5, 2.5, 3),
        (-2, -0.5, -2.5, -3),
        (-2, -0.25, -2.25, -2),
    ] {
        let mut s = settings(1, 1, 1);
        s.alpha = 0.0;
        s.gamma = 0.0;
        s.parameters = vec![Parameter {
            start: f64::from(start),
            min: -10,
            max: 10,
            c_end: 1.0,
            r_end: f64::abs(delta) / 2.0,
            ..parameter()
        }];
        let sign = if delta > 0.0 {
            flips(&s, 1)[0]
        } else {
            -flips(&s, 1)[0]
        };
        let directory = apply_session(s, 1, [sign, sign]);
        let text = format!("parameters! {{\nX(x): {start}, -10, 10;\n}}");
        let source = apply_source(&directory, &text);
        let report = apply::apply(&directory.0, &source).unwrap();
        assert_eq!(
            fs::read_to_string(source).unwrap(),
            format!("parameters! {{\nX(x): {integer}, -10, 10;\n}}")
        );
        assert!(report.contains(&format!(
            "start={start} final={expected_final} integer={integer} "
        )));
    }
}

#[test]
fn apply_parses_actual_search_parameter_table_and_valid_defaults() {
    let entries = apply::parse_table(include_str!("../../../search/params.rs")).unwrap();
    assert!(!entries.is_empty());
    for entry in entries {
        assert!(
            (entry.min..=entry.max).contains(&entry.default),
            "{}",
            entry.name
        );
    }
}

#[test]
fn apply_cli_requires_both_paths_and_executes_without_engine_arguments() {
    for args in [
        vec!["spsa_runner", "apply", "--run-dir", "run"],
        vec!["spsa_runner", "apply", "--source", "params.rs"],
    ] {
        assert!(Arguments::try_parse_from(args).is_err());
    }
    let directory = apply_session(settings(1, 1, 1), 1, [0, 0]);
    let source = apply_source(&directory, APPLY_TABLE);
    let arguments = Arguments::try_parse_from([
        "spsa_runner",
        "apply",
        "--run-dir",
        directory.0.to_str().unwrap(),
        "--source",
        source.to_str().unwrap(),
    ])
    .unwrap();
    execute(arguments, &[]).unwrap();
    assert_eq!(
        fs::read(source).unwrap(),
        APPLY_TABLE.replace("+250", "250").as_bytes()
    );
}

// [`super::apply`]は調整設定だけを読み、起動記録のない旧形式も反映する。
#[test]
fn apply_reads_only_settings_and_matches_old_manifest_results() {
    let mut settings = settings(1, 1, 1);
    settings.parameters[0].r_end = 0.1;
    let directory = apply_session(settings, 1, [1, 1]);
    let source = apply_source(&directory, APPLY_TABLE);
    // N=1、seed 42の負の摂動とD=2から、θ=250-0.1×15×2。
    let expected = APPLY_TABLE.replace("X(x): +250,", "X(x): 247,");
    apply::apply(&directory.0, &source).unwrap();
    assert_eq!(fs::read_to_string(&source).unwrap(), expected);
    let path = directory.0.join("manifest.json");
    let original: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let mut old = original.clone();
    old["runner"] = serde_json::json!({"version": "test", "sha256": "c".repeat(64)});
    old["cpu"] = serde_json::json!({"model": "test", "physical_cores": 2, "logical_cores": 2, "physical_memory_bytes": 1024});
    let history = directory.0.join("invocations.json");
    fs::remove_file(&history).unwrap();
    let iteration = directory.0.join("iterations/00000000000000000001.json");
    let saved_iteration = fs::read(&iteration).unwrap();
    for value in [
        old,
        serde_json::json!({"settings": original["settings"], "unrelated": true}),
    ] {
        let saved_manifest = serde_json::to_vec(&value).unwrap();
        fs::write(&path, &saved_manifest).unwrap();
        fs::write(&source, APPLY_TABLE).unwrap();
        apply::apply(&directory.0, &source).unwrap();
        assert_eq!(fs::read_to_string(&source).unwrap(), expected);
        assert_eq!(fs::read(&path).unwrap(), saved_manifest);
        assert_eq!(fs::read(&iteration).unwrap(), saved_iteration);
        assert!(!history.exists());
    }
}

#[test]
fn apply_preserves_source_and_existing_temporary_file_on_write_failure() {
    let directory = apply_session(settings(1, 1, 1), 1, [0, 0]);
    let temporary = directory
        .0
        .join(format!(".params.rs.{}.tmp", std::process::id()));
    fs::write(&temporary, b"existing temporary file").unwrap();
    assert!(matches!(
        apply_error(&directory, APPLY_TABLE),
        apply::ApplyError::Write(_)
    ));
    assert_eq!(fs::read(temporary).unwrap(), b"existing temporary file");
}

// [`super::cli::Arguments::resume`]と`docs/adr/resume-from-the-manifest-and-accept-rebuilt-tuning-commits.md`に従う。
#[test]
fn resume_cli_accepts_only_the_run_directory() {
    assert!(Arguments::try_parse_from(["spsa_runner", "--resume", "run"]).is_ok());
    for (flag, value) in [
        ("--run-dir", "new"),
        ("--option", "EvalFile=a"),
        ("--seed", "42"),
        ("--engine", "./engine"),
        ("--engine-args", "--search mcts"),
        ("--params", "params.txt"),
        ("--rules", "JCSA"),
        ("--each", "nodes=1"),
        ("--concurrency", "1"),
        ("--iterations", "2"),
        ("--pairs-per-iteration", "1"),
        ("--max-ply", "4096"),
        ("--response-timeout", "120"),
    ] {
        let error = Arguments::try_parse_from(["spsa_runner", "--resume", "run", flag, value])
            .err()
            .unwrap_or_else(|| panic!("--resume must conflict with {flag}"));
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::ArgumentConflict,
            "{flag}"
        );
        assert_eq!(error.exit_code(), 2, "{flag}");
    }
}

#[test]
fn engine_args_require_a_commit_for_new_sessions_and_params() {
    for (prefix, suffix) in [
        (
            &["spsa", "--run-dir", "run", "--seed", "1"][..],
            &[
                "--params",
                "params.txt",
                "--rules",
                "JCSA",
                "--each",
                "nodes=1",
                "--concurrency",
                "1",
                "--iterations",
                "1",
                "--pairs-per-iteration",
                "1",
            ][..],
        ),
        (&["spsa", "params"][..], &[][..]),
    ] {
        let parse = |engine, extra: Option<&str>| {
            Arguments::try_parse_from(
                prefix
                    .iter()
                    .copied()
                    .chain(["--engine", engine])
                    .chain(extra.into_iter().flat_map(|value| ["--engine-args", value]))
                    .chain(suffix.iter().copied()),
            )?
            .parse_engine_args()
        };
        for engine in ["commit:abc", "./engine"] {
            assert!(
                parse(engine, None).unwrap().is_empty(),
                "{prefix:?} {engine}"
            );
        }
        for (extra, expected) in [
            ("", &[][..]),
            (" \t ", &[][..]),
            ("--search mcts", &["--search", "mcts"][..]),
            ("  --search   mcts  ", &["--search", "mcts"][..]),
        ] {
            assert_eq!(
                parse("commit:abc", Some(extra)).unwrap(),
                expected,
                "{prefix:?} {extra:?}"
            );
        }
        for extra in ["--search mcts", "", "   "] {
            let error = parse("./engine", Some(extra)).unwrap_err();
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::ValueValidation,
                "{prefix:?} {extra:?}"
            );
            assert!(
                error
                    .to_string()
                    .contains("--engine-args requires --engine commit:<revision>")
            );
        }
    }
    assert!(
        Arguments::try_parse_from(["spsa", "--resume", "run"])
            .unwrap()
            .parse_engine_args()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn commit_startup_adds_protocol_without_recording_it() {
    for (extra, expected) in [
        (
            &["--search".to_owned(), "mcts".to_owned()][..],
            &["--protocol", "usi", "--search", "mcts"][..],
        ),
        (&[][..], &["--protocol", "usi"][..]),
    ] {
        let (args, identity) =
            engine::commit_startup("a".repeat(40), "b".repeat(64), PathBuf::from("."), extra);
        assert_eq!(args, expected);
        let EngineIdentity::Commit { args, .. } = identity else {
            panic!("expected a commit identity");
        };
        assert_eq!(args, extra);
    }
}

fn manifest_with_engine_args() -> Manifest {
    let mut saved = manifest(settings(1, 1, 1));
    let EngineIdentity::Commit { args, .. } = &mut saved.engine else {
        panic!("expected a commit identity");
    };
    *args = vec!["--search".to_owned(), "mcts".to_owned()];
    saved
}

#[test]
fn resume_restores_commit_startup_args_from_manifest() {
    let directory = Directory::new();
    let saved = manifest_with_engine_args();
    drop(Store::create(&directory.0, &saved).unwrap());

    let (store, _) = Store::resume(&directory.0).unwrap();
    let EngineIdentity::Commit {
        hash,
        sha256,
        args,
        working_directory,
    } = &store.manifest.engine
    else {
        panic!("expected a commit identity");
    };
    assert_eq!(args, &["--search", "mcts"]);
    let (_, extra) = engine::restore_startup(&store.manifest.engine).unwrap();
    let (args, identity) = engine::commit_startup(
        hash.clone(),
        sha256.clone(),
        working_directory.clone(),
        extra,
    );
    assert_eq!(args, ["--protocol", "usi", "--search", "mcts"]);
    engine::check_engine_identity(&store.manifest, &identity, sha256).unwrap();
}

#[test]
fn resume_rejects_manifest_missing_commit_startup_args() {
    let directory = Directory::new();
    let saved = manifest_with_engine_args();
    drop(Store::create(&directory.0, &saved).unwrap());
    let path = directory.0.join("manifest.json");
    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    value["engine"]
        .as_object_mut()
        .unwrap()
        .remove("args")
        .unwrap();
    fs::write(path, serde_json::to_vec(&value).unwrap()).unwrap();

    let error = Store::resume(&directory.0).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert!(error.to_string().contains("missing field `args`"));
}

#[test]
fn spsa_rules_file_run_saves_source_and_restores_engine_without_the_file() {
    let jcsa =
        "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard";
    let no_exhaustion =
        "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none";
    for (contents, source, canonical, engine_text) in [
        (
            "# comment\n jCsA \n\n  exhaustion:none # change\n",
            "jCsA+exhaustion:none",
            no_exhaustion,
            no_exhaustion,
        ),
        ("# comment\n jCsA \n", "jCsA", jcsa, "jCsA"),
    ] {
        let directory = Directory::new();
        fs::create_dir(&directory.0).unwrap();
        let engine = directory.0.join("tuning-engine");
        let path = directory.0.join("rules.txt");
        let run = directory.0.join("run");
        fs::write(&engine, b"engine identity only").unwrap();
        fs::write(&path, contents).unwrap();
        let mut arguments = Arguments::try_parse_from([
            "spsa",
            "--run-dir",
            run.to_str().unwrap(),
            "--seed",
            "42",
            "--engine",
            engine.to_str().unwrap(),
            "--params",
            "params.txt",
            "--rules-file",
            path.to_str().unwrap(),
            "--each",
            "nodes=1",
            "--concurrency",
            "1",
            "--iterations",
            "1",
            "--pairs-per-iteration",
            "1",
        ])
        .unwrap();
        let rules = arguments.rule_input.load().unwrap();
        let player = resolve_new_engine(&arguments, &[], &rules).unwrap();
        assert_eq!(player.rule_set_text, engine_text);
        let manifest = session_manifest(&arguments, &player, rules, settings(1, 1, 1)).unwrap();
        drop(Store::create(&run, &manifest).unwrap());
        let json: serde_json::Value =
            serde_json::from_slice(&fs::read(run.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(json["rules_source"], source);
        assert_eq!(json["canonical_rules"], canonical);

        fs::remove_file(path).unwrap();
        let (saved, _) = Store::resume(&run).unwrap();
        let player = restore_engine(&saved.manifest).unwrap();
        assert_eq!(player.rule_set_text, engine_text);
    }
}

#[test]
fn spsa_pair_record_uses_canonical_rules_even_for_a_standalone_preset() {
    let mut saved = manifest(settings(1, 1, 1));
    saved.max_ply = 1; // 開始手順だけで打ち切り、エンジンを起動しない。
    let player = resolve_player(
        parse_player_spec("random").unwrap(),
        parse_search_limit("nodes=1").unwrap(),
        None,
        "JCSA",
        Vec::new(),
        None,
    )
    .unwrap();
    let values = PairValues {
        number: 1,
        plus: vec![251],
        minus: vec![249],
    };
    let pair = play_tuning_pair(
        &saved,
        &player,
        Rules::JCSA,
        &values,
        &AtomicBool::new(false),
    )
    .unwrap()
    .unwrap();
    let rules: Vec<_> = pair
        .output
        .split_whitespace()
        .filter_map(|word| word.strip_prefix("rules="))
        .collect();
    assert_eq!(rules, [saved.canonical_rules.as_str()]);
    assert!(
        pair.output
            .lines()
            .any(|line| line.starts_with("pair 1 game 1: "))
    );
    assert!(
        pair.output
            .lines()
            .any(|line| line.starts_with("pair 1 game 2: "))
    );
}

#[test]
fn spsa_manifest_persists_rule_text_and_rejects_a_mismatch_before_engine_start() {
    let directory = Directory::new();
    let mut m = manifest(settings(1, 1, 1));
    drop(Store::create(&directory.0, &m).unwrap());
    let (store, _) = Store::resume(&directory.0).unwrap();
    assert_eq!(
        store.manifest.canonical_rules,
        "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard"
    );
    drop(store);

    m.canonical_rules = Rules::HACHU.to_string();
    fs::write(
        directory.0.join("manifest.json"),
        serde_json::to_vec(&m).unwrap(),
    )
    .unwrap();
    let arguments = Arguments::try_parse_from([
        std::ffi::OsStr::new("spsa"),
        std::ffi::OsStr::new("--resume"),
        directory.0.as_os_str(),
    ])
    .unwrap();
    let error = execute(arguments, &[]).unwrap_err();
    let error = error.downcast_ref::<io::Error>().unwrap();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert_eq!(
        error.to_string(),
        "canonical_rules does not match rules_source"
    );
}

#[test]
fn resume_rejects_a_rule_array_before_restoring_an_engine() {
    let directory = Directory::new();
    let m = manifest(settings(1, 1, 1));
    drop(Store::create(&directory.0, &m).unwrap());
    let mut document = serde_json::to_value(m).unwrap();
    document["canonical_rules"] = serde_json::json!(["lion-counter:protected"]);
    fs::write(
        directory.0.join("manifest.json"),
        serde_json::to_vec(&document).unwrap(),
    )
    .unwrap();
    let error = Store::resume(&directory.0).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert!(error.get_ref().unwrap().is::<serde_json::Error>());
}

#[test]
fn resume_rejects_old_manifest_fields_on_read() {
    for field in ["runner", "cpu"] {
        let directory = Directory::new();
        let m = manifest(settings(1, 1, 1));
        drop(Store::create(&directory.0, &m).unwrap());
        let mut value = serde_json::to_value(m).unwrap();
        value[field] = serde_json::json!({});
        fs::write(
            directory.0.join("manifest.json"),
            serde_json::to_vec(&value).unwrap(),
        )
        .unwrap();
        // 起動履歴より先にmanifestの未知の欄で拒否する。
        fs::remove_file(directory.0.join("invocations.json")).unwrap();
        let error = Store::resume(&directory.0).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("unknown field"));
    }
}

#[test]
fn resume_rejects_missing_or_empty_invocations() {
    let directory = Directory::new();
    drop(Store::create(&directory.0, &manifest(settings(1, 1, 1))).unwrap());
    let path = directory.0.join("invocations.json");
    fs::write(&path, b"[]").unwrap();
    let error = Store::resume(&directory.0).unwrap_err();
    assert_eq!(
        error.get_ref().unwrap().downcast_ref::<ResumeError>(),
        Some(&ResumeError::EmptyInvocations)
    );
    fs::remove_file(path).unwrap();
    assert_eq!(
        Store::resume(&directory.0).unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
}

#[test]
fn cached_rebuilt_commit_emits_notice_on_stderr() {
    const CHILD: &str = "MINASE_TEST_RESUME_REBUILT_COMMIT";
    if let Some(run) = std::env::var_os(CHILD) {
        let m = storage::read_manifest(Path::new(&run)).unwrap();
        let player = restore_engine(&m).unwrap();
        assert_eq!(player.args, ["--protocol", "usi", "--search", "mcts"]);
        let EngineIdentity::Commit { hash, .. } = &m.engine else {
            panic!("expected a commit engine");
        };
        assert_eq!(
            player.identity,
            EngineIdentity::Commit {
                hash: hash.clone(),
                sha256: sha256_file(&player.path).unwrap(),
                args: vec!["--search".into(), "mcts".into()],
                working_directory: std::env::current_dir().unwrap(),
            }
        );
        return;
    }

    let repository = Directory::new();
    let clone = std::process::Command::new("git")
        .args(["clone", "--shared", "--no-checkout"])
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .arg(&repository.0)
        .output()
        .unwrap();
    assert!(
        clone.status.success(),
        "{}",
        String::from_utf8_lossy(&clone.stderr)
    );
    let revision = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(&repository.0)
        .output()
        .unwrap();
    assert!(revision.status.success());
    let hash = String::from_utf8(revision.stdout)
        .unwrap()
        .trim()
        .to_owned();
    let cache = repository
        .0
        .join("target/match-cache")
        .join(format!("{hash}-tuning"));
    fs::create_dir_all(&cache).unwrap();
    let binary = cache.join(format!("minase{}", std::env::consts::EXE_SUFFIX));
    // 解決器のキャッシュは正しい検査和を持ち、エンジンの起動やビルドは行わない。
    fs::write(&binary, b"must never be executed").unwrap();
    let digest = sha256_file(&binary).unwrap();
    fs::write(binary.with_extension("sha256"), &digest).unwrap();
    let run = repository.0.join("run");
    let mut m = manifest(settings(1, 1, 1));
    // 子プロセスのcurrent_dirに合わせ、Unixではシンボリックリンクを解決する。
    // WindowsではabsoluteでDirectory::newが追加した「..」を解決し、
    // canonicalizeが付ける拡張長パス接頭辞は持ち込まない。
    #[cfg(unix)]
    let working_directory = fs::canonicalize(&repository.0).unwrap();
    #[cfg(not(unix))]
    let working_directory = std::path::absolute(&repository.0).unwrap();
    m.engine = EngineIdentity::Commit {
        hash,
        sha256: digest.clone(),
        args: vec!["--search".into(), "mcts".into()],
        working_directory,
    };
    m.engine_sha256 = "0".repeat(64);
    drop(Store::create(&run, &m).unwrap());
    let manifest_path = run.join("manifest.json");
    let history = fs::read(run.join("invocations.json")).unwrap();
    for rebuilt in [true, false] {
        if !rebuilt {
            m.engine_sha256.clone_from(&digest);
            fs::write(&manifest_path, serde_json::to_vec(&m).unwrap()).unwrap();
        }
        let saved = fs::read(&manifest_path).unwrap();

        // 作業ディレクトリの変更を子プロセスに限定し、並列のテストから隔離する。
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "spsa_runner::tests::cached_rebuilt_commit_emits_notice_on_stderr",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CHILD, &run)
            .current_dir(&repository.0)
            .output()
            .unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(output.status.success(), "{stderr}");
        assert!(
            String::from_utf8(output.stdout)
                .unwrap()
                .contains("1 passed")
        );
        let mut notices = stderr.lines().filter(|line| line.starts_with("notice:"));
        if rebuilt {
            let notice = notices.next().expect("notice for changed starting digest");
            assert!(notice.contains(&m.engine_sha256));
            assert!(notice.contains(&digest));
        }
        assert!(notices.next().is_none(), "{stderr}");
        assert_eq!(fs::read(&manifest_path).unwrap(), saved);
        assert_eq!(fs::read(run.join("invocations.json")).unwrap(), history);
    }
}

#[test]
fn resume_commit_identity_includes_hash_arguments_and_working_directory() {
    let m = manifest(settings(1, 1, 1));
    let cwd = std::env::current_dir().unwrap();
    for (hash, args, directory, matches) in [
        ("a", Vec::new(), cwd.clone(), true),
        ("c", Vec::new(), cwd.clone(), false),
        (
            "a",
            vec!["--search".into(), "mcts".into()],
            cwd.clone(),
            false,
        ),
        ("a", Vec::new(), cwd.join("different-directory"), false),
    ] {
        let resolved = EngineIdentity::Commit {
            hash: hash.repeat(40),
            sha256: m.engine_sha256.clone(),
            args,
            working_directory: directory,
        };
        let expected = if matches {
            Ok(())
        } else {
            Err(ResumeError::EngineIdentityMismatch)
        };
        assert_eq!(
            engine::check_engine_identity(&m, &resolved, &m.engine_sha256),
            expected
        );
    }

    let m = manifest_with_engine_args();
    let rebuilt_sha256 = "c".repeat(64);
    for (args, expected) in [
        (Vec::new(), Err(ResumeError::EngineIdentityMismatch)),
        (
            vec!["--search".into(), "alphabeta".into()],
            Err(ResumeError::EngineIdentityMismatch),
        ),
        (vec!["--search".into(), "mcts".into()], Ok(())),
    ] {
        let resolved = EngineIdentity::Commit {
            hash: "a".repeat(40),
            sha256: rebuilt_sha256.clone(),
            args,
            working_directory: cwd.clone(),
        };
        assert_eq!(
            engine::check_engine_identity(&m, &resolved, &rebuilt_sha256),
            expected,
            "{resolved:?}"
        );
    }
}

#[test]
fn resume_rejects_changed_engine_hash_and_working_directory_without_appending() {
    for change in ["hash", "directory"] {
        let directory = Directory::new();
        let path = std::env::current_exe().unwrap();
        let mut m = manifest(settings(1, 1, 1));
        m.engine = EngineIdentity::Command {
            program: path.clone(),
            args: vec![],
            protocol: StoredProtocol::Usi,
            working_directory: std::env::current_dir().unwrap(),
        };
        m.engine_sha256 = sha256_file(&path).unwrap();
        let expected = if change == "hash" {
            m.engine_sha256 = "0".repeat(64);
            ResumeError::EngineIdentityMismatch
        } else {
            if let EngineIdentity::Command {
                working_directory, ..
            } = &mut m.engine
            {
                *working_directory = directory.0.clone();
            }
            ResumeError::WorkingDirectoryMismatch
        };
        drop(Store::create(&directory.0, &m).unwrap());
        let before = fs::read(directory.0.join("invocations.json")).unwrap();
        let error = execute(
            Arguments::try_parse_from(["spsa_runner", "--resume", directory.0.to_str().unwrap()])
                .unwrap(),
            &[],
        )
        .unwrap_err();
        assert_eq!(
            error
                .downcast_ref::<io::Error>()
                .unwrap()
                .get_ref()
                .unwrap()
                .downcast_ref::<ResumeError>(),
            Some(&expected)
        );
        assert_eq!(
            fs::read(directory.0.join("invocations.json")).unwrap(),
            before
        );
    }
}
