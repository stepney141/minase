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
fn invalid_input_has_the_specific_cause_and_line_number() {
    let dir = Directory::new();
    for (field, value) in [
        ("initialSfen", Value::Null),
        ("initialSfen", json!("startpos")),
        ("status", json!("draw")),
        ("winner", Value::Null),
        ("winner", json!("other")),
        ("id", json!("valid")),
        ("id", json!("")),
        ("id", json!("with space")),
    ] {
        let mut invalid: Value = serde_json::from_str(VALID).unwrap();
        invalid["id"] = json!("invalid");
        if field == "winner" && value.is_null() {
            invalid.as_object_mut().unwrap().remove(field);
        } else {
            invalid[field] = value;
        }
        let args = dir.arguments(&format!("{VALID}\n{invalid}\n"));
        let error = run(args).unwrap_err();
        let cause = error.get_ref().unwrap();
        let contract = cause.downcast_ref::<ContractError>();
        let correct = match field {
            "initialSfen" => matches!(contract, Some(ContractError::InitialSfen { line: 2 })),
            "status" => matches!(contract, Some(ContractError::Status { line: 2 })),
            "winner" => matches!(contract, Some(ContractError::Winner { line: 2 })),
            "id" if invalid["id"] == "valid" => {
                matches!(contract, Some(ContractError::DuplicateId { line: 2, id }) if id == "valid")
            }
            "id" => matches!(
                cause.downcast_ref::<ImportError>(),
                Some(ImportError::InvalidId { line: 2 })
            ),
            _ => unreachable!(),
        };
        assert!(correct, "{invalid}: {error:?}");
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
