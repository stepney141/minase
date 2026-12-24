use super::*;
use crate::harness::engine::test_support::{ScriptStep, ScriptedLink};
use crate::harness::limit::parse_search_limit;
use crate::harness::player::{parse_player_spec, resolve_player};

#[test]
fn checksum_reporting_distinguishes_duplicate_and_invalid() {
    let digest = "0123456789abcdef".repeat(4);
    let recorded = NetworkSha256::try_from("a".repeat(64)).unwrap();
    let first = NetworkSha256::try_from(digest.clone()).unwrap();
    let valid = format!("info string network_sha256 {digest}");
    let uppercase = digest.to_ascii_uppercase();
    let invalid = format!("info string network_sha256 {uppercase}");
    let duplicate = |received: &str| {
        Err(NetworkError::Duplicate {
            recorded: Some(recorded.clone()),
            first: first.clone(),
            received: received.to_owned(),
        })
    };
    let mut config = resolve_player(
        parse_player_spec("sh").unwrap(),
        parse_search_limit("depth=1").unwrap(),
        None,
        "JCSA",
        Vec::new(),
        None,
    )
    .unwrap();

    for (case, saved, reports, expected) in [
        ("未報告", None, &["info string loading network"][..], Ok(())),
        ("一致する1行", Some(&first), &[valid.as_str()][..], Ok(())),
        (
            "大文字",
            Some(&recorded),
            &[invalid.as_str()][..],
            Err(NetworkError::Invalid {
                recorded: Some(recorded.clone()),
                source: NetworkSha256::try_from(uppercase).unwrap_err(),
            }),
        ),
        (
            "同値の重複",
            Some(&recorded),
            &[valid.as_str(), valid.as_str()][..],
            duplicate(&digest),
        ),
        (
            "2行目が不正な重複",
            Some(&recorded),
            &[valid.as_str(), "info string network_sha256 invalid"][..],
            duplicate("invalid"),
        ),
    ] {
        config.network_sha256 = saved.cloned();
        let mut ready = ScriptStep::new("isready");
        for &line in reports {
            ready = ready.reply(Duration::ZERO, line);
        }
        let link = ScriptedLink::new(
            [
                ScriptStep::new("usi").reply(Duration::ZERO, "usiok"),
                ScriptStep::new("setoption name RuleSet value JCSA"),
                ScriptStep::new("setoption name ResignValue value 99999"),
                ready
                    .reply(Duration::ZERO, "readyok")
                    .reply(Duration::ZERO, "# after readyok"),
                ScriptStep::new("usinewgame"),
            ],
            EngineResourceUsage::default(),
        );
        let mut process = EngineProcess::connected(link, Protocol::Usi, Duration::from_secs(1));

        let result = process.initialize(&config, 0).map_err(|error| match error {
            InitializationError::Network(source) => source,
            _ => panic!("{case}: expected a network initialization error, got {error:?}"),
        });

        let (last_sent, next_response) = if expected.is_ok() {
            ("usinewgame", "# after readyok")
        } else {
            ("isready", "readyok")
        };
        assert_eq!(result, expected, "{case}");
        assert_eq!(
            process.link.sent().last().map(String::as_str),
            Some(last_sent),
            "{case}"
        );
        assert_eq!(
            process.link.receive(Duration::ZERO).as_deref(),
            Ok(next_response),
            "{case}"
        );
    }
}

#[test]
fn recorded_checksum_must_match_the_received_optional_value() {
    let a = NetworkSha256::try_from("a".repeat(64)).unwrap();
    let b = NetworkSha256::try_from("b".repeat(64)).unwrap();
    for (recorded, received, accepts) in [
        (None, None, true),
        (Some(&a), Some(&a), true),
        (None, Some(&a), false),
        (Some(&a), None, false),
        (Some(&a), Some(&b), false),
    ] {
        let recorded = recorded.cloned();
        let received = received.cloned();
        let result = NetworkError::verify_checksum(&recorded, received.clone());
        assert_eq!(
            result,
            if accepts {
                Ok(())
            } else {
                Err(NetworkError::Mismatch { recorded, received })
            }
        );
    }
}
