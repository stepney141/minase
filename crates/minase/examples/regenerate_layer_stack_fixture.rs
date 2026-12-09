//! Regenerates the fixed LayerStack test fixture. This generator is not distributed.
//!
//! Run `cargo run -p minase --example regenerate_layer_stack_fixture -- <new file>`.

use minase::eval::nnue::test_util::write_layer_stack_fixture;
use std::{env, path::Path, process::ExitCode};

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let (Some(path), None) = (args.next(), args.next()) else {
        eprintln!(
            "Usage: cargo run -p minase --example regenerate_layer_stack_fixture -- <new file>"
        );
        return ExitCode::from(2);
    };
    let path = Path::new(&path);

    match write_layer_stack_fixture(path) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{}: {err}", path.display());
            ExitCode::FAILURE
        }
    }
}
