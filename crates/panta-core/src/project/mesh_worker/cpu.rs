//! 网格计算进程的 CPU 准入与回收。额度包含 Gmsh 调用线程。
use super::super::compute_budget::budget;
use crate::settings::cpu_thread_preset;
use std::io;

const THREADS_ENV: &str = "PANTA_MESH_THREADS";

pub(super) fn configured_threads(openmp: bool, preference: u32) -> io::Result<u32> {
    select_threads(
        std::env::var(THREADS_ENV),
        openmp,
        preference,
        budget().limit(),
    )
}

pub(super) fn thread_limits(openmp: bool) -> (u32, u32) {
    let limit = if openmp { budget().limit() } else { 1 };
    (limit, limit.min(cpu_thread_preset().gmsh_boundary.get()))
}

fn select_threads(
    configured: Result<String, std::env::VarError>,
    openmp: bool,
    preference: u32,
    limit: u32,
) -> io::Result<u32> {
    let threads = match configured {
        Ok(value) => value.parse::<u32>().ok(),
        Err(std::env::VarError::NotPresent) if !openmp => Some(1),
        Err(std::env::VarError::NotPresent) if preference == 0 => {
            Some(limit.min(cpu_thread_preset().gmsh_boundary.get()))
        }
        Err(std::env::VarError::NotPresent) => Some(preference.min(limit)),
        Err(std::env::VarError::NotUnicode(_)) => None,
    };
    threads
        .filter(|&value| (1..=limit).contains(&value))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{THREADS_ENV} must be an integer from 1 to {limit}"),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openmp_caps_automatic_threads_and_keeps_explicit_overrides() -> io::Result<()> {
        let unset = || Err(std::env::VarError::NotPresent);
        assert_eq!(select_threads(unset(), true, 0, 8)?, 6);
        assert_eq!(select_threads(unset(), false, 0, 8)?, 1);
        assert_eq!(select_threads(unset(), true, 0, 4)?, 4);
        assert_eq!(select_threads(unset(), true, 0, 1)?, 1);
        assert_eq!(select_threads(unset(), true, 2, 8)?, 2);
        assert_eq!(select_threads(unset(), true, 8, 4)?, 4);
        assert_eq!(select_threads(Ok("1".to_owned()), true, 4, 8)?, 1);
        assert_eq!(select_threads(Ok("8".to_owned()), true, 4, 8)?, 8);
        assert!(select_threads(Ok("9".to_owned()), true, 4, 8).is_err());
        Ok(())
    }
}
