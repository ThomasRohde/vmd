//! Windows Explorer right-click context menu ("Open in VMD") registration.
//!
//! Writes per-user (`HKCU\Software\Classes\...`) shell entries requiring zero UAC elevation:
//! - Folders (`Directory\shell\OpenWithVMD`) -> `"Open in VMD"`
//! - Folder background (`Directory\Background\shell\OpenWithVMD`) -> `"Open in VMD"`
//! - Drives (`Drive\shell\OpenWithVMD`) -> `"Open in VMD"`
//! - Files (`*\shell\OpenWithVMD`) -> `"Open in VMD"`
//!
//! Keeping the existing `OpenWithVMD` key name ensures upgrades from earlier installers
//! cleanly replace `"Open folder with VMD"` without leaving duplicate menu entries.

use std::path::{Path, PathBuf};

use serde::Serialize;

pub const CONTEXT_MENU_LABEL: &str = "Open in VMD";

#[derive(Debug, Clone, Serialize)]
pub struct ExplorerContextMenuStatus {
    pub supported: bool,
    pub registered: bool,
    pub label: Option<String>,
    pub command: Option<String>,
    pub windows_11_note: &'static str,
}

/// Resolves the GUI `vmd.exe` path to register in Windows Explorer.
/// If invoked via `<VMD>\bin\vmd.exe` (console wrapper), prefers the sibling GUI `<VMD>\vmd.exe`.
pub fn resolve_gui_exe_path(explicit: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(p) = explicit {
        return Ok(crate::state::normalize_path(p));
    }
    let exe = std::env::current_exe().map_err(|e| format!("failed to locate vmd.exe: {e}"))?;
    if let Some(parent) = exe.parent()
        && parent
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("bin"))
        && let Some(grandparent) = parent.parent()
    {
        let gui = grandparent.join("vmd.exe");
        if gui.is_file() {
            return Ok(crate::state::normalize_path(&gui));
        }
    }
    Ok(crate::state::normalize_path(&exe))
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::path::{Path, PathBuf};
    use std::ptr::{null, null_mut};

    use super::{CONTEXT_MENU_LABEL, ExplorerContextMenuStatus, resolve_gui_exe_path};

    type Hkey = isize;
    const HKEY_CURRENT_USER: Hkey = 0x8000_0001u32 as Hkey;
    const KEY_READ: u32 = 0x0002_0019;
    const KEY_WRITE: u32 = 0x0002_0006;
    const REG_SZ: u32 = 1;
    const ERROR_SUCCESS: i32 = 0;
    const ERROR_FILE_NOT_FOUND: i32 = 2;
    const SHCNE_ASSOCCHANGED: i32 = 0x0800_0000;

    const FOLDER_KEY: &str = r"Software\Classes\Directory\shell\OpenWithVMD";
    const FOLDER_BG_KEY: &str = r"Software\Classes\Directory\Background\shell\OpenWithVMD";
    const DRIVE_KEY: &str = r"Software\Classes\Drive\shell\OpenWithVMD";
    const FILE_KEY: &str = r"Software\Classes\*\shell\OpenWithVMD";

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegCreateKeyExW(
            h_key: Hkey,
            lp_sub_key: *const u16,
            reserved: u32,
            lp_class: *const u16,
            dw_options: u32,
            sam_desired: u32,
            lp_security_attributes: *const c_void,
            phk_result: *mut Hkey,
            lpdw_disposition: *mut u32,
        ) -> i32;

        fn RegOpenKeyExW(
            h_key: Hkey,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut Hkey,
        ) -> i32;

        fn RegSetValueExW(
            h_key: Hkey,
            lp_value_name: *const u16,
            reserved: u32,
            dw_type: u32,
            lp_data: *const u8,
            cb_data: u32,
        ) -> i32;

        fn RegQueryValueExW(
            h_key: Hkey,
            lp_value_name: *const u16,
            lp_reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> i32;

        fn RegDeleteTreeW(h_key: Hkey, lp_sub_key: *const u16) -> i32;
        fn RegCloseKey(h_key: Hkey) -> i32;
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHChangeNotify(w_event_id: i32, u_flags: u32, dw_item1: *const c_void, dw_item2: *const c_void);
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn write_reg_sz(subkey: &str, value_name: Option<&str>, value: &str) -> Result<(), String> {
        let sub_w = to_wide(subkey);
        let mut hkey: Hkey = 0;
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                sub_w.as_ptr(),
                0,
                null(),
                0,
                KEY_WRITE,
                null(),
                &mut hkey,
                null_mut(),
            )
        };
        if status != ERROR_SUCCESS {
            return Err(format!("RegCreateKeyExW({subkey}) failed with code {status}"));
        }

        let val_name_w = value_name.map(to_wide);
        let val_name_ptr = val_name_w.as_ref().map_or(null(), |v| v.as_ptr());
        let data_w = to_wide(value);
        let cb_data = (data_w.len() * 2) as u32;

        let set_status = unsafe {
            RegSetValueExW(
                hkey,
                val_name_ptr,
                0,
                REG_SZ,
                data_w.as_ptr() as *const u8,
                cb_data,
            )
        };
        unsafe {
            RegCloseKey(hkey);
        }
        if set_status != ERROR_SUCCESS {
            return Err(format!("RegSetValueExW({subkey}) failed with code {set_status}"));
        }
        Ok(())
    }

    fn read_reg_sz(subkey: &str, value_name: Option<&str>) -> Option<String> {
        let sub_w = to_wide(subkey);
        let mut hkey: Hkey = 0;
        let status = unsafe {
            RegOpenKeyExW(HKEY_CURRENT_USER, sub_w.as_ptr(), 0, KEY_READ, &mut hkey)
        };
        if status != ERROR_SUCCESS {
            return None;
        }

        let val_name_w = value_name.map(to_wide);
        let val_name_ptr = val_name_w.as_ref().map_or(null(), |v| v.as_ptr());
        let mut reg_type: u32 = 0;
        let mut byte_len: u32 = 0;
        let probe = unsafe {
            RegQueryValueExW(
                hkey,
                val_name_ptr,
                null_mut(),
                &mut reg_type,
                null_mut(),
                &mut byte_len,
            )
        };
        if probe != ERROR_SUCCESS || byte_len < 2 {
            unsafe {
                RegCloseKey(hkey);
            }
            return None;
        }

        let mut buf: Vec<u16> = vec![0u16; (byte_len as usize).div_ceil(2)];
        let mut actual_bytes = (buf.len() * 2) as u32;
        let read = unsafe {
            RegQueryValueExW(
                hkey,
                val_name_ptr,
                null_mut(),
                &mut reg_type,
                buf.as_mut_ptr() as *mut u8,
                &mut actual_bytes,
            )
        };
        unsafe {
            RegCloseKey(hkey);
        }
        if read != ERROR_SUCCESS {
            return None;
        }
        let words = (actual_bytes as usize) / 2;
        let slice = &buf[..words.min(buf.len())];
        let trimmed = match slice.iter().position(|&c| c == 0) {
            Some(end) => &slice[..end],
            None => slice,
        };
        Some(String::from_utf16_lossy(trimmed))
    }

    fn delete_reg_tree(subkey: &str) -> Result<(), String> {
        let sub_w = to_wide(subkey);
        let status = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, sub_w.as_ptr()) };
        if status == ERROR_SUCCESS || status == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(format!("RegDeleteTreeW({subkey}) failed with code {status}"))
        }
    }

    fn notify_shell() {
        unsafe {
            SHChangeNotify(SHCNE_ASSOCCHANGED, 0, null(), null());
        }
    }

    pub fn status() -> ExplorerContextMenuStatus {
        let label = read_reg_sz(FOLDER_KEY, None);
        let command = read_reg_sz(&format!(r"{FOLDER_KEY}\command"), None);
        let registered = label.is_some() && command.is_some();
        ExplorerContextMenuStatus {
            supported: true,
            registered,
            label,
            command,
            windows_11_note: "On Windows 11, classic Explorer entries appear under \"Show more options\" or immediately via Shift+Right-Click.",
        }
    }

    pub fn register(explicit_exe: Option<&Path>) -> Result<PathBuf, String> {
        let exe = resolve_gui_exe_path(explicit_exe)?;
        let exe_str = exe.to_string_lossy().to_string();
        let icon = exe
            .parent()
            .map(|dir| dir.join("vmd.ico"))
            .filter(|ico| ico.is_file())
            .map(|ico| ico.to_string_lossy().to_string())
            .unwrap_or_else(|| format!("{exe_str},0"));

        let folder_cmd = format!("\"{exe_str}\" \"%V\"");
        let file_cmd = format!("\"{exe_str}\" \"%1\"");

        for key in [FOLDER_KEY, FOLDER_BG_KEY, DRIVE_KEY] {
            write_reg_sz(key, None, CONTEXT_MENU_LABEL)?;
            write_reg_sz(key, Some("Icon"), &icon)?;
            write_reg_sz(&format!(r"{key}\command"), None, &folder_cmd)?;
        }

        write_reg_sz(FILE_KEY, None, CONTEXT_MENU_LABEL)?;
        write_reg_sz(FILE_KEY, Some("Icon"), &icon)?;
        write_reg_sz(&format!(r"{FILE_KEY}\command"), None, &file_cmd)?;

        notify_shell();
        Ok(exe)
    }

    pub fn unregister() -> Result<(), String> {
        for key in [FOLDER_KEY, FOLDER_BG_KEY, DRIVE_KEY, FILE_KEY] {
            delete_reg_tree(key)?;
        }
        notify_shell();
        Ok(())
    }
}

#[cfg(not(windows))]
mod win {
    use std::path::{Path, PathBuf};

    use super::ExplorerContextMenuStatus;

    pub fn status() -> ExplorerContextMenuStatus {
        ExplorerContextMenuStatus {
            supported: false,
            registered: false,
            label: None,
            command: None,
            windows_11_note: "Windows Explorer context menu integration is only available on Windows.",
        }
    }

    pub fn register(_explicit_exe: Option<&Path>) -> Result<PathBuf, String> {
        Err("Windows Explorer context menu registration is only supported on Windows".to_string())
    }

    pub fn unregister() -> Result<(), String> {
        Err("Windows Explorer context menu registration is only supported on Windows".to_string())
    }
}

pub fn explorer_context_menu_status() -> ExplorerContextMenuStatus {
    win::status()
}

pub fn is_explorer_context_menu_registered() -> bool {
    win::status().registered
}

pub fn register_explorer_context_menu(explicit_exe: Option<&Path>) -> Result<PathBuf, String> {
    win::register(explicit_exe)
}

pub fn unregister_explorer_context_menu() -> Result<(), String> {
    win::unregister()
}
