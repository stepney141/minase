use thiserror::Error;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct X86CpuFeatures {
    pub sse3: bool,
    pub ssse3: bool,
    pub sse4_1: bool,
    pub sse4_2: bool,
    pub popcnt: bool,
    pub cmpxchg16b: bool,
    pub lahf_sahf: bool,
    pub avx: bool,
    pub avx2: bool,
    pub bmi1: bool,
    pub bmi2: bool,
    pub fma: bool,
    pub f16c: bool,
    pub lzcnt: bool,
    pub movbe: bool,
    pub xsave: bool,
    pub osxsave: bool,
    pub xcr0_avx: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum X86EngineVariant {
    V2,
    V3,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CpuSelectionError {
    #[error("CPU does not support x86-64-v2")]
    UnsupportedBaseline,
    #[error("CPU does not support the requested engine variant")]
    RequestedVariantUnsupported,
}

pub fn select_x86_64_engine_variant(
    f: X86CpuFeatures,
    requested: Option<X86EngineVariant>,
) -> Result<X86EngineVariant, CpuSelectionError> {
    use X86EngineVariant::{V2, V3};
    if !(f.sse3 && f.ssse3 && f.sse4_1 && f.sse4_2 && f.popcnt && f.cmpxchg16b && f.lahf_sahf) {
        return Err(CpuSelectionError::UnsupportedBaseline);
    }
    let v3 = f.avx
        && f.avx2
        && f.bmi1
        && f.bmi2
        && f.fma
        && f.f16c
        && f.lzcnt
        && f.movbe
        && f.xsave
        && f.osxsave
        && f.xcr0_avx;
    match (requested, v3) {
        (Some(V3), false) => Err(CpuSelectionError::RequestedVariantUnsupported),
        (Some(V2), _) | (None, false) => Ok(V2),
        (_, true) => Ok(V3),
    }
}

#[cfg(target_arch = "x86_64")]
pub fn detect_host_x86_features() -> X86CpuFeatures {
    use std::arch::x86_64::__cpuid;
    let basic = __cpuid(1);
    let extended = __cpuid(0x8000_0000).eax;
    let osxsave = basic.ecx & (1 << 27) != 0;
    X86CpuFeatures {
        sse3: is_x86_feature_detected!("sse3"),
        ssse3: is_x86_feature_detected!("ssse3"),
        sse4_1: is_x86_feature_detected!("sse4.1"),
        sse4_2: is_x86_feature_detected!("sse4.2"),
        popcnt: is_x86_feature_detected!("popcnt"),
        cmpxchg16b: basic.ecx & (1 << 13) != 0,
        lahf_sahf: extended >= 0x8000_0001 && __cpuid(0x8000_0001).ecx & 1 != 0,
        avx: is_x86_feature_detected!("avx"),
        avx2: is_x86_feature_detected!("avx2"),
        bmi1: is_x86_feature_detected!("bmi1"),
        bmi2: is_x86_feature_detected!("bmi2"),
        fma: is_x86_feature_detected!("fma"),
        f16c: is_x86_feature_detected!("f16c"),
        lzcnt: is_x86_feature_detected!("lzcnt"),
        movbe: basic.ecx & (1 << 22) != 0,
        xsave: basic.ecx & (1 << 26) != 0,
        osxsave,
        xcr0_avx: osxsave && xcr0_supports_avx(),
    }
}

#[cfg(target_arch = "x86_64")]
#[expect(
    unsafe_code,
    reason = "Called only after CPUID confirms OSXSAVE permits XGETBV"
)]
fn xcr0_supports_avx() -> bool {
    unsafe { std::arch::x86_64::_xgetbv(0) & 0b110 == 0b110 }
}
