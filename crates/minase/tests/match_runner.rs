//! 自己対局測定ハーネスのプロセス境界を検査する統合テスト。

#[path = "common/engine.rs"]
pub mod engine;

#[cfg(unix)]
#[path = "match_runner/network.rs"]
mod network;

use engine::{FIXED_NETWORK, match_candidate_specs, run_cli};
use minase::harness::{
    PairRecord, TerminationRecord, TurnResponse, generate_opening, stored_color,
};
use minase_core::{Rules, rng::derive_seed};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

struct Directory {
    root: std::path::PathBuf,
    path: std::path::PathBuf,
}
impl std::ops::Deref for Directory {
    type Target = std::path::Path;
    fn deref(&self) -> &Self::Target {
        &self.path
    }
}
impl AsRef<std::path::Path> for Directory {
    fn as_ref(&self) -> &std::path::Path {
        &self.path
    }
}
impl AsRef<std::ffi::OsStr> for Directory {
    fn as_ref(&self) -> &std::ffi::OsStr {
        self.path.as_os_str()
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        match std::fs::remove_dir_all(&self.root) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => panic!("cannot remove {}: {error}", self.root.display()),
        }
    }
}
fn run_directory() -> Directory {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "minase-match-run-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir(&root).unwrap();
    Directory {
        path: root.join("run"),
        root,
    }
}

fn run_random_match(concurrency: &str, pairs: &str) -> String {
    let run_dir = run_directory();
    let output = run_cli("match", |command| {
        command
            .args(["run", "--rules", "JCSA"])
            .arg("--run-dir")
            .arg(&run_dir)
            .args([
                "--seed",
                "20260811",
                "--candidate",
                "random",
                "--baseline",
                "random",
                "--each",
                "nodes=1",
                "--response-timeout",
                "5",
                "--max-ply",
                "400",
                "--concurrency",
                concurrency,
                "elo",
                "--pairs",
                pairs,
            ])
    })
    .expect("match_runner must start");
    assert!(
        output.status.success(),
        "match_runner failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("match_runner output must be UTF-8")
}

fn without_elapsed(output: &str) -> String {
    output
        .lines()
        .filter(|line| !line.starts_with("elapsed:") && !line.starts_with("run_dir:"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn read_pair(dir: &Path, number: u64) -> PairRecord {
    let data = std::fs::read(dir.join("pairs").join(format!("{number:020}.json"))).unwrap();
    serde_json::from_slice(&data).unwrap()
}

fn without_measurements(mut pair: PairRecord, compare_ponder: bool) -> PairRecord {
    for game in &mut pair.games {
        game.wall_time_ns = 0;
        game.candidate_cpu_time_ns = None;
        game.baseline_cpu_time_ns = None;
        game.candidate_peak_rss_bytes = None;
        game.baseline_peak_rss_bytes = None;
        for turn in &mut game.turns {
            turn.think_time_ns = 0;
            turn.evaluation = None;
            turn.stop_reason = None;
            turn.completed_time_ms = None;
            if !compare_ponder {
                turn.ponder = None;
            }
        }
    }
    pair
}

fn run_minase_candidate_match(candidate: &str) -> (String, PairRecord) {
    let run_dir = run_directory();
    let output = run_cli("match", |command| {
        command
            .arg("run")
            .arg("--candidate-option")
            .arg(format!("EvalFile={FIXED_NETWORK}"))
            .args(["--candidate-hash", "1", "--rules", "JCSA"])
            .arg("--run-dir")
            .arg(&run_dir)
            .args([
                "--candidate",
                candidate,
                "--baseline",
                "random",
                "--each",
                "depth=1",
                "--seed",
                "20260824",
                "--max-ply",
                "400",
                "--concurrency",
                "1",
                "elo",
                "--pairs",
                "1",
            ])
    })
    .expect("match_runner must start");
    assert!(
        output.status.success(),
        "match_runner failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    (
        String::from_utf8(output.stdout).expect("match_runner output must be UTF-8"),
        read_pair(&run_dir, 1),
    )
}

#[test]
fn random_usi_match_output_is_independent_of_concurrency() {
    let sequential = run_random_match("1", "4");
    let parallel = run_random_match("4", "4");

    assert!(sequential.contains("summary: mode=elo pairs=4 valid_pairs=4 discarded_pairs=0"));
    assert!(sequential.contains("engine_failures: illegal_moves=0 crashes=0 timeouts=0"));
    assert_eq!(without_elapsed(&sequential), without_elapsed(&parallel));

    // docs/guides/sprt-reference.md「ペア対局と再現性」に従い、開始局面のシードはペア番号から決定的に派生する。
    // pair_seed=の相異により、全ペアへ同じシードを渡していないことを確かめる。
    let seeds: Vec<&str> = sequential
        .lines()
        .filter_map(|line| {
            line.split_whitespace()
                .find(|token| token.starts_with("pair_seed="))
        })
        .collect();
    assert_eq!(seeds.len(), 4);
    let unique: std::collections::HashSet<&str> = seeds.iter().copied().collect();
    assert_eq!(unique.len(), 4);
}

// docs/guides/sprt-reference.md「エンジンの指定方法」に従い、同じminaseバイナリへ同じ局面と深さ制限を渡すと、
// CECPでもUSIでも異常なく同じ着手列と結果を得る。
// [`minase::harness::parse_player_spec`]は起動指定の原文を表示名に保つため、その表示と経過時間を正規化して比較する。
#[test]
fn minase_cecp_match_is_failure_free_and_matches_usi() {
    let (cecp_spec, usi_spec) = match_candidate_specs();
    let (cecp, cecp_pair) = run_minase_candidate_match(&cecp_spec);
    let (usi, usi_pair) = run_minase_candidate_match(&usi_spec);
    let no_failures =
        "engine_failures: illegal_moves=0 crashes=0 timeouts=0 time_forfeits=0 rejected_moves=0";
    assert!(cecp.contains(no_failures));
    assert!(usi.contains(no_failures));

    let normalized_cecp = cecp.replace(&cecp_spec, "<candidate>");
    let normalized_usi = usi.replace(&usi_spec, "<candidate>");
    assert_eq!(
        without_elapsed(&normalized_cecp),
        without_elapsed(&normalized_usi)
    );
    for game in &usi_pair.games {
        assert!(
            game.turns
                .iter()
                .any(|turn| matches!(turn.response, TurnResponse::Move { .. })),
            "each game must compare moves after the shared opening"
        );
    }
    assert_eq!(
        without_measurements(cecp_pair, false),
        without_measurements(usi_pair, false)
    );
}

// docs/guides/sprt-reference.md「実行ディレクトリと再開」に従い、確定済みペアを保ち、欠番だけを再実行する。
// 欠番を補った結果はペア番号順に取り込み、連続実行と同じ統計を復元する。
#[test]
fn resume_fills_the_lowest_gap_and_preserves_later_records() {
    let run_dir = run_directory();
    let run = |operation: &str| {
        run_cli("match", |command| {
            command.arg("run").arg(operation).arg(&run_dir);
            if operation == "--run-dir" {
                command.args(["--rules", "JCSA"]);
                command.args([
                    "--seed",
                    "20260828",
                    "--candidate",
                    "random",
                    "--baseline",
                    "random",
                    "--each",
                    "depth=1",
                    "--response-timeout",
                    "5",
                    "--max-ply",
                    "400",
                    "--concurrency",
                    "1",
                    "gsprt",
                    "--max-pairs",
                    "3",
                ]);
            }
            command
        })
        .expect("match_runner must start")
    };

    let initial = run("--run-dir");
    assert!(
        initial.status.success(),
        "{}",
        String::from_utf8_lossy(&initial.stderr)
    );
    let value = json_file(&run_dir.join("manifest.json"));
    assert_eq!(value["format_version"], 9);
    assert!(value.get("runner").is_none());
    assert!(value.get("cpu").is_none());
    assert_eq!(
        value["candidate"]["identity"],
        serde_json::json!({"kind": "random"})
    );
    let pair2 = run_dir.join("pairs/00000000000000000002.json");
    let pair2_before = read_pair(&run_dir, 2);
    let pair3 = run_dir.join("pairs/00000000000000000003.json");
    let pair3_before = std::fs::read(&pair3).unwrap();
    std::fs::remove_file(&pair2).unwrap();
    let mut interrupted = json_file(&run_dir.join("summary.json"));
    interrupted["invocation_active"] = serde_json::json!(true);
    write_json(&run_dir.join("summary.json"), &interrupted);

    let resumed = run("--resume");
    assert!(
        resumed.status.success(),
        "{}",
        String::from_utf8_lossy(&resumed.stderr)
    );
    assert_eq!(
        without_measurements(read_pair(&run_dir, 2), true),
        without_measurements(pair2_before, true)
    );
    assert_eq!(std::fs::read(&pair3).unwrap(), pair3_before);

    let initial = String::from_utf8(initial.stdout).unwrap();
    let resumed = String::from_utf8(resumed.stdout).unwrap();
    for prefix in ["summary:", "pentanomial:", "llr:", "engine_failures:"] {
        assert_eq!(
            unique_line(&initial, prefix),
            unique_line(&resumed, prefix),
            "{prefix}"
        );
    }
    assert!(resumed.contains("pair 1: loaded from saved record"));
    assert!(resumed.contains("pair 3: loaded from saved record"));
}

fn unique_line<'a>(text: &'a str, prefix: &str) -> &'a str {
    let mut matching = text.lines().filter_map(|line| line.strip_prefix(prefix));
    let line = matching
        .next()
        .unwrap_or_else(|| panic!("missing {prefix}"));
    assert!(matching.next().is_none(), "repeated {prefix}");
    line
}

// --ponderは両エンジンがUSIかつ時間制御の場合だけ受理する。
// 深さ制限との併用は、実行ディレクトリを作る前に引数エラーにする。
#[test]
fn ponder_invalid_conditions_do_not_create_run_directory() {
    let run_dir = run_directory();
    let output = run_cli("match", |command| {
        command
            .arg("run")
            .args(["--rules", "JCSA"])
            .arg("--run-dir")
            .arg(&run_dir)
            .arg("--ponder")
            .args(["--each", "depth=4"])
            .args(["--concurrency", "2", "elo", "--pairs", "1"])
    })
    .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("--ponder"));
    assert!(!run_dir.exists());
}

fn json_file(path: &std::path::Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn write_json(path: &std::path::Path, value: &serde_json::Value) {
    std::fs::write(path, serde_json::to_vec(value).unwrap()).unwrap();
}

// 版9の読み手を新規対局の書き手を経由せずに検証する。完了済みペアでは両局とも
// 開始手順直後に同じ手番が投了するため、候補は先後を通して1勝1敗になる。
fn resume_fixture(dir: &Path, mode: serde_json::Value, target: u64, completed: u64) {
    use serde_json::json;
    const SEED: u64 = 42;
    std::fs::create_dir(dir).unwrap();
    std::fs::File::create(dir.join(".match_runner.lock")).unwrap();
    std::fs::create_dir(dir.join("pairs")).unwrap();
    let random = json!({
        "identity": {"kind": "random"},
        "limit": {"kind": "fixed", "depth": 1, "nodes": null},
        "options": [],
        "network_sha256": null
    });
    write_json(
        &dir.join("manifest.json"),
        &json!({
            "format_version": 9,
            "ponder": false,
            "candidate": random,
            "baseline": random,
            "rules_source": "JCSA",
            "canonical_rules": "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard",
            "mode": mode,
            "seed": SEED,
            "max_ply": 16,
            "response_timeout_secs": 5,
            "engine_threads": {"candidate": 1, "baseline": 1},
            "hash_mb": {"candidate": null, "baseline": null},
            "concurrency": 1
        }),
    );
    write_json(
        &dir.join("invocations.json"),
        &json!([{
            "runner": {"version":"fixture", "sha256":"0".repeat(64)},
            "cpu": {"model":"fixture", "physical_cores":2, "logical_cores":2, "physical_memory_bytes":1024},
            "target_pairs": target
        }]),
    );
    write_json(
        &dir.join("summary.json"),
        &json!({"active_wall_time_ns": 1, "interrupted": false, "invocation_active": false}),
    );
    for number in 1..=completed {
        let pair_seed = derive_seed(SEED, number);
        let opening = generate_opening(Rules::JCSA, pair_seed);
        let loser = stored_color(opening.game.position().side_to_move());
        let game = |candidate_color, first_seed| {
            json!({
                "candidate_color": candidate_color,
                "candidate_seed": derive_seed(pair_seed.get(), first_seed).get(),
                "baseline_seed": derive_seed(pair_seed.get(), first_seed + 1).get(),
                "wall_time_ns": 1,
                "candidate_cpu_time_ns": null,
                "baseline_cpu_time_ns": null,
                "candidate_peak_rss_bytes": null,
                "baseline_peak_rss_bytes": null,
                "turns": [{
                    "side": loser, "think_time_ns": 0, "evaluation": null,
                    "stop_reason": null, "completed_time_ms": null, "ponder": null,
                    "response": {"kind": "resigned"}
                }],
                "termination": TerminationRecord::Resigned { loser }
            })
        };
        write_json(
            &dir.join("pairs").join(format!("{number:020}.json")),
            &json!({
                "pair_number": number,
                "pair_seed": pair_seed.get(),
                "opening": {"seed": opening.seed.get(), "moves": opening.usi_moves},
                "games": [game("black", 1), game("white", 3)],
                "category": 2
            }),
        );
    }
}

fn resume_run(path: &std::path::Path, args: &[&str]) -> std::process::Output {
    run_cli("match", |command| {
        command.args(["run", "--resume"]).arg(path).args(args)
    })
    .unwrap()
}

#[test]
fn resume_reports_ponder_counts_from_both_saved_pairs() {
    use serde_json::json;

    let dir = run_directory();
    resume_fixture(&dir, json!({"kind": "elo"}), 2, 0);
    let manifest_path = dir.join("manifest.json");
    let mut manifest = json_file(&manifest_path);
    manifest["seed"] = json!(1701);
    manifest["ponder"] = json!(true);
    for player in ["candidate", "baseline"] {
        manifest[player]["limit"] =
            json!({"kind": "time", "base_ms": 10000, "increment_ms": 100, "byoyomi_ms": 0});
    }
    write_json(&manifest_path, &manifest);
    for (number, record) in [
        (1, include_bytes!("fixtures/ponder-pair-1.json").as_slice()),
        (2, include_bytes!("fixtures/ponder-pair-2.json").as_slice()),
    ] {
        std::fs::write(dir.join("pairs").join(format!("{number:020}.json")), record).unwrap();
    }

    let output = resume_run(&dir, &[]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    // 保存済みの第1ペアは候補1回・基準2回の的中、第2ペアは基準だけが1回的中する。
    assert_eq!(
        unique_line(&text, "ponder candidate: "),
        "predictions=1 illegal_predictions=0 go_ponder=1 hits=1 moves=5"
    );
    assert_eq!(
        unique_line(&text, "ponder baseline: "),
        "predictions=3 illegal_predictions=0 go_ponder=3 hits=3 moves=5"
    );
}

// 3つとも1勝1敗のペア。擬似度数0.001の制約付き多項尤度を60桁の十進演算で最大化した値。
const BALANCED_GSPRT_LLRS: [f64; 3] = [0.015_039_886_97, 0.030_580_902_12, 0.046_121_399_08];

fn assert_balanced_gsprt_output(text: &str, expected: &[f64]) {
    let mut rows = text
        .lines()
        .filter_map(|line| line.strip_prefix("statistics: "));
    for (index, &expected_llr) in expected.iter().enumerate() {
        let count = index + 1;
        let row = rows
            .next()
            .unwrap_or_else(|| panic!("missing statistics for pair {count}"));
        let (llr, decision) = row
            .strip_prefix(&format!(
                "valid_pairs={count} pentanomial=[0, 0, {count}, 0, 0] llr="
            ))
            .unwrap_or_else(|| panic!("pair {count}: {row}"))
            .split_once(" decision=")
            .unwrap();
        assert!(
            (llr.parse::<f64>().unwrap() - expected_llr).abs() < 1e-9,
            "pair {count}: {row}"
        );
        assert_eq!(decision, "pending");
    }
    assert!(
        rows.next().is_none(),
        "extra statistics after {} pairs",
        expected.len()
    );
    let final_llr = unique_line(text, "llr: ").parse::<f64>().unwrap();
    assert!(
        (final_llr - expected.last().unwrap()).abs() < 1e-9,
        "final LLR: {final_llr}"
    );
    assert_eq!(unique_line(text, "decision: "), "pending");
}

fn small_gsprt_run(path: &std::path::Path, hypotheses: &[&str]) -> std::process::Output {
    run_cli("match", |command| {
        command
            .args(["run", "--rules", "JCSA", "--run-dir"])
            .arg(path)
            .args([
                "--seed",
                "1234",
                "--max-ply",
                "16",
                "--concurrency",
                "1",
                "gsprt",
                "--max-pairs",
                "3",
            ])
            .args(hypotheses)
    })
    .unwrap()
}

// 仮説指定の契約: 新規実行で保存した値を逐次判定と最終サマリに使う。
#[cfg(unix)]
#[test]
fn non_default_hypotheses_reach_manifest_and_statistics_output() {
    let parent = run_directory();
    std::fs::create_dir(&parent).unwrap();
    let engine = parent.join("resign.sh");
    std::fs::write(
        &engine,
        r#"
while IFS= read -r line; do
    case "$line" in
        usi) echo usiok ;;
        isready) echo readyok ;;
        go*) echo 'bestmove resign' ;;
        quit) exit 0 ;;
    esac
done
"#,
    )
    .unwrap();
    let player = format!("/bin/sh {}", engine.display());
    let (elo0, elo1) = ("-12.5", "7.25");
    let dir = parent.join(format!("run-{elo0}-{elo1}"));
    let output = run_cli("match", |command| {
        command
            .args(["run", "--rules", "JCSA", "--run-dir"])
            .arg(&dir)
            .args([
                "--seed",
                "1234",
                "--max-ply",
                "16",
                "--concurrency",
                "1",
                "--candidate",
                &player,
                "--baseline",
                &player,
                "gsprt",
                "--max-pairs",
                "1",
                "--elo0",
                elo0,
                "--elo1",
                elo1,
            ])
    })
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains(&format!("hypotheses: elo0={elo0} elo1={elo1}\n")));
    let h0 = elo0.parse::<f64>().unwrap();
    let h1 = elo1.parse::<f64>().unwrap();
    assert_eq!(
        json_file(&dir.join("manifest.json"))["mode"],
        serde_json::json!({
            "kind": "gsprt", "h0_elo": h0, "h1_elo": h1, "alpha": 0.05, "beta": 0.05
        })
    );
    assert_balanced_gsprt_output(&text, &BALANCED_GSPRT_LLRS[..1]);
    for game in read_pair(&dir, 1).games {
        assert!(matches!(game.turns.as_slice(), [turn] if turn.response == TurnResponse::Resigned));
    }
}

#[test]
fn gsprt_invalid_hypotheses_fail_before_creating_a_run() {
    let dir = run_directory();
    let output = small_gsprt_run(&dir, &["--elo0", "5", "--elo1", "5"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(!dir.exists());
}

#[test]
fn gsprt_resume_checks_only_explicit_hypotheses_without_changing_saved_conditions() {
    let dir = run_directory();
    // elo0だけの照合時に、新規実行の既定elo1=10と比較して拒否しないことも検証する。
    resume_fixture(
        &dir,
        serde_json::json!({"kind":"gsprt", "h0_elo":-12.5, "h1_elo":7.25, "alpha":0.05, "beta":0.05}),
        3,
        3,
    );
    let saved: Vec<_> = ["manifest.json", "invocations.json", "summary.json"]
        .into_iter()
        .map(|file| (dir.join(file), std::fs::read(dir.join(file)).unwrap()))
        .collect();
    let args = ["gsprt", "--elo0", "-12.5"];
    let output = resume_run(&dir, &args);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("hypotheses: elo0=-12.5 elo1=7.25\n"));
    assert_balanced_gsprt_output(&text, &BALANCED_GSPRT_LLRS);
    let (flag, value) = ("--elo1", "7.5");
    let output = resume_run(&dir, &["--target-pairs", "4", "gsprt", flag, value]);
    assert!(!output.status.success());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(
        error.contains(flag) && error.contains("does not match the recorded value"),
        "{error}"
    );
    for (path, bytes) in saved {
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
    let output = resume_run(
        &dir,
        &[
            "--target-pairs",
            "4",
            "gsprt",
            "--elo0",
            "-12.5",
            "--elo1",
            "7.25",
        ],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(dir.join("pairs/00000000000000000004.json").is_file());
}

// 結果の表示だけでは起動履歴を変えず、対局を実行する再開だけをinvocations.jsonへ追記する。
// runnerと測定機の変更は再開を拒否する条件にせず、変更を通知して今回の起動情報を記録する。
#[test]
fn resume_records_only_invocations_that_execute_games() {
    let dir = run_directory();
    resume_fixture(&dir, serde_json::json!({"kind":"elo"}), 1, 1);
    let manifest = std::fs::read(dir.join("manifest.json")).unwrap();
    let mut invocations = json_file(&dir.join("invocations.json"));
    invocations[0]["runner"]["sha256"] = serde_json::json!("previous runner");
    invocations[0]["cpu"]["model"] = serde_json::json!("previous machine");
    write_json(&dir.join("invocations.json"), &invocations);
    let before = std::fs::read(dir.join("invocations.json")).unwrap();
    let summary = std::fs::read(dir.join("summary.json")).unwrap();
    let output = resume_run(&dir, &[]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(std::fs::read(dir.join("invocations.json")).unwrap(), before);
    assert_eq!(std::fs::read(dir.join("summary.json")).unwrap(), summary);
    for target in ["0", "1"] {
        assert!(
            !resume_run(&dir, &["--target-pairs", target])
                .status
                .success()
        );
    }
    let mut expected_runner_digest = None;
    let output = run_cli("match", |command| {
        expected_runner_digest =
            Some(minase::harness::sha256_file(Path::new(command.get_program())).unwrap());
        command
            .args(["run", "--resume"])
            .arg(&dir)
            .args(["--target-pairs", "2"])
    })
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stderr)
            .lines()
            .filter(|line| line.starts_with("notice:"))
            .count(),
        1
    );
    let history = json_file(&dir.join("invocations.json"));
    assert_eq!(
        history,
        serde_json::json!([
            invocations[0],
            {
                "runner": {
                    "version": env!("CARGO_PKG_VERSION"),
                    "sha256": expected_runner_digest.unwrap()
                },
                "cpu": minase::harness::cpu_record().unwrap(),
                "target_pairs": 2
            }
        ])
    );
    assert!(dir.join("pairs/00000000000000000002.json").is_file());
    assert_eq!(std::fs::read(dir.join("manifest.json")).unwrap(), manifest);
    assert!(!resume_run(&dir, &["--target-pairs", "2"]).status.success());
    assert!(resume_run(&dir, &[]).status.success());
    assert_eq!(json_file(&dir.join("invocations.json")), history);
}

#[test]
fn resume_mode_arguments_fail_before_loading_a_run() {
    let args = ["gsprt", "--max-pairs", "1"];
    let dir = run_directory();
    let output = resume_run(&dir, &args);
    assert_eq!(
        output.status.code(),
        Some(2),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!dir.exists());
}

#[test]
fn resume_rejects_changed_engine_conditions_without_writes() {
    let dir = run_directory();
    resume_fixture(&dir, serde_json::json!({"kind":"elo"}), 1, 1);
    let original = json_file(&dir.join("manifest.json"));
    for (pointer, replacement, message) in [
        (
            "/engine_threads/candidate",
            serde_json::json!(2),
            "Threads default differs",
        ),
        (
            "/candidate/identity",
            serde_json::json!({"kind":"command", "program":"unused", "args":[], "protocol":"usi", "working_directory":"/nonexistent-recorded-directory"}),
            "working directory differs",
        ),
    ] {
        let mut manifest = original.clone();
        *manifest.pointer_mut(pointer).unwrap() = replacement;
        write_json(&dir.join("manifest.json"), &manifest);
        let before = run_files(&dir);
        let output = resume_run(&dir, &["--target-pairs", "2"]);
        assert!(!output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(message),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(run_files(&dir), before, "{pointer}");
    }
}

#[test]
fn resume_rejects_recorded_commit_digest_mismatch_before_engine_start() {
    let repository = run_directory();
    let clone = Command::new("git")
        .args(["clone", "--shared", "--no-checkout"])
        .arg(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .arg(&repository)
        .output()
        .unwrap();
    assert!(
        clone.status.success(),
        "{}",
        String::from_utf8_lossy(&clone.stderr)
    );
    let revision = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(&repository)
        .output()
        .unwrap();
    assert!(revision.status.success());
    let hash = String::from_utf8(revision.stdout)
        .unwrap()
        .trim()
        .to_owned();
    let cache = repository.join("target/match-cache").join(&hash);
    std::fs::create_dir_all(&cache).unwrap();
    // 解決器が検証するキャッシュの署名は正しく、manifestの署名だけを変える。
    let binary = cache.join(format!("minase{}", std::env::consts::EXE_SUFFIX));
    std::fs::write(&binary, b"must never be executed").unwrap();
    let digest = minase::harness::sha256_file(&binary).unwrap();
    std::fs::write(binary.with_extension("sha256"), digest).unwrap();
    let dir = repository.join("run");
    resume_fixture(&dir, serde_json::json!({"kind":"elo"}), 1, 1);
    let mut manifest = json_file(&dir.join("manifest.json"));
    // macOSの一時ディレクトリは別名を含み得るが、子プロセスのcurrent_dirは実体を返す。
    #[cfg(unix)]
    let working_directory = std::fs::canonicalize(&repository).unwrap();
    #[cfg(not(unix))]
    let working_directory = &*repository;
    manifest["candidate"]["identity"] = serde_json::json!({
        "kind": "commit", "hash": hash, "sha256": "0".repeat(64), "args": [],
        "working_directory": working_directory
    });
    write_json(&dir.join("manifest.json"), &manifest);
    let before = std::fs::read(dir.join("invocations.json")).unwrap();
    let output = run_cli("match", |command| {
        command
            .args(["run", "--resume"])
            .arg(&dir)
            .args(["--target-pairs", "2"])
            .current_dir(&repository)
    })
    .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("engine identity does not match"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(std::fs::read(dir.join("invocations.json")).unwrap(), before);
}

/// コミットの追加引数は規則の後に渡し、記録して再開時にも復元する。
#[cfg(unix)]
#[test]
fn commit_startup_arguments_are_forwarded_recorded_and_restored() {
    use std::os::unix::fs::PermissionsExt;
    let repository = run_directory();
    let clone = Command::new("git")
        .args(["clone", "--shared", "--no-checkout"])
        .arg(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .arg(&repository)
        .output()
        .unwrap();
    assert!(
        clone.status.success(),
        "{}",
        String::from_utf8_lossy(&clone.stderr)
    );
    let revision = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(&repository)
        .output()
        .unwrap();
    assert!(revision.status.success());
    let hash = String::from_utf8(revision.stdout)
        .unwrap()
        .trim()
        .to_owned();
    let cache = repository.join("target/match-cache").join(&hash);
    std::fs::create_dir_all(&cache).unwrap();
    let binary = cache.join("minase");
    std::fs::write(&binary, r#"#!/bin/sh
printf '%s\n' "$*" >> "$MINASE_TEST_ARGS_LOG"
test "$1" = '--protocol' && test "$2" = 'usi' || exit 21
shift 2
case "$*" in
    '--search mcts'|'--search alphabeta') ;;
    *) exit 22 ;;
esac
while IFS= read -r line; do
    case "$line" in
        usi) printf 'option name Threads type spin default 1 min 1 max 1\noption name USI_Hash type spin default 256 min 1 max 65536\nusiok\n' ;;
        isready) echo readyok ;;
        go*) echo 'bestmove resign' ;;
        quit) exit 0 ;;
    esac
done
"#).unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(
        binary.with_extension("sha256"),
        minase::harness::sha256_file(&binary).unwrap(),
    )
    .unwrap();
    let log = repository.join("startup.log");
    let dir = repository.join("run");
    let output = run_cli("match", |command| {
        command
            .args(["run", "--rules", "JCSA", "--run-dir"])
            .arg(&dir)
            .args([
                "--candidate",
                "commit:HEAD",
                "--baseline",
                "commit:HEAD",
                "--candidate-args",
                "--search   mcts",
                "--baseline-args",
                "--search alphabeta",
                "--each",
                "nodes=1",
                "--concurrency",
                "1",
                "--response-timeout",
                "5",
                "--max-ply",
                "100",
                "--seed",
                "20260811",
                "elo",
                "--pairs",
                "1",
            ])
            .env("MINASE_TEST_ARGS_LOG", &log)
            .current_dir(&repository)
    })
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let manifest = json_file(&dir.join("manifest.json"));
    assert_eq!(
        manifest["candidate"]["identity"]["args"],
        serde_json::json!(["--search", "mcts"])
    );
    assert_eq!(
        manifest["baseline"]["identity"]["args"],
        serde_json::json!(["--search", "alphabeta"])
    );
    for side in ["candidate", "baseline"] {
        assert_eq!(
            manifest[side]["identity"]["working_directory"],
            serde_json::json!(std::fs::canonicalize(&repository).unwrap())
        );
    }
    let history = std::fs::read(dir.join("invocations.json")).unwrap();
    let other_directory = repository.join("elsewhere");
    std::fs::create_dir(&other_directory).unwrap();
    std::fs::write(&log, "").unwrap();
    let output = run_cli("match", |command| {
        command
            .args(["run", "--resume"])
            .arg(&dir)
            .args(["--target-pairs", "2"])
            .env("MINASE_TEST_ARGS_LOG", &log)
            .current_dir(&other_directory)
    })
    .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("engine working directory differs"));
    assert_eq!(
        std::fs::read(dir.join("invocations.json")).unwrap(),
        history
    );
    assert_eq!(json_file(&dir.join("manifest.json")), manifest);
    assert!(std::fs::read_to_string(&log).unwrap().is_empty());
    std::fs::write(&log, "").unwrap();
    let output = run_cli("match", |command| {
        command
            .args(["run", "--resume"])
            .arg(&dir)
            .args(["--target-pairs", "2"])
            .env("MINASE_TEST_ARGS_LOG", &log)
            .current_dir(&repository)
    })
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(json_file(&dir.join("manifest.json")), manifest);
    let invocations = std::fs::read_to_string(log).unwrap();
    let candidate = "--protocol usi --search mcts";
    let baseline = "--protocol usi --search alphabeta";
    assert!(invocations.lines().any(|line| line == candidate));
    assert!(invocations.lines().any(|line| line == baseline));
    assert!(
        invocations
            .lines()
            .all(|line| line == candidate || line == baseline)
    );
}

#[cfg(unix)]
#[test]
fn resume_uses_recorded_hypotheses_and_restores_command_defaults() {
    let parent = run_directory();
    std::fs::create_dir(&parent).unwrap();
    let engine = parent.join("engine.sh");
    let log = |side: &str| parent.join(format!("{side}.log"));
    // 引数に空白を含む場合も、記録した配列の要素をそのまま渡す。
    std::fs::write(&engine, r#"
test "$2" = 'argument with spaces' || exit 1
hash=default
while IFS= read -r line; do
    case "$line" in
        usi) printf 'option name Threads type spin default 1 min 1 max 8\noption name USI_Hash type spin default 16 min 1 max 1024\nusiok\n' ;;
        'setoption name USI_Hash value '*)
            hash=${line##* }
            printf 'hash:%s\n' "$hash" >> "$1" ;;
        isready)
            printf 'ready:%s\n' "$hash" >> "$1"
            echo readyok ;;
        go*)
            printf 'go:%s\n' "$hash" >> "$1"
            echo 'bestmove resign' ;;
        quit) exit 0 ;;
    esac
done
"#).unwrap();
    let assert_hash = |side, sent, ready, searched| {
        let commands = std::fs::read_to_string(log(side)).unwrap();
        let values = |prefix: &str| {
            commands
                .lines()
                .filter_map(|line| line.strip_prefix(prefix))
                .collect::<Vec<_>>()
        };
        assert_eq!(values("hash:"), sent, "{side}: USI_Hash");
        assert_eq!(values("ready:"), ready, "{side}: isready");
        assert_eq!(values("go:"), searched, "{side}: go");
    };
    let dir = parent.join("run");
    resume_fixture(&dir, serde_json::json!({"kind":"elo"}), 1, 0);
    let mut manifest = json_file(&dir.join("manifest.json"));
    for side in ["candidate", "baseline"] {
        manifest[side]["identity"] = serde_json::json!({
            "kind":"command", "program":"/bin/sh", "args":[engine, log(side), "argument with spaces"],
            "protocol":"usi", "working_directory":std::env::current_dir().unwrap()
        });
        manifest["hash_mb"][side] = serde_json::json!(16);
    }
    manifest["mode"] =
        serde_json::json!({"kind":"gsprt", "h0_elo":-5.0, "h1_elo":5.0, "alpha":0.1, "beta":0.2});
    write_json(&dir.join("manifest.json"), &manifest);
    let output = resume_run(&dir, &[]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("pentanomial: [0, 0, 1, 0, 0]"));
    let llr: f64 = text
        .lines()
        .find_map(|line| line.strip_prefix("llr: "))
        .unwrap()
        .parse()
        .unwrap();
    assert!(llr.abs() < 1e-9);
    // 事前起動は保存容量を送り、既定値と一致すると判明した後の各局では省略する。
    for side in ["candidate", "baseline"] {
        assert_hash(side, &["16"][..], ["16", "default", "default"], ["default"]);
    }
    let before = std::fs::read(dir.join("invocations.json")).unwrap();
    assert!(resume_run(&dir, &[]).status.success());
    assert_eq!(std::fs::read(dir.join("invocations.json")).unwrap(), before);
    for side in ["candidate", "baseline"] {
        std::fs::write(log(side), b"").unwrap();
    }
    manifest["hash_mb"]["candidate"] = serde_json::json!(32);
    write_json(&dir.join("manifest.json"), &manifest);
    let output = resume_run(&dir, &["--target-pairs", "2"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_hash("candidate", &["32"; 3][..], ["32"; 3], ["32"]);
    assert_hash(
        "baseline",
        &["16"][..],
        ["16", "default", "default"],
        ["default"],
    );
}

/// 宣言を返し、各側が受け取ったコマンドを専用のログへ残すUSIエンジン。
#[cfg(unix)]
fn option_engine(parent: &std::path::Path) -> std::path::PathBuf {
    let engine = parent.join("engine.sh");
    std::fs::write(
        &engine,
        r#"
while IFS= read -r line; do
    printf '%s\n' "$line" >> "$1"
    case "$line" in
        usi) cat "$2"; echo usiok ;;
        isready) echo readyok ;;
        go*) echo 'bestmove resign' ;;
        quit) exit 0 ;;
    esac
done
"#,
    )
    .unwrap();
    std::fs::write(
        parent.join("declarations"),
        concat!(
            "option name Threads type spin default 1 min 1 max 8\n",
            "option name USI_Hash type spin default 16 min 1 max 1024\n",
            "option name NnBatchSize type spin default 256 min 1 max 1024\n",
            "option name NnBackend type combo default tensorrt var tensorrt var cuda var cpu\n",
            "option name Verify type check default false\n",
            "option name Output File type string default <empty>\n",
            "option name Label type string default <empty>\n",
            "option name Clear type button\n",
        ),
    )
    .unwrap();
    engine
}

// フェーズ3の設計: 追加オプションは各側の宣言で検査し、管理用設定の後、isreadyの前に送る。
#[cfg(unix)]
#[test]
fn usi_options_are_forwarded_recorded_and_restored_for_each_engine() {
    let parent = run_directory();
    std::fs::create_dir(&parent).unwrap();
    let engine = option_engine(&parent);
    let declarations = parent.join("declarations");
    let logs = [parent.join("candidate.log"), parent.join("baseline.log")];
    let spec = |log: &std::path::Path| {
        format!(
            "/bin/sh {} {} {}",
            engine.display(),
            log.display(),
            declarations.display()
        )
    };
    let dir = parent.join("run");
    let output = run_cli("match", |command| {
        command
            .args(["run", "--rules", "JCSA", "--run-dir"])
            .arg(&dir)
            .args([
                "--candidate",
                &spec(&logs[0]),
                "--baseline",
                &spec(&logs[1]),
            ])
            .args([
                "--candidate-option",
                "NnBatchSize=64",
                "--candidate-option",
                "NnBackend=cuda",
                "--candidate-option",
                "Verify=true",
                "--candidate-option",
                "Output File= candidate=a b ",
                "--baseline-option",
                "NnBatchSize=256",
                "--baseline-option",
                "NnBackend=cpu",
                "--baseline-option",
                "Verify=false",
                "--baseline-option",
                "Label=",
                "--candidate-hash",
                "32",
                "--baseline-hash",
                "64",
                "--each",
                "depth=4",
                "--candidate-limit",
                "depth=2",
                "--baseline-limit",
                "depth=1",
                "--seed",
                "42",
                "--max-ply",
                "100",
                "--concurrency",
                "1",
                "--response-timeout",
                "5",
                "elo",
                "--pairs",
                "1",
            ])
    })
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let manifest = json_file(&dir.join("manifest.json"));
    for (side, depth) in [("candidate", 2), ("baseline", 1)] {
        assert_eq!(
            manifest[side]["limit"],
            serde_json::json!({"kind": "fixed", "depth": depth, "nodes": null}),
            "{side}"
        );
    }
    assert_eq!(
        manifest["candidate"]["options"],
        serde_json::json!([
            ["NnBatchSize", "64"],
            ["NnBackend", "cuda"],
            ["Verify", "true"],
            ["Output File", " candidate=a b "]
        ])
    );
    assert_eq!(
        manifest["baseline"]["options"],
        serde_json::json!([
            ["NnBatchSize", "256"],
            ["NnBackend", "cpu"],
            ["Verify", "false"],
            ["Label", ""]
        ])
    );
    let check_commands = || {
        for (log, expected) in logs.iter().zip([
            vec![
                "setoption name RuleSet value JCSA",
                "setoption name USI_Hash value 32",
                "setoption name ResignValue value 99999",
                "setoption name NnBatchSize value 64",
                "setoption name NnBackend value cuda",
                "setoption name Verify value true",
                "setoption name Output File value  candidate=a b ",
                "isready",
            ],
            vec![
                "setoption name RuleSet value JCSA",
                "setoption name USI_Hash value 64",
                "setoption name ResignValue value 99999",
                "setoption name NnBatchSize value 256",
                "setoption name NnBackend value cpu",
                "setoption name Verify value false",
                "setoption name Label value ",
                "isready",
            ],
        ]) {
            let text = std::fs::read_to_string(log).unwrap();
            // usinewgameは数えない。先手が直ちに投了すると、後手は読む前に止められる。
            let commands: Vec<_> = text
                .lines()
                .filter(|line| line.starts_with("setoption ") || *line == "isready")
                .collect();
            assert_eq!(commands, expected.repeat(3), "{}", log.display());
        }
    };
    check_commands();
    // 保存した列は再検査しない。資源の既定値だけを返すエンジンでも同じ列を復元する。
    std::fs::write(
        &declarations,
        concat!(
            "option name Threads type spin default 1 min 1 max 8\n",
            "option name USI_Hash type spin default 16 min 1 max 1024\n",
        ),
    )
    .unwrap();
    for log in &logs {
        std::fs::write(log, "").unwrap();
    }
    let output = resume_run(&dir, &["--target-pairs", "2"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    check_commands();
    assert_eq!(json_file(&dir.join("manifest.json")), manifest);
    assert!(dir.join("pairs/00000000000000000002.json").is_file());
}

// 各側の宣言を照合し、初期化や実行ディレクトリ作成の前に失敗を返す。
#[cfg(unix)]
#[test]
fn usi_option_probe_rejects_invalid_requests_before_initialization() {
    let parent = run_directory();
    std::fs::create_dir(&parent).unwrap();
    let engine = option_engine(&parent);
    let log = parent.join("commands.log");
    let spec = format!(
        "/bin/sh {} {} {}",
        engine.display(),
        log.display(),
        parent.join("declarations").display()
    );
    for (side, option, message) in [
        ("candidate", "Unknown=1", "not declared"),
        ("baseline", "NnBatchSize=1025", "must be in"),
    ] {
        let dir = parent.join("run");
        std::fs::write(&log, "").unwrap();
        let output = run_cli("match", |command| {
            command
                .args(["run", "--rules", "JCSA", "--run-dir"])
                .arg(&dir)
                .args([
                    &format!("--{side}"),
                    &spec,
                    &format!("--{side}-option"),
                    option,
                ])
                .args([
                    "--concurrency",
                    "1",
                    "--response-timeout",
                    "5",
                    "elo",
                    "--pairs",
                    "1",
                ])
        })
        .unwrap();
        assert!(!output.status.success(), "{side}: {option}");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(
            error.contains(&format!("{side} engine")) && error.contains(message),
            "{error}"
        );
        assert!(!dir.exists());
        let commands = std::fs::read_to_string(&log).unwrap();
        assert!(commands.lines().any(|line| line == "usi"));
        assert!(!commands.contains("setoption"));
    }
}

#[test]
fn additional_options_reject_random_before_engine_start() {
    let dir = run_directory();
    let output = run_cli("match", |command| {
        command
            .args(["run", "--rules", "JCSA", "--run-dir"])
            .arg(&dir)
            .args([
                "--candidate",
                "random",
                "--candidate-option",
                "NnBatchSize=64",
                "--concurrency",
                "1",
                "elo",
                "--pairs",
                "1",
            ])
    })
    .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("random engine"));
    assert!(!dir.exists());
}

fn old_manifest_fixture() -> Directory {
    let dir = run_directory();
    resume_fixture(&dir, serde_json::json!({"kind": "elo"}), 1, 1);
    let path = dir.join("manifest.json");
    let mut manifest = json_file(&path);
    manifest["format_version"] = serde_json::json!(7);
    manifest["candidate"]
        .as_object_mut()
        .unwrap()
        .remove("options");
    write_json(&path, &manifest);
    dir
}

fn run_files(dir: &Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let files = |root: &Path| {
        std::fs::read_dir(root)
            .unwrap()
            .map(|entry| entry.unwrap().path())
    };
    let pairs = dir.join("pairs");
    files(dir)
        .filter(|path| path != &pairs)
        .chain(files(&pairs))
        .map(|path| {
            let bytes = std::fs::read(&path).unwrap();
            (path, bytes)
        })
        .collect()
}

#[test]
fn resume_cli_rejects_invalid_manifest_without_writes() {
    let dir = old_manifest_fixture();
    let before = run_files(&dir);
    let output = resume_run(&dir, &[]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(
        error.contains("unsupported manifest format version 7"),
        "{error}"
    );
    assert_eq!(run_files(&dir), before);
}

#[test]
fn report_cli_rejects_invalid_manifest_without_writes() {
    let dir = old_manifest_fixture();
    let before = run_files(&dir);
    let output = run_cli("match", |command| {
        command.args(["report", "--run-dir"]).arg(&dir)
    })
    .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(
        error.contains("requires format version") && error.contains("found 7"),
        "{error}"
    );
    assert_eq!(run_files(&dir), before);
}
