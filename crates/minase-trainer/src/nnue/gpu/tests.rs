use super::{Device, Error, device::compile_sources};

const SOURCES: [&str; 1] = [r#"extern "C" __global__ void probe() {}"#];
const CAPABILITY: (i32, i32) = (8, 6);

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
