use super::*;
use crate::test_support::{TempDir, nnue_args};

#[test]
fn bucket_arguments_check_memory_and_spill_boundaries() {
    let d = TempDir::new();
    let scratch = d.join("scratch");
    let file = d.join("file");
    std::fs::create_dir(&scratch).unwrap();
    std::fs::write(&file, []).unwrap();
    let mut args = nnue_args();
    let mut validate = |buckets, positions, dir: Option<&std::path::Path>| {
        args.buckets = buckets;
        args.bucket_positions = positions;
        args.scratch_dir = dir.map(std::path::Path::to_path_buf);
        args.validate()
    };
    validate(1, None, None).unwrap();
    for buckets in [2, 4096] {
        validate(buckets, Some(1), Some(&scratch))
            .unwrap_or_else(|error| panic!("B={buckets}: {error}"));
    }

    for (case, buckets, positions, dir) in [
        ("below range", 0, Some(1), Some(&scratch)),
        ("above range", 4097, Some(1), Some(&scratch)),
        ("positions in memory mode", 1, Some(1), None),
        ("scratch in memory mode", 1, None, Some(&scratch)),
        ("positions missing", 2, None, Some(&scratch)),
        ("zero positions", 2, Some(0), Some(&scratch)),
        ("scratch missing", 2, Some(1), None),
        ("scratch not a directory", 2, Some(1), Some(&file)),
        (
            "scratch does not exist",
            2,
            Some(1),
            Some(&d.join("missing")),
        ),
    ] {
        let result = validate(buckets, positions, dir.map(|p| p.as_path()));
        assert!(
            matches!(&result, Err(e) if matches!(e.downcast_ref::<Error>(), Some(Error::Invalid(_)))),
            "{case}: {result:?}"
        );
    }
}
