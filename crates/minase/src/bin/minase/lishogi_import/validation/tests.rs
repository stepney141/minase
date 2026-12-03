use super::*;
use clap::{Parser, error::ErrorKind};
use minase::training::records::Reader;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};

struct Directory(PathBuf);

impl Directory {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "minase-validation-contract-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn arguments(&self, input: &str) -> Arguments {
        let path = self.0.join("input.ndjson");
        fs::write(&path, input).unwrap();
        Arguments {
            input: path,
            output: self.0.join("games.mnsd"),
            report: self.0.join("report.json"),
            seed: NonZeroU64::MIN,
            allow_dirty: true,
        }
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

// A game may be resigned without a move, regardless of the winner's color.
const VALID: &str = r#"{"id":"valid","moves":"","status":"resign","winner":"gote"}"#;

#[test]
fn input_contract_reports_the_specific_field_and_line() {
    for (field, value) in [
        ("initialSfen", Some(Value::Null)),
        ("initialSfen", Some(json!("startpos"))),
        ("status", Some(json!("draw"))),
        ("status", None),
        ("winner", None),
        ("winner", Some(Value::Null)),
        ("winner", Some(json!("other"))),
    ] {
        let mut invalid: Value = serde_json::from_str(VALID).unwrap();
        if let Some(value) = value {
            invalid[field] = value;
        } else {
            invalid.as_object_mut().unwrap().remove(field);
        }
        let input = input::parse_line(Ok(invalid.to_string()), 7).unwrap();
        let error = recorded_result(&input, 7).unwrap_err();
        let cause = error
            .get_ref()
            .unwrap()
            .downcast_ref::<ContractError>()
            .unwrap();
        assert!(
            matches!(
                (field, cause),
                ("initialSfen", ContractError::InitialSfen { line: 7 })
                    | ("status", ContractError::Status { line: 7 })
                    | ("winner", ContractError::Winner { line: 7 })
            ),
            "{invalid}: {cause:?}"
        );
    }
    for id in ["", "with space"] {
        let row = json!({"id": id, "moves": "", "status": "resign", "winner": "gote"});
        let error = input::parse_line(Ok(row.to_string()), 7).err().unwrap();
        assert!(matches!(
            error.get_ref().unwrap().downcast_ref::<ImportError>(),
            Some(ImportError::InvalidId { line: 7 })
        ));
    }
}

#[test]
fn duplicate_id_in_two_rows_reports_the_second_line() {
    let dir = Directory::new();
    let args = dir.arguments(&format!("{VALID}\n{VALID}\n"));
    let error = run(args).unwrap_err();
    assert!(matches!(
        error.get_ref().unwrap().downcast_ref::<ContractError>(),
        Some(ContractError::DuplicateId { line: 2, id }) if id == "valid"
    ));
}

#[test]
fn replayed_result_matches_winner_reason_and_resignation() {
    use minase_core::Color::{Black, White};
    let royal = GameResult::Win {
        winner: Black,
        reason: WinReason::RoyalCapture,
    };
    let other_winner = GameResult::Win {
        winner: White,
        reason: WinReason::RoyalCapture,
    };
    let bare = GameResult::Win {
        winner: Black,
        reason: WinReason::BareKing,
    };
    let resign = GameResult::Win {
        winner: White,
        reason: WinReason::Resignation,
    };
    for (actual, recorded, accept) in [
        (Some(royal), royal, true),
        (Some(bare), bare, true),
        (None, resign, true),
        (Some(royal), other_winner, false),
        (Some(royal), bare, false),
        (None, royal, false),
        (Some(royal), resign, false),
    ] {
        let result = validate_replayed_result(actual, recorded);
        let matches_expected = if accept {
            result.is_ok()
        } else {
            matches!(result, Err(ReplayExclusion::ResultMismatch))
        };
        assert!(
            matches_expected,
            "replayed {actual:?}, recorded {recorded:?}"
        );
    }
}

#[test]
fn failed_report_creation_removes_the_new_mnsd() {
    let dir = Directory::new();
    let mut args = dir.arguments(VALID);
    let path = args.output.clone();
    args.report = path.clone();
    let error = run(args).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert!(!path.exists());
}

#[test]
fn seed_is_required_and_must_be_a_nonzero_u64() {
    let dir = Directory::new();
    let args = dir.arguments(VALID);
    let base = [
        "minase",
        "data",
        "lishogi",
        "validation",
        "--input",
        args.input.to_str().unwrap(),
        "--output",
        args.output.to_str().unwrap(),
        "--report",
        args.report.to_str().unwrap(),
        "--allow-dirty",
    ];
    for (seed, expected) in [
        (None, ErrorKind::MissingRequiredArgument),
        (Some("0"), ErrorKind::ValueValidation),
        (Some("18446744073709551616"), ErrorKind::ValueValidation),
    ] {
        let suffix = seed.into_iter().flat_map(|seed| ["--seed", seed]);
        let error = crate::Arguments::try_parse_from(base.into_iter().chain(suffix))
            .err()
            .unwrap();
        assert_eq!(error.kind(), expected, "{seed:?}: {error}");
        assert!(error.to_string().contains("--seed"), "{error}");
    }
    let parsed = crate::Arguments::try_parse_from(base.into_iter().chain(["--seed", "1"])).unwrap();
    let Some(crate::Command::Data(crate::DataCommand::Lishogi(outer))) = parsed.command else {
        panic!("expected lishogi command")
    };
    let super::super::cli::Operation::Validation(args) = outer.command else {
        panic!("expected validation command")
    };
    assert_eq!(args.seed.get(), 1);
    let path = args.output.clone();
    run(args).unwrap();
    let reader = Reader::new(File::open(path).unwrap()).unwrap();
    assert_eq!(reader.header().seed(), 1);
}
