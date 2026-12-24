//! CLIの引数の組み合わせと外部データの制約は推定やファイル出力の前に検査する。

use super::*;
use crate::test_support::TempDir;
use clap::Parser;

#[derive(Parser)]
struct Command {
    #[command(flatten)]
    fit: Args,
}

fn arguments(extra: &[&str]) -> std::result::Result<Args, clap::Error> {
    let start = [
        "fit",
        "--base",
        "v.bin",
        "--seed",
        "1",
        "--output-dir",
        "new",
        "--data",
        "book-a",
        "book-b",
        "--tau",
        "80",
        "10",
    ];
    Command::try_parse_from(start.iter().chain(extra)).map(|c| c.fit)
}

#[test]
fn specify_one_source_of_dragon_horse_counts() {
    assert!(arguments(&[]).is_err());
    assert!(arguments(&["--horse-from-training", "--horse-counts", "freq"]).is_err());
    let a = arguments(&["--horse-from-training"]).unwrap();
    assert_eq!(a.data, [PathBuf::from("book-a"), PathBuf::from("book-b")]);
    assert_eq!(a.tau[0].spread, 80.);
    assert!(a.horse_from_training);
    assert_eq!(
        arguments(&["--horse-counts", "freq"])
            .unwrap()
            .horse_counts
            .unwrap(),
        PathBuf::from("freq")
    );
}

#[test]
fn regularization_has_finite_precision_and_no_duplicates() {
    for invalid in ["0", "-3", "NaN", "inf", "1e-300", "1e200"] {
        assert!(
            matches!(invalid.parse::<Tau>(), Err(Error::InvalidTau(_))),
            "{invalid}"
        );
    }
    let tau = "2".parse::<Tau>().unwrap();
    assert_eq!(tau.precision, 0.25);
    for invalid in ["-3", "abc"] {
        assert_eq!(
            arguments(&[invalid, "--horse-from-training"])
                .err()
                .unwrap()
                .kind(),
            clap::error::ErrorKind::ValueValidation,
            "{invalid}"
        );
    }

    let d = TempDir::new();
    for (values, duplicate) in [(&["2", "2"][..], 2.0), (&["80", "10", "80.0"], 80.0)] {
        let mut args = arguments(&["--horse-from-training"]).unwrap();
        args.tau = values.iter().map(|value| value.parse().unwrap()).collect();
        args.base = d.join("missing.bin");
        args.data = vec![d.join("missing.mnsd")];
        args.output_dir = d.join("out");
        let out = args.output_dir.clone();
        let error = run(args).unwrap_err();
        assert!(
            matches!(error, Error::DuplicateTau(actual) if actual == duplicate),
            "{values:?}: expected duplicate {duplicate}, got {error:?}"
        );
        assert!(!out.exists(), "{values:?}");
    }
}

#[test]
fn external_counts_must_cover_each_square_exactly_once() {
    let counts = |n| serde_json::to_vec(&vec![1_u64; n]).unwrap();
    for n in [143, 145] {
        assert!(matches!(parse_counts(&counts(n)),Err(Error::Counts(m)) if m==n));
    }
    assert!(matches!(
        parse_counts(&serde_json::to_vec([0_u64; 144].as_slice()).unwrap()),
        Err(Error::NoHorses)
    ));
    for bad in [
        serde_json::to_vec([-1_i64; 144].as_slice()).unwrap(),
        br#"{"numbers":[]}"#.to_vec(),
    ] {
        assert!(matches!(parse_counts(&bad), Err(Error::Json(_))));
    }
    let mut cells = [0_u64; 144];
    cells[2] = u64::MAX;
    cells[143] = 137;
    let encoded = serde_json::to_vec(cells.as_slice()).unwrap();
    assert_eq!(parse_counts(&encoded).unwrap().cells, cells);
}

#[test]
fn earliest_candidate_wins_equal_losses() {
    let losses = [0.61, 0.60, 0.60];
    assert_eq!(best_index(&losses).unwrap(), 1);
}

#[test]
fn unsupported_network_is_rejected_before_loading_teachers() {
    use minase::eval::nnue::{SimpleNetwork, SimpleParameters, input::FeatureSet};
    let width = 2;
    let n = SimpleNetwork::new(SimpleParameters {
        width,
        fv_scale: 128,
        ft_biases: vec![0; width],
        ft_weights: vec![0; FeatureSet::HalfKpVm.spec().dimensions() * width],
        l1_biases: vec![0; 32],
        l1_weights: vec![0; 32 * 2 * width],
        l2_biases: vec![0; 32],
        l2_weights: vec![0; 32 * 32],
        output_bias: 0,
        output_weights: vec![0; 32],
    })
    .unwrap();
    let d = TempDir::new();
    let mut args = arguments(&["--horse-from-training"]).unwrap();
    args.base = d.join("simple.bin");
    args.data = vec![d.join("missing.mnsd")];
    args.output_dir = d.join("out");
    fs::write(&args.base, n.encode()).unwrap();
    let base = args.base.clone();
    let out = args.output_dir.clone();
    let error = run(args).unwrap_err();
    assert!(
        matches!(&error, Error::Input(path, cause) if *path == base && matches!(**cause, Error::UnsupportedNetwork)),
        "{error:?}"
    );
    assert!(!out.exists());
}

#[test]
fn writes_three_new_files_and_refuses_an_existing_directory() {
    let guard = TempDir::new();
    let p = guard.join("existing");
    std::fs::create_dir(&p).unwrap();
    assert!(write_outputs(&p, b"a", b"b", b"{}").is_err());
    assert_eq!(std::fs::read_dir(&p).unwrap().count(), 0);
    let dir = p.join("out");
    write_outputs(&dir, b"fit", b"horse", b"{}").unwrap();
    assert!(write_outputs(&dir, b"x", b"y", b"[]").is_err());
    assert_eq!(std::fs::read(dir.join("fitted.bin")).unwrap(), b"fit");
    assert_eq!(std::fs::read(dir.join("mean-horse.bin")).unwrap(), b"horse");
    assert_eq!(std::fs::read(dir.join("summary.json")).unwrap(), b"{}");
}

#[test]
fn output_directory_is_checked_before_reading_inputs() {
    use std::io::ErrorKind;

    let d = TempDir::new();
    let file = d.join("file");
    let empty = d.join("empty");
    let occupied = d.join("occupied");
    fs::write(&file, []).unwrap();
    fs::create_dir(&empty).unwrap();
    fs::create_dir(&occupied).unwrap();
    let sentinel = occupied.join("summary.json");
    fs::write(&sentinel, b"keep").unwrap();
    let bad = [
        (d.join("missing/out"), ErrorKind::NotFound),
        (file.join("out"), ErrorKind::NotADirectory),
        (file, ErrorKind::AlreadyExists),
        (empty.clone(), ErrorKind::AlreadyExists),
        (occupied, ErrorKind::AlreadyExists),
    ];
    #[cfg(unix)]
    let bad = {
        let symlink = d.join("dangling");
        std::os::unix::fs::symlink(d.join("absent"), &symlink).unwrap();
        bad.into_iter().chain([(symlink, ErrorKind::AlreadyExists)])
    };
    for (path, kind) in bad {
        let mut a = arguments(&["--horse-from-training"]).unwrap();
        a.base = d.join("missing.bin");
        a.output_dir = path.clone();
        let error = run(a).unwrap_err();
        assert!(
            matches!(&error, Error::Output(actual, cause) if *actual == path && cause.kind() == kind),
            "expected {kind:?} for {path:?}, got {error:?}"
        );
    }
    assert_eq!(fs::read_dir(empty).unwrap().count(), 0);
    assert_eq!(fs::read(sentinel).unwrap(), b"keep");
}

#[test]
fn read_errors_name_the_input_and_preserve_the_cause() {
    let d = TempDir::new();
    for counts in [true, false] {
        let mut a = arguments(&["--horse-from-training"]).unwrap();
        a.output_dir = d.join("out");
        a.base = d.join("missing.bin");
        if counts {
            a.horse_counts = Some(d.join("missing.json"));
            a.horse_from_training = false;
        }
        let path = if counts {
            d.join("missing.json")
        } else {
            d.join("missing.bin")
        };
        let e = run(a).unwrap_err();
        let Error::Input(actual, cause) = e else {
            panic!("expected an input error: {e}")
        };
        assert_eq!(actual, path);
        assert!(matches!(*cause,Error::Io(e) if e.kind()==std::io::ErrorKind::NotFound));
    }
}

#[test]
fn malformed_counts_name_the_input_and_preserve_the_cause() {
    let d = TempDir::new();
    let path = d.join("counts.json");
    fs::write(&path, b"[").unwrap();
    let mut args = arguments(&["--horse-counts", "counts.json"]).unwrap();
    args.horse_counts = Some(path.clone());
    args.output_dir = d.join("out");
    let Error::Input(actual, cause) = run(args).unwrap_err() else {
        panic!("expected an input error")
    };
    assert_eq!(actual, path);
    assert!(matches!(*cause, Error::Json(e) if e.is_eof()));
}

#[test]
fn malformed_weights_name_the_input_and_preserve_the_cause() {
    let d = TempDir::new();
    let path = d.join("base.bin");
    fs::write(&path, b"garbled").unwrap();
    let mut args = arguments(&["--horse-from-training"]).unwrap();
    args.base = path.clone();
    args.output_dir = d.join("out");
    let Error::Input(actual, cause) = run(args).unwrap_err() else {
        panic!("expected an input error")
    };
    assert_eq!(actual, path);
    assert!(matches!(*cause, Error::Network(_)));
}

#[test]
fn teacher_errors_name_the_input_and_preserve_the_cause() {
    let d = TempDir::new();
    let base = d.join("base.bin");
    let teacher = d.join("book.mnsd");
    let net = Network::Direct(minase::eval::nnue::test_util::fixed_direct());
    fs::write(&base, net.encode()).unwrap();
    let read_error = || {
        let mut args = arguments(&["--horse-from-training"]).unwrap();
        args.base = base.clone();
        args.data = vec![teacher.clone()];
        args.output_dir = d.join("out");
        let Error::Input(actual, cause) = run(args).unwrap_err() else {
            panic!("expected an input error")
        };
        (actual, *cause)
    };
    let (path, cause) = read_error();
    assert_eq!(path, teacher);
    assert!(matches!(cause, Error::Io(e) if e.kind() == std::io::ErrorKind::NotFound));

    fs::write(&teacher, b"garbled").unwrap();
    let (path, cause) = read_error();
    assert_eq!(path, teacher.canonicalize().unwrap());
    assert!(matches!(cause, Error::Record(_)));
}
