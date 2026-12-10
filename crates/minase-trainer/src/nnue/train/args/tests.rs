use super::*;
use crate::test_support::nnue_args;

#[test]
fn bucket_arguments_check_memory_and_spill_boundaries() {
    let mut args = nnue_args();
    args.buckets = 1;
    args.validate().unwrap();
    for buckets in [2, 4096] {
        args.buckets = buckets;
        args.bucket_positions = Some(1);
        args.scratch_dir = Some(std::env::current_dir().unwrap());
        args.validate()
            .unwrap_or_else(|error| panic!("B={buckets}: {error}"));
    }
    args.buckets = 4097;
    assert!(matches!(
        args.validate().unwrap_err().downcast_ref::<Error>(),
        Some(Error::Invalid("--buckets must be in 1..=4096"))
    ));
}
