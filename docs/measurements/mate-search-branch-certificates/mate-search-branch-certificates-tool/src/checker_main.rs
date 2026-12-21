use std::env;
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::process::ExitCode;

use mate_search_branch_certificates_tool::{
    certificate::{FormatError, Manifest, Problem},
    checker::{self, CheckRequest, CheckResponse, Error, ProbeRequest, Session},
    elapsed, now,
    resources::process_kib,
    verify::WitnessRule,
};
use serde::Serialize;
use serde_json::json;

const USAGE: &str = "branch-certificate-checker verify|serve DIR\n\
    Diagnostics (do not certify minimality): verify-branches-only|serve-branches-only DIR\n\
    Comparison: count-exits DIR [--witness-rule ply|line-reach]; probe DIR TEMPORARY_CERTIFICATE (request JSON on stdin)";

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let diagnostic = args.first().and_then(|arg| arg.to_str()).is_some_and(|arg| arg.ends_with("-branches-only"));
    let mut out = io::stdout().lock();
    match run(&args, &mut out) {
        Ok(code) => code,
        Err(error) => {
            let code = error.downcast_ref::<Error>().map_or_else(
                || match error.downcast_ref::<FormatError>() {
                    Some(FormatError::Digest(_)) => "sha256_mismatch",
                    Some(_) => "certificate_format",
                    None => "checker_error",
                },
                Error::code,
            );
            if let Err(write_error) = send(&mut out, &json!({ "ok": false, "complete": false, "diagnostic": diagnostic, "error_code": code, "error": error.to_string() })) {
                eprintln!("{error}; writing checker response: {write_error}");
            }
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[std::ffi::OsString], out: &mut impl Write) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let input = io::stdin().lock();
    match args {
        [command, path] if command == "inspect-upper" => {
            let problem: Problem = serde_json::from_reader(input)?;
            send(out, &checker::inspect(&problem, Some(Path::new(path)))?)?;
        }
        [command] if command == "inspect-branches-only" => {
            let problem: Problem = serde_json::from_reader(input)?;
            send(out, &checker::inspect(&problem, None)?)?;
        }
        [command, dir, candidate] if command == "probe" => {
            let dir = Path::new(dir);
            let request: ProbeRequest = serde_json::from_reader(input)?;
            let manifest = Manifest::read(dir)?;
            let (mut session, _) = checker::start_probe(dir, &manifest, request, |_, _, _| Ok(()))?;
            let error = session.verify_trial(Path::new(candidate), request.branch).err().map(|error| error.to_string());
            let response = response(manifest.upper.is_none(), session.witness_rule(), error)?;
            send(out, &response)?;
            return Ok(if response.ok { ExitCode::SUCCESS } else { ExitCode::FAILURE });
        }
        [command, dir, options @ ..] if command == "count-exits" => {
            let rule = match options {
                [] => WitnessRule::OFFICIAL,
                [flag, value] if flag == "--witness-rule" => value.to_str().ok_or(USAGE)?.parse()?,
                _ => return Err(USAGE.into()),
            };
            let dir = Path::new(dir);
            let manifest = Manifest::read(dir)?;
            let rows = checker::count_exits(dir, &manifest, rule)?;
            writeln!(out, "ply,ply_exits,line_reach_exits,added_exits")?;
            let mut totals = [0_u128; 3];
            for (&ply, [old, new, added]) in rows.plies.iter().zip(rows.counts) {
                writeln!(out, "{ply},{old},{new},{added}")?;
                totals[0] += old as u128;
                totals[1] += new as u128;
                totals[2] += added as u128;
            }
            let [old, new, added] = totals;
            send(out, &json!({
                "plies": rows.plies.len(),
                "certificates": manifest.certificates.len(),
                "diagnostic": manifest.upper.is_none(),
                "ply_exits": old,
                "line_reach_exits": new,
                "added_exits": added,
            }))?;
        }
        [command, dir] => {
            let (serve, diagnostic) = match command.to_str() {
                Some("verify") => (false, false),
                Some("serve") => (true, false),
                Some("verify-branches-only") => (false, true),
                Some("serve-branches-only") => (true, true),
                _ => return Err(USAGE.into()),
            };
            let start = now();
            let dir = Path::new(dir);
            let manifest = Manifest::read(dir)?;
            let mut session = Session::start(dir, &manifest, diagnostic)?;
            session.replay(dir, &manifest, |_, _, _| Ok(()))?;
            drop(manifest);
            if serve {
                let rule = session.witness_rule();
                send(out, &response(diagnostic, rule, None)?)?;
                for line in input.lines() {
                    let result = serde_json::from_str::<CheckRequest>(&line?)
                        .map_err(|error| error.to_string())
                        .and_then(|request| session.verify_temporary(dir, request.number).map_err(|error| error.to_string()));
                    send(out, &response(diagnostic, rule, result.err())?)?;
                }
            } else {
                let summary = session.summary(elapsed(start));
                send(out, &summary)?;
                return Ok(if summary.ok { ExitCode::SUCCESS } else { ExitCode::from(2) });
            }
        }
        _ => return Err(USAGE.into()),
    }
    Ok(ExitCode::SUCCESS)
}

fn response(diagnostic: bool, witness_rule: WitnessRule, error: Option<String>) -> io::Result<CheckResponse> {
    Ok(CheckResponse { ok: error.is_none(), diagnostic, witness_rule, error,
        vm_hwm_kib: process_kib(&std::fs::read_to_string("/proc/self/status")?, "VmHWM:")? })
}

fn send(out: &mut impl Write, value: &impl Serialize) -> io::Result<()> {
    serde_json::to_writer(&mut *out, value)?;
    writeln!(out)?;
    out.flush()
}
