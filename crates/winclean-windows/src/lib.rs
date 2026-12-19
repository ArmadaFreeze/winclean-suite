//! Wrappers Windows surs pour winclean Suite.
//!
//! Toutes les operations sont en lecture seule, sauf indication contraire.
//! Aucune ecriture directe dans le registre, WinSxS ou les fichiers systeme.

use chrono::Utc;
use serde::{Deserialize, Serialize};
use winclean_core::models::SystemInfo;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hive {
    LocalMachine,
    CurrentUser,
}

/// Normalise les noms d'architecture Windows pour les manifestes et rapports.
/// Les manifestes utilisent `x64` / `ARM64`, tandis que Rust expose `x86_64` / `aarch64`.
pub fn normalize_architecture(arch: &str) -> String {
    match arch.trim().to_ascii_lowercase().as_str() {
        "x64" | "x86_64" | "x86-64" | "amd64" => "x64".to_string(),
        "arm64" | "aarch64" => "ARM64".to_string(),
        "x86" | "i386" | "i686" => "x86".to_string(),
        other => other.to_string(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VolumeInfo {
    pub mount_point: String,
    pub label: String,
    pub drive_type: String,
    pub has_windows: bool,
}

#[cfg(windows)]
mod imp {
    use super::{Hive, VolumeInfo};
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives,
    };

    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    const DRIVE_CDROM: u32 = 5;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
        KEY_READ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
    };
    use windows_sys::Win32::System::SystemInformation::{
        GetNativeSystemInfo, GlobalMemoryStatusEx, MEMORYSTATUSEX, PROCESSOR_ARCHITECTURE_AMD64,
        PROCESSOR_ARCHITECTURE_ARM, PROCESSOR_ARCHITECTURE_ARM64, PROCESSOR_ARCHITECTURE_INTEL,
        SYSTEM_INFO,
    };
    use windows_sys::Win32::UI::Shell::IsUserAnAdmin;

    pub fn to_wide(text: &str) -> Vec<u16> {
        std::ffi::OsStr::new(text)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn hive_handle(hive: Hive) -> HKEY {
        match hive {
            Hive::LocalMachine => HKEY_LOCAL_MACHINE,
            Hive::CurrentUser => HKEY_CURRENT_USER,
        }
    }

    pub fn read_reg_string(hive: Hive, subkey: &str, value: &str) -> Option<String> {
        let sub = to_wide(subkey);
        let val = to_wide(value);
        let mut kind: u32 = 0;
        let mut size: u32 = 0;
        unsafe {
            let status = RegGetValueW(
                hive_handle(hive),
                sub.as_ptr(),
                val.as_ptr(),
                RRF_RT_REG_SZ,
                &mut kind,
                std::ptr::null_mut(),
                &mut size,
            );
            if status != ERROR_SUCCESS || size == 0 {
                return None;
            }
            let mut buf = vec![0u16; (size as usize / 2) + 1];
            let mut size2 = (buf.len() * 2) as u32;
            let status = RegGetValueW(
                hive_handle(hive),
                sub.as_ptr(),
                val.as_ptr(),
                RRF_RT_REG_SZ,
                &mut kind,
                buf.as_mut_ptr() as *mut c_void,
                &mut size2,
            );
            if status != ERROR_SUCCESS {
                return None;
            }
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Some(String::from_utf16_lossy(&buf[..len]))
        }
    }

    pub fn read_reg_multi_string(hive: Hive, subkey: &str, value: &str) -> Option<String> {
        // RRF_RT_REG_MULTI_SZ = 0x20
        const RRF_RT_REG_MULTI_SZ: u32 = 0x0000_0020;
        let sub = to_wide(subkey);
        let val = to_wide(value);
        let mut kind: u32 = 0;
        let mut size: u32 = 0;
        unsafe {
            let status = RegGetValueW(
                hive_handle(hive),
                sub.as_ptr(),
                val.as_ptr(),
                RRF_RT_REG_MULTI_SZ,
                &mut kind,
                std::ptr::null_mut(),
                &mut size,
            );
            if status != ERROR_SUCCESS || size == 0 {
                return None;
            }
            let mut buf = vec![0u16; (size as usize / 2) + 1];
            let mut size2 = (buf.len() * 2) as u32;
            let status = RegGetValueW(
                hive_handle(hive),
                sub.as_ptr(),
                val.as_ptr(),
                RRF_RT_REG_MULTI_SZ,
                &mut kind,
                buf.as_mut_ptr() as *mut c_void,
                &mut size2,
            );
            if status != ERROR_SUCCESS {
                return None;
            }
            let parts: Vec<String> = buf
                .split(|&c| c == 0)
                .filter(|s| !s.is_empty())
                .map(String::from_utf16_lossy)
                .collect();
            if parts.is_empty() {
                None
            } else {
                Some(parts.join("; "))
            }
        }
    }

    pub fn read_reg_dword(hive: Hive, subkey: &str, value: &str) -> Option<u32> {
        let sub = to_wide(subkey);
        let val = to_wide(value);
        let mut kind: u32 = 0;
        let mut data: u32 = 0;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        unsafe {
            let status = RegGetValueW(
                hive_handle(hive),
                sub.as_ptr(),
                val.as_ptr(),
                RRF_RT_REG_DWORD,
                &mut kind,
                &mut data as *mut u32 as *mut c_void,
                &mut size,
            );
            if status != ERROR_SUCCESS {
                return None;
            }
        }
        Some(data)
    }

    pub fn reg_key_exists(hive: Hive, subkey: &str) -> bool {
        let sub = to_wide(subkey);
        let mut handle: HKEY = std::ptr::null_mut();
        unsafe {
            let status = RegOpenKeyExW(hive_handle(hive), sub.as_ptr(), 0, KEY_READ, &mut handle);
            if status == ERROR_SUCCESS {
                RegCloseKey(handle);
                true
            } else {
                false
            }
        }
    }

    /// Architecture native du systeme (et non celle du processus, y compris sous WOW64/emulation).
    pub fn os_architecture() -> String {
        let mut info: SYSTEM_INFO = unsafe { std::mem::zeroed() };
        unsafe { GetNativeSystemInfo(&mut info) };
        let arch = unsafe { info.Anonymous.Anonymous.wProcessorArchitecture };
        match arch {
            PROCESSOR_ARCHITECTURE_AMD64 => "x64".to_string(),
            PROCESSOR_ARCHITECTURE_ARM64 => "ARM64".to_string(),
            PROCESSOR_ARCHITECTURE_ARM => "ARM".to_string(),
            PROCESSOR_ARCHITECTURE_INTEL => "x86".to_string(),
            other => format!("ARCH-{other}"),
        }
    }

    pub fn is_admin() -> bool {
        unsafe { IsUserAnAdmin() != 0 }
    }

    pub fn free_space(path: &Path) -> Option<(u64, u64)> {
        let wide = to_wide(&path.to_string_lossy());
        let mut free: u64 = 0;
        let mut total: u64 = 0;
        let ok = unsafe {
            GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, std::ptr::null_mut())
        };
        if ok == 0 {
            None
        } else {
            Some((free, total))
        }
    }

    pub fn physical_memory() -> u64 {
        let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
        if ok == 0 {
            0
        } else {
            status.ullTotalPhys
        }
    }

    pub fn logical_drives() -> Vec<VolumeInfo> {
        let mask = unsafe { GetLogicalDrives() };
        let mut drives = Vec::new();
        for i in 0..26u32 {
            if mask & (1 << i) == 0 {
                continue;
            }
            let letter = (b'A' + i as u8) as char;
            let root = format!("{letter}:\\");
            let wide = to_wide(&root);
            let kind = unsafe { GetDriveTypeW(wide.as_ptr()) };
            let drive_type = match kind {
                DRIVE_FIXED => "fixed",
                DRIVE_REMOVABLE => "removable",
                DRIVE_CDROM => "cdrom",
                _ => "other",
            };
            let has_windows = Path::new(&format!("{root}Windows\\System32\\config\\SYSTEM"))
                .exists()
                || (drive_type != "cdrom" && Path::new(&format!("{root}Windows")).is_dir());
            drives.push(VolumeInfo {
                mount_point: root,
                label: format!("{letter}:"),
                drive_type: drive_type.to_string(),
                has_windows,
            });
        }
        drives
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{Hive, VolumeInfo};
    use std::path::Path;

    pub fn read_reg_string(_hive: Hive, _subkey: &str, _value: &str) -> Option<String> {
        None
    }
    pub fn read_reg_dword(_hive: Hive, _subkey: &str, _value: &str) -> Option<u32> {
        None
    }
    pub fn read_reg_multi_string(_hive: Hive, _subkey: &str, _value: &str) -> Option<String> {
        None
    }
    pub fn reg_key_exists(_hive: Hive, _subkey: &str) -> bool {
        false
    }
    pub fn os_architecture() -> String {
        super::normalize_architecture(std::env::consts::ARCH)
    }
    pub fn is_admin() -> bool {
        false
    }
    pub fn free_space(_path: &Path) -> Option<(u64, u64)> {
        None
    }
    pub fn physical_memory() -> u64 {
        0
    }
    pub fn logical_drives() -> Vec<VolumeInfo> {
        Vec::new()
    }
}

pub use imp::*;

/// Collecte l'identite du systeme. Strictement en lecture seule.
pub fn collect_system_info() -> SystemInfo {
    let cv = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
    let product_name =
        read_reg_string(Hive::LocalMachine, cv, "ProductName").unwrap_or_else(|| "Windows".into());
    let edition = read_reg_string(Hive::LocalMachine, cv, "EditionID")
        .or_else(|| read_reg_string(Hive::LocalMachine, cv, "InstallationType"))
        .unwrap_or_else(|| "Inconnue".into());
    let display_version = read_reg_string(Hive::LocalMachine, cv, "DisplayVersion")
        .unwrap_or_else(|| "Inconnue".into());
    let build = read_reg_string(Hive::LocalMachine, cv, "CurrentBuildNumber")
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(0);
    let ubr = read_reg_dword(Hive::LocalMachine, cv, "UBR").unwrap_or(0);
    let install_lang = read_reg_string(
        Hive::LocalMachine,
        "SYSTEM\\CurrentControlSet\\Control\\Nls\\Language",
        "InstallLanguage",
    )
    .unwrap_or_else(|| "0409".into());
    let language = language_from_hex(&install_lang);

    let windows_dir = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
    let system_drive = windows_dir.chars().take(2).collect::<String>();
    let root = format!("{system_drive}\\");
    let (free_bytes, total_bytes) = free_space(std::path::Path::new(&root)).unwrap_or((0, 0));

    let reboot_pending = reg_key_exists(
        Hive::LocalMachine,
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\WindowsUpdate\\Auto Update\\RebootRequired",
    ) || reg_key_exists(
        Hive::LocalMachine,
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Component Based Servicing\\RebootPending",
    ) || read_reg_multi_string(
        Hive::LocalMachine,
        "SYSTEM\\CurrentControlSet\\Control\\Session Manager",
        "PendingFileRenameOperations",
    )
    .is_some();

    SystemInfo {
        product_name,
        edition,
        display_version,
        build,
        ubr,
        architecture: os_architecture(),
        language,
        windows_dir,
        system_drive,
        free_bytes,
        total_bytes,
        ram_bytes: physical_memory(),
        is_admin: is_admin(),
        reboot_pending,
        bitlocker_status: None,
        captured_at_utc: Utc::now().to_rfc3339(),
    }
}

fn language_from_hex(hex: &str) -> String {
    let h = hex.trim().to_uppercase();
    match h.as_str() {
        "040C" | "0C0C" => "fr-FR".to_string(),
        "0409" => "en-US".to_string(),
        "0407" => "de-DE".to_string(),
        "0410" => "it-IT".to_string(),
        "0C0A" | "040A" => "es-ES".to_string(),
        "0816" => "pt-PT".to_string(),
        "0416" => "pt-BR".to_string(),
        "0413" => "nl-NL".to_string(),
        other => format!("LCID-{other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_known_languages() {
        assert_eq!(language_from_hex("040C"), "fr-FR");
        assert_eq!(language_from_hex("0409"), "en-US");
        assert_eq!(language_from_hex("9999"), "LCID-9999");
    }

    #[test]
    fn normalizes_architecture_aliases() {
        assert_eq!(normalize_architecture("x86_64"), "x64");
        assert_eq!(normalize_architecture("AMD64"), "x64");
        assert_eq!(normalize_architecture("x64"), "x64");
        assert_eq!(normalize_architecture("aarch64"), "ARM64");
        assert_eq!(normalize_architecture("arm64"), "ARM64");
        assert_eq!(normalize_architecture("x86"), "x86");
    }
}
