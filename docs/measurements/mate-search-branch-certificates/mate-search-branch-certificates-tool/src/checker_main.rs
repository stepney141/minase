use std::env;
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::process::ExitCode;

use mate_search_branch_certificates_tool::{
    certificate::{FormatError, Manifest, Problem},
    checker::{self, CheckRequest, CheckResponse, Error, Session},
    elapsed, now,
    resources::process_kib,
};
use serde::Serialize;
use serde_json::json;

const USAGE: &str = "branch-certificate-checker verify|serve DIR\n\
    Diagnostics (do not certify minimality): verify-branches-only|serve-branches-only DIR";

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
                send(out, &response(diagnostic, None)?)?;
                for line in input.lines() {
                    let result = serde_json::from_str::<CheckRequest>(&line?)
                        .map_err(|error| error.to_string())
                        .and_then(|request| session.verify_temporary(dir, request.number).map_err(|error| error.to_string()));
                    send(out, &response(diagnostic, result.err())?)?;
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

fn response(diagnostic: bool, error: Option<String>) -> io::Result<CheckResponse> {
    Ok(CheckResponse { ok: error.is_none(), diagnostic, error,
        vm_hwm_kib: process_kib(&std::fs::read_to_string("/proc/self/status")?, "VmHWM:")? })
}

fn send(out: &mut impl Write, value: &impl Serialize) -> io::Result<()> {
    serde_json::to_writer(&mut *out, value)?;
    writeln!(out)?;
    out.flush()
}
