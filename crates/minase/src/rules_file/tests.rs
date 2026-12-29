use super::{RulesFileErrorKind, parse, read};
use crate::diagnostics::test_support::TempDir;
use minase_core::{Rules, rules::RuleSetParseError};
use std::{fs, io, path::Path};

#[test]
fn article_33_parse_joins_effective_lines_in_order() {
    let path = Path::new("rules.txt");
    let text = "\t # 対局の規則 + 注記\r\n\r\n \t LiShOgI \t# 土台 # 注記\r\n \t\r\n\tno-kirin-promotion-recapture  \r\n exhaustion:none\t# 駒枯れ + 注記";
    let joined = "LiShOgI+no-kirin-promotion-recapture+exhaustion:none";
    let canonical = "lion-counter:unconditional-non-lion+promotion:standard+lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:none+royal-capture-only";

    for text in [text.to_owned(), format!("{text}\r\n")] {
        let (source, rules) = parse(path, &text).unwrap();
        assert_eq!(source, joined);
        assert_eq!(rules.to_string(), canonical);
    }
}

#[test]
fn article_33_parse_keeps_the_spelling_of_a_single_preset() {
    let (source, rules) = parse(Path::new("rules.txt"), "\tjCsA # 標準\n").unwrap();
    assert_eq!(source, "jCsA");
    assert_eq!(rules, Rules::JCSA);
}

#[test]
fn parse_rejects_files_without_an_effective_line() {
    let path = Path::new("rules.txt");
    for text in ["", "# コメント\n\n \t\r\n\t# 末尾"] {
        let error = parse(path, text).unwrap_err();
        assert_eq!(error.path, path);
        assert!(matches!(error.kind, RulesFileErrorKind::Empty), "{error:?}");
        assert_eq!(
            error.to_string(),
            format!("rules file {path:?} has no rule options")
        );
    }
}

#[test]
fn parse_rejects_first_line_with_plus_before_invoking_the_rules_parser() {
    let path = Path::new("rules.txt");
    for (text, expected) in [
        (
            "\tJCSA+exhaustion:none \t# not one element\n",
            "JCSA+exhaustion:none",
        ),
        ("made-up\n+JCSA\nlishogi+exhaustion:none\n", "+JCSA"),
    ] {
        let error = parse(path, text).unwrap_err();
        assert_eq!(error.path, path);
        let RulesFileErrorKind::Parse(error) = error.kind else {
            panic!("expected a rule parse error, got {error:?}");
        };
        assert_eq!(
            error,
            RuleSetParseError::UnknownOption {
                input: expected.to_owned()
            }
        );
    }
}

#[test]
fn parse_does_not_trim_inner_space_or_other_edge_whitespace() {
    let path = Path::new("rules.txt");
    for (text, expected) in [
        ("JCSA\n exhaustion: none\t# comment", "exhaustion: none"),
        ("\u{a0}JCSA", "\u{a0}JCSA"),
        ("JCSA\r", "JCSA\r"),
    ] {
        let error = parse(path, text).unwrap_err();
        let RulesFileErrorKind::Parse(error) = error.kind else {
            panic!("expected a rule parse error, got {error:?}");
        };
        assert_eq!(
            error,
            RuleSetParseError::UnknownOption {
                input: expected.to_owned()
            }
        );
    }
}

#[test]
fn parse_rejects_and_displays_a_leading_bom() {
    let path = Path::new("rules.txt");
    let error = parse(path, "\u{feff}JCSA\n").unwrap_err();
    assert_eq!(
        error.to_string(),
        format!("invalid rules file {path:?}: unknown rule option: \"\\u{{feff}}JCSA\"")
    );
    let RulesFileErrorKind::Parse(error) = error.kind else {
        panic!("expected a rule parse error, got {error:?}");
    };
    assert_eq!(
        error,
        RuleSetParseError::UnknownOption {
            input: "\u{feff}JCSA".to_owned()
        }
    );
}

#[test]
fn read_reports_io_errors_for_a_missing_path_and_a_directory() {
    let directory = TempDir::new();
    let missing = directory.path().join("missing.txt");
    let error = read(&missing).unwrap_err();
    assert_eq!(error.path, missing);
    let RulesFileErrorKind::Io(cause) = &error.kind else {
        panic!("expected an I/O error, got {error:?}");
    };
    assert_eq!(cause.kind(), io::ErrorKind::NotFound);
    assert_eq!(
        error.to_string(),
        format!("could not read rules file {missing:?}: {cause}")
    );

    let error = read(directory.path()).unwrap_err();
    assert_eq!(error.path, directory.path());
    assert!(matches!(error.kind, RulesFileErrorKind::Io(_)), "{error:?}");
}

#[test]
fn read_rejects_invalid_utf8_even_in_comments() {
    let directory = TempDir::new();
    let path = directory.path().join("rules.txt");
    fs::write(&path, b"JCSA\n#\xff").unwrap();
    let error = read(&path).unwrap_err();
    assert_eq!(error.path, path);
    let RulesFileErrorKind::Utf8(cause) = &error.kind else {
        panic!("expected a UTF-8 error, got {error:?}");
    };
    assert_eq!(
        error.to_string(),
        format!("could not read rules file {path:?}: {cause}")
    );
}

#[test]
fn read_accepts_65536_bytes_and_rejects_one_more_byte() {
    let directory = TempDir::new();
    let path = directory.path().join("rules.txt");
    let mut bytes = b"JCSA\n#".to_vec();
    bytes.resize(65_536, b'x');
    fs::write(&path, &bytes).unwrap();
    assert_eq!(read(&path).unwrap(), ("JCSA".to_owned(), Rules::JCSA));

    bytes.push(b'x');
    fs::write(&path, bytes).unwrap();
    let error = read(&path).unwrap_err();
    assert_eq!(error.path, path);
    assert!(
        matches!(error.kind, RulesFileErrorKind::TooLarge),
        "{error:?}"
    );
    assert_eq!(
        error.to_string(),
        format!("rules file {path:?} exceeds 65536 bytes")
    );
}

#[test]
fn read_rejects_oversize_before_checking_utf8() {
    let directory = TempDir::new();
    let path = directory.path().join("rules.txt");
    let mut bytes = b"JCSA\n#\xff".to_vec();
    bytes.resize(65_538, b'x');
    fs::write(&path, bytes).unwrap();
    let error = read(&path).unwrap_err();
    assert_eq!(error.path, path);
    assert!(
        matches!(error.kind, RulesFileErrorKind::TooLarge),
        "{error:?}"
    );
}
