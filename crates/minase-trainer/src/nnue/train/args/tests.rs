use super::*;
use crate::test_support::nnue_args;

#[test]
fn shared_args_require_a_positive_finite_teacher_scale() {
    let mut args = nnue_args();
    for teacher in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        args.teacher_cp_per_logit = teacher;
        assert!(matches!(
            args.validate()
                .unwrap_err()
                .downcast_ref::<layerstack::Error>(),
            Some(layerstack::Error::TeacherScale(_))
        ));
    }
    for teacher in [1.0, 1039.58, f64::MAX] {
        args.teacher_cp_per_logit = teacher;
        args.validate().unwrap();
    }
}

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
