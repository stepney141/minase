use super::{Device, Error, device::compile_sources};

const SOURCES: [&str; 1] = [r#"extern "C" __global__ void probe() {}"#];
const CAPABILITY: (i32, i32) = (8, 6);

#[test]
fn equivalence_keeps_absolute_and_relative_maxima_independently() {
    let mut report = super::Equivalence::default();
    report.compare(1e-6, 0.0).unwrap();
    assert_eq!((report.max_absolute, report.max_relative), (1e-6, 0.0));

    let accepted = report.compare(-1024.0 + 1.0 / 128.0, -1024.0);
    assert!(accepted.is_ok(), "within relative tolerance: {accepted:?}");
    // This pair has a smaller absolute error but a larger relative error.
    report.compare(-4.0 + 5.0 / 131_072.0, -4.0).unwrap();
    report.compare(2.0, 2.0).unwrap();
    assert_eq!(
        (report.comparisons, report.max_absolute, report.max_relative),
        (4, 1.0 / 128.0, 5.0 / 524_288.0)
    );
}

#[test]
fn equivalence_comparator_rejects_excess_errors_and_nonfinite_values() {
    let mut report = super::Equivalence::default();
    report.compare(1e-6, 0.0).unwrap();
    report.compare(1.0 + 1e-5, 1.0).unwrap();
    for (actual, expected) in [
        (1.5e-6, 0.0),
        (1.0 + 1.2e-5, 1.0),
        (f64::NAN, 1.0),
        (1.0, f64::INFINITY),
    ] {
        let previous = report;
        assert!(matches!(
            report.compare(actual, expected),
            Err(Error::Equivalence(_))
        ));
        assert_eq!(report, previous);
    }
}

#[test]
#[ignore = "scripts/ci/run_cuda_environment_tests.sh runs this without NVRTC or a CUDA driver"]
fn without_cuda_libraries_compilation_reports_compiler_unavailable() {
    let error = compile_sources(&SOURCES, CAPABILITY)
        .map(|_| ())
        .expect_err("CUDA compilation succeeded: NVRTC is available");
    assert!(
        matches!(error, Error::CompilerUnavailable),
        "expected CompilerUnavailable without NVRTC, got {error:?}"
    );
}

#[test]
#[ignore = "scripts/ci/run_cuda_environment_tests.sh runs this without NVRTC or a CUDA driver"]
fn without_cuda_libraries_device_reports_driver_unavailable() {
    expect_driver_unavailable();
}

#[test]
#[ignore = "scripts/ci/run_cuda_environment_tests.sh runs this with NVRTC but no CUDA driver"]
fn with_only_nvrtc_compilation_succeeds_and_device_reports_driver_unavailable() {
    compile_sources(&SOURCES, CAPABILITY)
        .expect("expected CUDA compilation to succeed with only NVRTC installed");
    expect_driver_unavailable();
}

fn expect_driver_unavailable() {
    let error = Device::new(0).expect_err("Device::new(0) succeeded: the CUDA driver is available");
    assert!(
        matches!(error, Error::DriverUnavailable),
        "expected DriverUnavailable without the CUDA driver, got {error:?}"
    );
}
