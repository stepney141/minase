use super::*;

#[test]
fn checksum_reporting_distinguishes_duplicate_and_invalid() {
    let digest = "0123456789abcdef".repeat(4);
    let recorded = Some(NetworkSha256::try_from("a".repeat(64)).unwrap());
    let valid = format!("info string network_sha256 {digest}");
    let first = NetworkSha256::try_from(digest.clone()).unwrap();
    let mut checksum = None;
    for line in ["info string loading network", "readyok"] {
        record_network_checksum(line, &mut checksum, &recorded).unwrap();
    }
    assert_eq!(checksum, None);

    let uppercase = digest.to_ascii_uppercase();
    let rejected = record_network_checksum(
        &format!("info string network_sha256 {uppercase}"),
        &mut checksum,
        &recorded,
    )
    .unwrap_err();
    assert!(
        matches!(rejected, NetworkError::Invalid { recorded: saved, source }
        if saved == recorded && source == NetworkSha256::try_from(uppercase).unwrap_err())
    );
    assert_eq!(checksum, None);

    for second in [digest.as_str(), "invalid"] {
        let mut checksum = None;
        record_network_checksum(&valid, &mut checksum, &recorded).unwrap();
        assert_eq!(checksum.as_ref(), Some(&first));
        let rejected = record_network_checksum(
            &format!("info string network_sha256 {second}"),
            &mut checksum,
            &recorded,
        )
        .unwrap_err();
        assert_eq!(
            rejected,
            NetworkError::Duplicate {
                recorded: recorded.clone(),
                first: first.clone(),
                received: second.to_owned(),
            }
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
