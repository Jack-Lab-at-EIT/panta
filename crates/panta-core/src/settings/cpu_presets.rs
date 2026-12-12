//! Auto 使用与宿主对应的内置基准预设，再由各计算入口限制实际额度。
use serde::Deserialize;
use std::num::NonZeroU32;
use std::sync::OnceLock;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CpuThreadPreset {
    pub gmsh_boundary: NonZeroU32,
    pub gmsh_volume: NonZeroU32,
    pub occt_preview: NonZeroU32,
    pub tet_quality: NonZeroU32,
}

const AMD: &str = include_str!("cpu_presets/amd.json");
const INTEL: &str = include_str!("cpu_presets/intel.json");
const APPLE: &str = include_str!("cpu_presets/apple.json");

/// 返回当前主机的内置 Auto 预设。资源准入仍以进程可用额度为准。
pub fn cpu_thread_preset() -> &'static CpuThreadPreset {
    static PRESET: OnceLock<CpuThreadPreset> = OnceLock::new();
    PRESET.get_or_init(|| {
        let raw = if cfg!(all(target_vendor = "apple", target_arch = "aarch64")) {
            APPLE
        } else if intel_cpu() {
            INTEL
        } else {
            AMD
        };
        serde_json::from_str(raw)
            .unwrap_or_else(|error| panic!("invalid built-in CPU thread preset: {error}"))
    })
}

#[cfg(target_arch = "x86")]
use std::arch::x86::__cpuid;
#[cfg(target_arch = "x86_64")]
use std::arch::x86_64::__cpuid;

fn intel_cpu() -> bool {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        let vendor = __cpuid(0);
        vendor.ebx.to_le_bytes() == *b"Genu"
            && vendor.edx.to_le_bytes() == *b"ineI"
            && vendor.ecx.to_le_bytes() == *b"ntel"
    }
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_profiles_fit_the_current_algorithms() -> Result<(), serde_json::Error> {
        for data in [AMD, INTEL, APPLE] {
            let preset: CpuThreadPreset = serde_json::from_str(data)?;
            assert!(preset.occt_preview.get() <= 2);
            assert!(preset.tet_quality.get() <= 6);
        }
        Ok(())
    }
}
