use super::*;
use crate::spsa_runner::tests::{APPLY_TABLE, settings};

#[test]
fn table_requires_exactly_one_complete_invocation() {
    for (text, count) in [
        ("// no invocation\n".to_owned(), 0),
        (format!("{APPLY_TABLE}{APPLY_TABLE}"), 2),
    ] {
        assert!(
            matches!(parse_table(&text), Err(ApplyError::InvocationCount(actual)) if actual == count)
        );
    }
    assert!(matches!(
        parse_table("parameters! {\nX(x): 250, 100, 400;\n"),
        Err(ApplyError::MissingEnd)
    ));
    let entries = parse_table(APPLY_TABLE).unwrap();
    assert_eq!(
        entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
        ["X", "Y", "Z"]
    );
}

#[test]
fn table_rejects_duplicate_parameter_names() {
    let text = APPLY_TABLE.replace("Y(y):", "X(y):");
    assert!(matches!(parse_table(&text), Err(ApplyError::DuplicateParameter(name)) if name == "X"));
}

#[test]
fn invalid_table_lines_report_their_line_and_text() {
    for (declaration, invalid_line) in [
        ("/* X(x): 250, 100, 400; */", "/* X(x): 250, 100, 400; */"),
        ("X(x): 250,\r\n100, 400;", "X(x): 250,"),
        ("X(x): 250_0, 100, 400;", "X(x): 250_0, 100, 400;"),
        ("X(x): 0xfa, 100, 400;", "X(x): 0xfa, 100, 400;"),
        ("X(x): 2147483648, 100, 400;", "X(x): 2147483648, 100, 400;"),
        ("X(x): 250 , 100, 400;", "X(x): 250 , 100, 400;"),
        (
            "X(x): 250, 100, 400; // comment",
            "X(x): 250, 100, 400; // comment",
        ),
        ("🦀(x): 250, 100, 400;", "🦀(x): 250, 100, 400;"),
    ] {
        let text = format!("// before\r\nparameters! {{\r\n{declaration}\r\n}}\r\n");
        let error = parse_table(&text).unwrap_err();
        assert!(
            matches!(&error, ApplyError::InvalidLine { line: 3, text } if text == invalid_line),
            "{error:?}"
        );
    }
}

#[test]
fn table_bounds_may_equal_or_contain_session_bounds() {
    let settings = settings(1, 1, 1);
    for (lower, upper, covered) in [
        (100, 400, true),
        (0, 500, true),
        (101, 400, false),
        (100, 399, false),
    ] {
        let text = format!("parameters! {{\nX(x): 250, {lower}, {upper};\n}}\n");
        let entries = parse_table(&text).unwrap();
        let replacement = replacements(&entries, &settings, &[251.0]);
        if covered {
            assert_eq!(replacement.unwrap(), [("X".to_owned(), 251)]);
        } else {
            assert!(matches!(replacement, Err(ApplyError::RangeMismatch(name)) if name == "X"));
        }
    }
}

#[test]
fn table_start_matches_session_before_rounding() {
    for (session_start, table_default) in [(250.0, 251), (250.25, 250)] {
        let mut settings = settings(1, 1, 1);
        settings.parameters[0].start = session_start;
        let text = format!("parameters! {{\nX(x): {table_default}, 100, 400;\n}}\n");
        let entries = parse_table(&text).unwrap();
        assert!(matches!(
            replacements(&entries, &settings, &[250.0]),
            Err(ApplyError::StartMismatch { name, default, start })
                if name == "X" && default == table_default && start == session_start
        ));
    }
}

#[test]
fn every_session_parameter_must_be_declared_in_the_table() {
    let text = APPLY_TABLE.replace("X(x):", "Other(x):");
    let entries = parse_table(&text).unwrap();
    assert!(matches!(
        replacements(&entries, &settings(1, 1, 1), &[250.0]),
        Err(ApplyError::MissingParameter(name)) if name == "X"
    ));
}
