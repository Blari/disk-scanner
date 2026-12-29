use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows_sys::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::UI::Shell::{
    SHFileOperationW, ShellExecuteW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT,
    FO_DELETE, SHFILEOPSTRUCTW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_REMOTE: u32 = 4;
const DRIVE_RAMDISK: u32 = 6;

#[derive(Clone, Debug)]
pub struct DriveInfo {
    pub letter: char,
    pub root_path: PathBuf,
    pub label: String,
    pub fs_name: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub is_fixed: bool,
}

impl DriveInfo {
    pub fn used_bytes(&self) -> u64 {
        self.total_bytes.saturating_sub(self.free_bytes)
    }

    pub fn used_ratio(&self) -> f32 {
        if self.total_bytes == 0 {
            0.0
        } else {
            (self.used_bytes() as f64 / self.total_bytes as f64).clamp(0.0, 1.0) as f32
        }
    }

    pub fn is_ntfs(&self) -> bool {
        self.fs_name.eq_ignore_ascii_case("NTFS")
    }
}

pub fn to_wide_null(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

pub fn str_to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn list_drives() -> Vec<DriveInfo> {
    let mut result = Vec::new();
    let mask = unsafe { GetLogicalDrives() };
    for i in 0..26u32 {
        if (mask & (1 << i)) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root_str = format!("{}:\\", letter);
        let wide_root = str_to_wide_null(&root_str);

        let drive_type = unsafe { GetDriveTypeW(wide_root.as_ptr()) };
        if !matches!(
            drive_type,
            DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_REMOTE | DRIVE_RAMDISK
        ) {
            continue;
        }

        let mut free_avail: u64 = 0;
        let mut total_bytes: u64 = 0;
        let mut total_free: u64 = 0;
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wide_root.as_ptr(),
                &mut free_avail,
                &mut total_bytes,
                &mut total_free,
            )
        };
        if ok == 0 || total_bytes == 0 {
            continue;
        }

        let mut vol_name = [0u16; 260];
        let mut fs_name_buf = [0u16; 64];
        let mut serial: u32 = 0;
        let mut max_comp: u32 = 0;
        let mut fs_flags: u32 = 0;

        let vol_ok = unsafe {
            GetVolumeInformationW(
                wide_root.as_ptr(),
                vol_name.as_mut_ptr(),
                vol_name.len() as u32,
                &mut serial,
                &mut max_comp,
                &mut fs_flags,
                fs_name_buf.as_mut_ptr(),
                fs_name_buf.len() as u32,
            )
        };

        let (label, fs_name) = if vol_ok != 0 {
            let l_end = vol_name.iter().position(|&c| c == 0).unwrap_or(0);
            let f_end = fs_name_buf.iter().position(|&c| c == 0).unwrap_or(0);
            (
                String::from_utf16_lossy(&vol_name[..l_end]),
                String::from_utf16_lossy(&fs_name_buf[..f_end]),
            )
        } else {
            (String::new(), String::new())
        };

        result.push(DriveInfo {
            letter,
            root_path: PathBuf::from(root_str),
            label,
            fs_name,
            total_bytes,
            free_bytes: total_free,
            is_fixed: drive_type == DRIVE_FIXED,
        });
    }
    result
}

pub fn get_drive_space(path: &Path) -> Option<(u64, u64)> {
    let wide = to_wide_null(path.as_os_str());
    let mut free_avail: u64 = 0;
    let mut total_bytes: u64 = 0;
    let mut total_free: u64 = 0;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free_avail,
            &mut total_bytes,
            &mut total_free,
        )
    };
    if ok != 0 && total_bytes > 0 {
        Some((total_bytes, total_free))
    } else {
        None
    }
}

pub fn is_ntfs_drive_root(path: &Path) -> Option<char> {
    let s = path.to_string_lossy();
    let bytes = s.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let rest = &s[2..];
        if rest.is_empty() || rest == "\\" || rest == "/" {
            let letter = bytes[0].to_ascii_uppercase() as char;
            let root = format!("{}:\\", letter);
            let wide_root = str_to_wide_null(&root);
            let mut fs_name_buf = [0u16; 64];
            let ok = unsafe {
                GetVolumeInformationW(
                    wide_root.as_ptr(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    fs_name_buf.as_mut_ptr(),
                    fs_name_buf.len() as u32,
                )
            };
            if ok != 0 {
                let end = fs_name_buf.iter().position(|&c| c == 0).unwrap_or(0);
                let fs = String::from_utf16_lossy(&fs_name_buf[..end]);
                if fs.eq_ignore_ascii_case("NTFS") {
                    return Some(letter);
                }
            }
        }
    }
    None
}

pub fn is_elevated() -> bool {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut ret_len: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut _ as *mut _,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
}

pub fn relaunch_as_admin(
    target_path: Option<&Path>,
    lang_flag: &str,
    light_mode: bool,
) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let verb = str_to_wide_null("runas");
    let file = to_wide_null(exe.as_os_str());
    let mut args = format!("--lang {}", lang_flag);
    if light_mode {
        args.push_str(" --light");
    }
    if let Some(p) = target_path {
        args.push_str(&format!(" \"{}\"", p.to_string_lossy()));
    }
    let params = str_to_wide_null(&args);

    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            params.as_ptr(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    (res as isize) > 32
}

pub fn open_in_explorer(path: &Path, is_dir: bool) {
    if is_dir {
        let _ = Command::new("explorer.exe").arg(path).spawn();
    } else {
        let arg = format!("/select,\"{}\"", path.to_string_lossy());
        // Pass raw argument via cmd or direct ShellExecuteW so quotes aren't escaped weirdly
        let verb = str_to_wide_null("open");
        let file = str_to_wide_null("explorer.exe");
        let params = str_to_wide_null(&arg);
        unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                params.as_ptr(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            );
        }
    }
}

pub fn open_terminal(path: &Path, is_dir: bool) {
    let dir = if is_dir {
        path
    } else {
        path.parent().unwrap_or(path)
    };
    let dir_str = dir.to_string_lossy();
    // Try Windows Terminal first, fall back to PowerShell
    if Command::new("wt.exe")
        .args(["-d", &dir_str])
        .spawn()
        .is_err()
    {
        let _ = Command::new("powershell.exe")
            .args(["-NoExit", "-Command", &format!("Set-Location -LiteralPath '{}'", dir_str.replace('\'', "''"))])
            .spawn();
    }
}

pub fn move_to_recycle_bin(path: &Path) -> Result<(), String> {
    // SHFileOperationW requires double-null-terminated UTF-16 string
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    wide.push(0);

    let mut op = SHFILEOPSTRUCTW {
        hwnd: std::ptr::null_mut(),
        wFunc: FO_DELETE,
        pFrom: wide.as_ptr(),
        pTo: std::ptr::null(),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as u16,
        fAnyOperationsAborted: 0,
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: std::ptr::null(),
    };

    let ret = unsafe { SHFileOperationW(&mut op) };
    if ret == 0 && op.fAnyOperationsAborted == 0 {
        Ok(())
    } else {
        Err(format!("Failed to move to Recycle Bin (code {})", ret))
    }
}
