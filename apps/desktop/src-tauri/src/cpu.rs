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
    features: X86CpuFeatures,
    requested: Option<X86EngineVariant>,
) -> Result<X86EngineVariant, CpuSelectionError> {
    let f = features;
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
        && f.osxsave;
    match requested {
        Some(X86EngineVariant::V3) if !v3 => Err(CpuSelectionError::RequestedVariantUnsupported),
        Some(variant) => Ok(variant),
        None if v3 => Ok(X86EngineVariant::V3),
        None => Ok(X86EngineVariant::V2),
    }
}

#[cfg(target_arch = "x86_64")]
pub fn detect_host_x86_features() -> X86CpuFeatures {
    use core::arch::x86_64::__cpuid;
    use std::arch::is_x86_feature_detected as has;
    X86CpuFeatures {
        sse3: has!("sse3"),
        ssse3: has!("ssse3"),
        sse4_1: has!("sse4.1"),
        sse4_2: has!("sse4.2"),
        popcnt: has!("popcnt"),
        cmpxchg16b: has!("cmpxchg16b"),
        lahf_sahf: __cpuid(0x8000_0000).eax >= 0x8000_0001 && __cpuid(0x8000_0001).ecx & 1 != 0,
        avx: has!("avx"),
        avx2: has!("avx2"),
        bmi1: has!("bmi1"),
        bmi2: has!("bmi2"),
        fma: has!("fma"),
        f16c: has!("f16c"),
        lzcnt: has!("lzcnt"),
        movbe: has!("movbe"),
        xsave: has!("xsave"),
        osxsave: __cpuid(1).ecx & (1 << 27) != 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: X86CpuFeatures = X86CpuFeatures {
        sse3: true,
        ssse3: true,
        sse4_1: true,
        sse4_2: true,
        popcnt: true,
        cmpxchg16b: true,
        lahf_sahf: true,
        avx: true,
        avx2: true,
        bmi1: true,
        bmi2: true,
        fma: true,
        f16c: true,
        lzcnt: true,
        movbe: true,
        xsave: true,
        osxsave: true,
    };

    use X86EngineVariant::{V2, V3};

    #[test]
    fn selects_supported_variants() {
        let full = FULL;
        assert_eq!(select_x86_64_engine_variant(full, None), Ok(V3));
        assert_eq!(select_x86_64_engine_variant(full, Some(V2)), Ok(V2));
        assert_eq!(select_x86_64_engine_variant(full, Some(V3)), Ok(V3));
    }

    #[test]
    fn selects_v2_on_missing_v3_features() {
        let full = FULL;
        for features in [
            X86CpuFeatures { avx: false, ..full },
            X86CpuFeatures {
                avx2: false,
                ..full
            },
            X86CpuFeatures {
                bmi1: false,
                ..full
            },
            X86CpuFeatures {
                bmi2: false,
                ..full
            },
            X86CpuFeatures { fma: false, ..full },
            X86CpuFeatures {
                f16c: false,
                ..full
            },
            X86CpuFeatures {
                lzcnt: false,
                ..full
            },
            X86CpuFeatures {
                movbe: false,
                ..full
            },
            X86CpuFeatures {
                xsave: false,
                ..full
            },
            X86CpuFeatures {
                osxsave: false,
                ..full
            },
        ] {
            assert_eq!(select_x86_64_engine_variant(features, None), Ok(V2));
            assert_eq!(select_x86_64_engine_variant(features, Some(V2)), Ok(V2));
            assert_eq!(
                select_x86_64_engine_variant(features, Some(V3)),
                Err(CpuSelectionError::RequestedVariantUnsupported)
            );
        }
    }

    #[test]
    fn rejects_missing_baseline_features() {
        let full = FULL;
        for features in [
            X86CpuFeatures {
                sse3: false,
                ..full
            },
            X86CpuFeatures {
                ssse3: false,
                ..full
            },
            X86CpuFeatures {
                sse4_1: false,
                ..full
            },
            X86CpuFeatures {
                sse4_2: false,
                ..full
            },
            X86CpuFeatures {
                popcnt: false,
                ..full
            },
            X86CpuFeatures {
                cmpxchg16b: false,
                ..full
            },
            X86CpuFeatures {
                lahf_sahf: false,
                ..full
            },
        ] {
            for requested in [None, Some(V2), Some(V3)] {
                assert_eq!(
                    select_x86_64_engine_variant(features, requested),
                    Err(CpuSelectionError::UnsupportedBaseline)
                );
            }
        }
    }
}
