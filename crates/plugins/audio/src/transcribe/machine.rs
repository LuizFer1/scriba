//! O que este computador tem para oferecer.

use std::path::Path;

/// O motor é compilado para estes recursos, nunca para a máquina que compila.
/// Sem eles, a transcrição não funciona neste computador.
pub fn can_transcribe() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        is_x86_feature_detected!("avx2")
            && is_x86_feature_detected!("fma")
            && is_x86_feature_detected!("f16c")
            && is_x86_feature_detected!("bmi2")
    }
    #[cfg(not(target_arch = "x86_64"))]
    false
}

/// Metade dos núcleos, para o computador continuar respondendo.
pub fn threads() -> usize {
    let all = std::thread::available_parallelism().map_or(2, usize::from);
    // Cada núcleo costuma contar como dois.
    (all / 4).max(2)
}

/// Quantos bytes ainda cabem no disco de `folder`, que existe.
#[cfg(windows)]
pub fn free_disk(folder: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt as _;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let path: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0;
    let none = std::ptr::null_mut;
    // SAFETY: o caminho termina em zero, e `free` vive até o fim da chamada.
    let done = unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut free, none(), none()) };
    (done != 0).then_some(free)
}

#[cfg(unix)]
pub fn free_disk(folder: &Path) -> Option<u64> {
    let disk = rustix::fs::statvfs(folder).ok()?;
    Some(disk.f_bavail.saturating_mul(disk.f_frsize))
}

/// Quantos bytes de memória estão livres agora.
#[cfg(windows)]
pub fn free_memory() -> Option<u64> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: a estrutura diz o próprio tamanho e vive até o fim da chamada.
    let done = unsafe { GlobalMemoryStatusEx(&mut status) };
    (done != 0).then_some(status.ullAvailPhys)
}

#[cfg(unix)]
pub fn free_memory() -> Option<u64> {
    let table = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = table
        .lines()
        .find_map(|l| l.strip_prefix("MemAvailable:"))?;
    let kilobytes: u64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
    Some(kilobytes * 1024)
}
