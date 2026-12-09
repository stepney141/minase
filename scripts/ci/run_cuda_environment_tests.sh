#!/usr/bin/env bash
set -euo pipefail

without_cuda_libraries=(
    nnue::gpu::tests::without_cuda_libraries_compilation_reports_compiler_unavailable
    nnue::gpu::tests::without_cuda_libraries_device_reports_driver_unavailable
)
with_only_nvrtc=nnue::gpu::tests::with_only_nvrtc_compilation_succeeds_and_device_reports_driver_unavailable

listed=$(cargo test -p minase-trainer --lib -- --list --ignored)
for test_name in "${without_cuda_libraries[@]}" "$with_only_nvrtc"; do
    if ! grep -Fxq -- "$test_name: test" <<< "$listed"; then
        printf 'error: trainer library test is missing or not ignored: %s\n' "$test_name" >&2
        exit 1
    fi
done

# The Rust tests check actual library availability. Report the loader inputs for diagnosis.
printf 'Testing without CUDA libraries (LD_LIBRARY_PATH=%s)\n' "${LD_LIBRARY_PATH-}"
printf 'NVRTC and CUDA driver entries in the loader cache:\n'
ldconfig -p | awk '/lib(nvrtc|cuda)\.so/ { print; found = 1 } END { if (!found) print "(none)" }'
cargo nextest run -p minase-trainer --lib --run-ignored only -- --exact "${without_cuda_libraries[@]}"

wheel_dir=$(mktemp -d)
trap 'rm -rf -- "$wheel_dir"' EXIT
python3 scripts/ci/unpack_nvrtc_wheel.py tools/train/zero/uv.lock "$wheel_dir"
nvrtc_dir="$wheel_dir/nvidia/cu13/lib"
printf 'Testing with NVRTC from %s and no CUDA driver\n' "$nvrtc_dir"
LD_LIBRARY_PATH="$nvrtc_dir${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" \
    cargo nextest run -p minase-trainer --lib --run-ignored only -- --exact "$with_only_nvrtc"
