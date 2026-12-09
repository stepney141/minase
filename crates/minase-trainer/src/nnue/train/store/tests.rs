use super::*;
use crate::test_support::{JCSA_CODES, TempDir, nnue_args, write_teacher};
use minase_core::{Position, Rules};

#[test]
fn rules_are_checked_for_every_teacher_including_the_second() {
    let dir = TempDir::new();
    let first = dir.join("first.mnsd");
    let second = dir.join("second.mnsd");
    let board = Position::initial();
    write_teacher(&first, JCSA_CODES, 11, &[(0, &board)]);
    write_teacher(&second, "LISHOGI", 19, &[(0, &board)]);
    let mut args = nnue_args();
    args.data = vec![first.clone()];
    Store::open(&args, 1)
        .unwrap()
        .check_rules(Rules::JCSA)
        .unwrap();
    args.data.push(second);
    for buckets in [1, 2] {
        args.buckets = buckets;
        args.bucket_positions = Some(1);
        args.scratch_dir = Some(dir.join("."));
        let store = Store::open(&args, 1).unwrap();
        assert!(
            matches!(
                store
                    .check_rules(Rules::JCSA)
                    .unwrap_err()
                    .downcast_ref::<Error>(),
                Some(Error::Invalid("MNSD rule set differs from --rules"))
            ),
            "B={buckets}"
        );
    }
}
