//! Native Windows System Tray & Global Hotkey support for VMD.
//!
//! Lazily initialized on first minimize or global hotkey registration (0 ms cold-start cost
//! when disabled) with zero extra crates.
//! - Left-click / double-click tray icon -> restores VMD window (preserving maximized state)
//! - Right-click tray icon -> native popup menu ("Show VMD" / "Quit VMD")
//! - Optional global keyboard shortcut (`RegisterHotKey` / `WM_HOTKEY`) -> restores & focuses VMD
//!   from anywhere on the desktop (tray, minimized, or behind other windows)

/// Parsed, normalized representation of a Windows global hotkey chord.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalHotkeySpec {
    /// Win32 `MOD_*` bitmask (`MOD_ALT=1`, `MOD_CONTROL=2`, `MOD_SHIFT=4`, `MOD_WIN=8`).
    pub modifiers: u32,
    /// Win32 Virtual-Key code (`VK_*`).
    pub vk: u32,
    /// Canonical display string, e.g. `"Ctrl+Alt+V"`.
    pub canonical: String,
}

const MOD_ALT: u32 = 0x0001;
const MOD_CONTROL: u32 = 0x0002;
const MOD_SHIFT: u32 = 0x0004;
const MOD_WIN: u32 = 0x0008;

/// Built-in one-click global shortcut presets offered in Settings.
pub const GLOBAL_HOTKEY_PRESETS: &[(&str, &str)] = &[
    ("", "Off"),
    ("Ctrl+Alt+V", "Ctrl+Alt+V"),
    ("Ctrl+Alt+M", "Ctrl+Alt+M"),
    ("Ctrl+Shift+Space", "Ctrl+Shift+Space"),
    ("Alt+Space", "Alt+Space"),
];

/// Parses a human-readable shortcut specification such as `"Ctrl+Alt+V"`, `"Win+Shift+M"`,
/// or `"Ctrl+Alt+F12"`. Returns `Ok(None)` when empty / `"off"` / `"none"`.
pub fn parse_global_hotkey(spec: &str) -> Result<Option<GlobalHotkeySpec>, String> {
    let trimmed = spec.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("off")
        || trimmed.eq_ignore_ascii_case("none")
    {
        return Ok(None);
    }

    let mut modifiers = 0u32;
    let mut key_token: Option<(u32, String)> = None;

    for raw_part in trimmed.split('+') {
        let part = raw_part.trim();
        if part.is_empty() {
            continue;
        }
        let low = part.to_ascii_lowercase();
        match low.as_str() {
            "ctrl" | "control" => modifiers |= MOD_CONTROL,
            "alt" | "option" => modifiers |= MOD_ALT,
            "shift" => modifiers |= MOD_SHIFT,
            "win" | "super" | "meta" | "cmd" => modifiers |= MOD_WIN,
            _ => {
                if key_token.is_some() {
                    return Err(format!(
                        "Shortcut `{trimmed}` specifies multiple non-modifier keys"
                    ));
                }
                let parsed = parse_virtual_key(&low).ok_or_else(|| {
                    format!("Unsupported key `{part}` in shortcut `{trimmed}`")
                })?;
                key_token = Some(parsed);
            }
        }
    }

    if modifiers == 0 {
        return Err(
            "Global shortcut must include at least one modifier (Ctrl, Alt, Shift, or Win)"
                .to_string(),
        );
    }
    let Some((vk, key_label)) = key_token else {
        return Err("Global shortcut must include a key (e.g. Ctrl+Alt+V)".to_string());
    };

    let mut parts: Vec<String> = Vec::with_capacity(5);
    if modifiers & MOD_CONTROL != 0 {
        parts.push("Ctrl".to_string());
    }
    if modifiers & MOD_ALT != 0 {
        parts.push("Alt".to_string());
    }
    if modifiers & MOD_SHIFT != 0 {
        parts.push("Shift".to_string());
    }
    if modifiers & MOD_WIN != 0 {
        parts.push("Win".to_string());
    }
    parts.push(key_label);

    Ok(Some(GlobalHotkeySpec {
        modifiers,
        vk,
        canonical: parts.join("+"),
    }))
}

fn parse_virtual_key(low: &str) -> Option<(u32, String)> {
    let bytes = low.as_bytes();
    if bytes.len() == 1 {
        let b = bytes[0];
        if b.is_ascii_lowercase() {
            let upper = b.to_ascii_uppercase();
            return Some((upper as u32, (upper as char).to_string()));
        }
        if b.is_ascii_digit() {
            return Some((b as u32, (b as char).to_string()));
        }
        return match b as char {
            '`' | '~' => Some((0xC0, "`".to_string())),
            '-' => Some((0xBD, "-".to_string())),
            '=' => Some((0xBB, "=".to_string())),
            '[' => Some((0xDB, "[".to_string())),
            ']' => Some((0xDD, "]".to_string())),
            '\\' => Some((0xDC, "\\".to_string())),
            ';' => Some((0xBA, ";".to_string())),
            '\'' => Some((0xDE, "'".to_string())),
            ',' => Some((0xBC, ",".to_string())),
            '.' => Some((0xBE, ".".to_string())),
            '/' => Some((0xBF, "/".to_string())),
            _ => None,
        };
    }

    if let Some(num_str) = low.strip_prefix('f')
        && let Ok(n) = num_str.parse::<u32>()
        && (1..=24).contains(&n)
    {
        return Some((0x6F + n, format!("F{n}")));
    }

    match low {
        "space" | "spacebar" => Some((0x20, "Space".to_string())),
        "tab" => Some((0x09, "Tab".to_string())),
        "enter" | "return" => Some((0x0D, "Enter".to_string())),
        "backspace" => Some((0x08, "Backspace".to_string())),
        "esc" | "escape" => Some((0x1B, "Esc".to_string())),
        "up" => Some((0x26, "Up".to_string())),
        "down" => Some((0x28, "Down".to_string())),
        "left" => Some((0x25, "Left".to_string())),
        "right" => Some((0x27, "Right".to_string())),
        "home" => Some((0x24, "Home".to_string())),
        "end" => Some((0x23, "End".to_string())),
        "pageup" | "pgup" => Some((0x21, "PageUp".to_string())),
        "pagedown" | "pgdn" => Some((0x22, "PageDown".to_string())),
        "insert" | "ins" => Some((0x2D, "Insert".to_string())),
        "delete" | "del" => Some((0x2E, "Delete".to_string())),
        "backquote" | "tilde" | "grave" => Some((0xC0, "`".to_string())),
        "minus" => Some((0xBD, "-".to_string())),
        "equal" | "equals" => Some((0xBB, "=".to_string())),
        "slash" => Some((0xBF, "/".to_string())),
        "backslash" => Some((0xDC, "\\".to_string())),
        _ => None,
    }
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use std::sync::mpsc::{self, Sender};

    use super::parse_global_hotkey;

    const VMD_ICO_BYTES: &[u8] = include_bytes!("../assets/vmd.ico");

    const WM_USER: u32 = 0x0400;
    const WM_TRAYICON: u32 = WM_USER + 1;
    const WM_APP_SHOW_TRAY: u32 = WM_USER + 2;
    const WM_APP_REMOVE_TRAY: u32 = WM_USER + 3;
    const WM_APP_UPDATE_HOTKEY: u32 = WM_USER + 4;
    const WM_APP_SHUTDOWN: u32 = WM_USER + 5;
    const WM_HOTKEY: u32 = 0x0312;
    const WM_CLOSE: u32 = 0x0010;
    const WM_DESTROY: u32 = 0x0002;
    const WM_COMMAND: u32 = 0x0111;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_LBUTTONDBLCLK: u32 = 0x0203;
    const WM_RBUTTONUP: u32 = 0x0205;
    const WM_CONTEXTMENU: u32 = 0x007B;

    const SW_HIDE: i32 = 0;
    const SW_SHOWMAXIMIZED: i32 = 3;
    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;

    const MOD_NOREPEAT: u32 = 0x4000;
    const ID_GLOBAL_HOTKEY: i32 = 1;
    const ERROR_HOTKEY_ALREADY_REGISTERED: u32 = 1409;

    const NIF_MESSAGE: u32 = 0x0000_0001;
    const NIF_ICON: u32 = 0x0000_0002;
    const NIF_TIP: u32 = 0x0000_0004;
    const NIM_ADD: u32 = 0x0000_0000;
    const NIM_DELETE: u32 = 0x0000_0002;

    const MF_STRING: u32 = 0x0000_0000;
    const MF_SEPARATOR: u32 = 0x0000_0800;
    const TPM_RIGHTBUTTON: u32 = 0x0002;
    const TPM_BOTTOMALIGN: u32 = 0x0020;

    const ID_TRAY_SHOW: usize = 1001;
    const ID_TRAY_QUIT: usize = 1002;

    const IDI_APPLICATION: *const u16 = 32512 as *const u16;

    type Hwnd = *mut c_void;
    type Hinstance = *mut c_void;
    type Hicon = *mut c_void;
    type Hmenu = *mut c_void;

    struct HotkeyUpdateRequest {
        spec: Option<(u32, u32)>,
        reply: Sender<Result<(), String>>,
    }

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Msg {
        hwnd: Hwnd,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt: Point,
        lprivate: u32,
    }

    #[repr(C)]
    struct WndClassW {
        style: u32,
        lpfn_wnd_proc: Option<unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize>,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: Hinstance,
        h_icon: Hicon,
        h_cursor: *mut c_void,
        hbr_background: *mut c_void,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
    }

    #[repr(C)]
    struct NotifyIconDataW {
        cb_size: u32,
        h_wnd: Hwnd,
        u_id: u32,
        u_flags: u32,
        u_callback_message: u32,
        h_icon: Hicon,
        sz_tip: [u16; 128],
        dw_state: u32,
        dw_state_mask: u32,
        sz_info: [u16; 256],
        u_timeout_or_version: u32,
        sz_info_title: [u16; 64],
        dw_info_flags: u32,
        guid_item: [u8; 16],
        h_balloon_icon: Hicon,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(lp_module_name: *const u16) -> Hinstance;
        fn GetCurrentProcessId() -> u32;
        fn GetLastError() -> u32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClassW(lp_wnd_class: *const WndClassW) -> u16;
        fn CreateWindowExW(
            dw_ex_style: u32,
            lp_class_name: *const u16,
            lp_window_name: *const u16,
            dw_style: u32,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            h_wnd_parent: Hwnd,
            h_menu: Hmenu,
            h_instance: Hinstance,
            lp_param: *mut c_void,
        ) -> Hwnd;
        fn DefWindowProcW(h_wnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn GetMessageW(
            lp_msg: *mut Msg,
            h_wnd: Hwnd,
            w_msg_filter_min: u32,
            w_msg_filter_max: u32,
        ) -> i32;
        fn TranslateMessage(lp_msg: *const Msg) -> i32;
        fn DispatchMessageW(lp_msg: *const Msg) -> isize;
        fn PostMessageW(h_wnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> i32;
        fn ShowWindow(h_wnd: Hwnd, n_cmd_show: i32) -> i32;
        fn SetForegroundWindow(h_wnd: Hwnd) -> i32;
        fn AllowSetForegroundWindow(dw_process_id: u32) -> i32;
        fn IsIconic(h_wnd: Hwnd) -> i32;
        fn IsZoomed(h_wnd: Hwnd) -> i32;
        fn RegisterHotKey(h_wnd: Hwnd, id: i32, fs_modifiers: u32, vk: u32) -> i32;
        fn UnregisterHotKey(h_wnd: Hwnd, id: i32) -> i32;
        fn SetWindowPos(
            h_wnd: Hwnd,
            h_wnd_insert_after: Hwnd,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            u_flags: u32,
        ) -> i32;
        fn GetForegroundWindow() -> Hwnd;
        fn GetActiveWindow() -> Hwnd;
        fn IsWindow(h_wnd: Hwnd) -> i32;
        fn IsWindowVisible(h_wnd: Hwnd) -> i32;
        fn GetWindowThreadProcessId(h_wnd: Hwnd, lpdw_process_id: *mut u32) -> u32;
        fn EnumWindows(
            lp_enum_func: unsafe extern "system" fn(Hwnd, isize) -> i32,
            lparam: isize,
        ) -> i32;
        fn CreatePopupMenu() -> Hmenu;
        fn AppendMenuW(
            h_menu: Hmenu,
            u_flags: u32,
            u_id_new_item: usize,
            lp_new_item: *const u16,
        ) -> i32;
        fn SetMenuDefaultItem(h_menu: Hmenu, u_item: u32, f_by_pos: u32) -> i32;
        fn TrackPopupMenu(
            h_menu: Hmenu,
            u_flags: u32,
            x: i32,
            y: i32,
            n_reserved: i32,
            h_wnd: Hwnd,
            prc_rect: *const c_void,
        ) -> i32;
        fn DestroyMenu(h_menu: Hmenu) -> i32;
        fn GetCursorPos(lp_point: *mut Point) -> i32;
        fn LoadIconW(h_instance: Hinstance, lp_icon_name: *const u16) -> Hicon;
        fn CreateIconFromResourceEx(
            presbits: *const u8,
            dw_res_size: u32,
            f_icon: i32,
            dw_ver: u32,
            cx_desired: i32,
            cy_desired: i32,
            flags: u32,
        ) -> Hicon;
        fn GetSystemMetrics(n_index: i32) -> i32;
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn Shell_NotifyIconW(dw_message: u32, lp_data: *mut NotifyIconDataW) -> i32;
    }

    static TARGET_HWND: AtomicIsize = AtomicIsize::new(0);
    static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
    static TRAY_ICON: AtomicIsize = AtomicIsize::new(0);
    static WAS_MAXIMIZED: AtomicBool = AtomicBool::new(false);

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Loads the crisp embedded VMD icon from `assets/vmd.ico` (preferring the 32x32 entry).
    unsafe fn load_vmd_hicon() -> Hicon {
        let desired = unsafe { GetSystemMetrics(49) }.max(16); // SM_CXSMICON
        if VMD_ICO_BYTES.len() >= 22 {
            let count = u16::from_le_bytes([VMD_ICO_BYTES[4], VMD_ICO_BYTES[5]]) as usize;
            let mut best: Option<(i32, usize, usize)> = None;
            for i in 0..count {
                let entry_off = 6 + i * 16;
                if entry_off + 16 > VMD_ICO_BYTES.len() {
                    break;
                }
                let raw_w = VMD_ICO_BYTES[entry_off];
                let w = if raw_w == 0 { 256 } else { raw_w as i32 };
                let bytes_len = u32::from_le_bytes([
                    VMD_ICO_BYTES[entry_off + 8],
                    VMD_ICO_BYTES[entry_off + 9],
                    VMD_ICO_BYTES[entry_off + 10],
                    VMD_ICO_BYTES[entry_off + 11],
                ]) as usize;
                let data_off = u32::from_le_bytes([
                    VMD_ICO_BYTES[entry_off + 12],
                    VMD_ICO_BYTES[entry_off + 13],
                    VMD_ICO_BYTES[entry_off + 14],
                    VMD_ICO_BYTES[entry_off + 15],
                ]) as usize;
                if data_off + bytes_len <= VMD_ICO_BYTES.len() {
                    let diff = (w - desired).abs();
                    if best.is_none_or(|(best_diff, _, _)| diff < best_diff) {
                        best = Some((diff, data_off, bytes_len));
                    }
                }
            }
            if let Some((_, off, len)) = best {
                let icon = unsafe {
                    CreateIconFromResourceEx(
                        VMD_ICO_BYTES.as_ptr().add(off),
                        len as u32,
                        1,
                        0x0003_0000,
                        desired,
                        desired,
                        0,
                    )
                };
                if !icon.is_null() {
                    return icon;
                }
            }
        }
        unsafe { LoadIconW(null_mut(), IDI_APPLICATION) }
    }

    unsafe fn make_nid(tray_hwnd: Hwnd, icon: Hicon) -> NotifyIconDataW {
        let mut tip = [0u16; 128];
        for (i, ch) in "VMD — Click to restore".encode_utf16().take(127).enumerate() {
            tip[i] = ch;
        }
        NotifyIconDataW {
            cb_size: std::mem::size_of::<NotifyIconDataW>() as u32,
            h_wnd: tray_hwnd,
            u_id: 1,
            u_flags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            u_callback_message: WM_TRAYICON,
            h_icon: icon,
            sz_tip: tip,
            dw_state: 0,
            dw_state_mask: 0,
            sz_info: [0; 256],
            u_timeout_or_version: 0,
            sz_info_title: [0; 64],
            dw_info_flags: 0,
            guid_item: [0; 16],
            h_balloon_icon: null_mut(),
        }
    }

    /// Shows and focuses `target`, preserving its maximized state (`SW_SHOWMAXIMIZED`)
    /// instead of calling `SW_RESTORE` (which would un-maximize a maximized window).
    unsafe fn show_and_focus_window(target: Hwnd, focus: bool) {
        unsafe {
            let was_maximized =
                WAS_MAXIMIZED.swap(false, Ordering::SeqCst) || IsZoomed(target) != 0;
            if was_maximized {
                ShowWindow(target, SW_SHOWMAXIMIZED);
            } else if IsIconic(target) != 0 {
                ShowWindow(target, SW_RESTORE);
            } else if IsWindowVisible(target) == 0 {
                ShowWindow(target, SW_SHOW);
            }
            if focus {
                SetForegroundWindow(target);
            }
        }
    }

    unsafe fn restore_main_window(tray_hwnd: Hwnd) {
        let mut target = TARGET_HWND.load(Ordering::SeqCst) as Hwnd;
        if target.is_null() || unsafe { IsWindow(target) } == 0 {
            target = unsafe { find_main_window() };
            if !target.is_null() {
                TARGET_HWND.store(target as isize, Ordering::SeqCst);
            }
        }
        if !target.is_null() && unsafe { IsWindow(target) } != 0 {
            unsafe {
                show_and_focus_window(target, true);
            }
        }
        let icon = TRAY_ICON.load(Ordering::SeqCst) as Hicon;
        let mut nid = unsafe { make_nid(tray_hwnd, icon) };
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &mut nid);
        }
    }

    unsafe fn show_context_menu(tray_hwnd: Hwnd) {
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            let show_label = wide("Show VMD");
            let quit_label = wide("Quit VMD");
            AppendMenuW(menu, MF_STRING, ID_TRAY_SHOW, show_label.as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, ID_TRAY_QUIT, quit_label.as_ptr());
            SetMenuDefaultItem(menu, ID_TRAY_SHOW as u32, 0);

            let mut pt = Point { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            SetForegroundWindow(tray_hwnd);
            TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
                pt.x,
                pt.y,
                0,
                tray_hwnd,
                null(),
            );
            PostMessageW(tray_hwnd, 0, 0, 0);
            DestroyMenu(menu);
        }
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: Hwnd,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        match msg {
            WM_APP_SHOW_TRAY => {
                let icon = TRAY_ICON.load(Ordering::SeqCst) as Hicon;
                let mut nid = unsafe { make_nid(hwnd, icon) };
                unsafe {
                    Shell_NotifyIconW(NIM_ADD, &mut nid);
                }
                0
            }
            WM_APP_REMOVE_TRAY => {
                let icon = TRAY_ICON.load(Ordering::SeqCst) as Hicon;
                let mut nid = unsafe { make_nid(hwnd, icon) };
                unsafe {
                    Shell_NotifyIconW(NIM_DELETE, &mut nid);
                }
                0
            }
            WM_APP_UPDATE_HOTKEY => {
                if lparam != 0 {
                    let req = unsafe { Box::from_raw(lparam as *mut HotkeyUpdateRequest) };
                    unsafe {
                        let _ = UnregisterHotKey(hwnd, ID_GLOBAL_HOTKEY);
                    }
                    let res = match req.spec {
                        Some((mods, vk)) => {
                            let ok = unsafe {
                                RegisterHotKey(hwnd, ID_GLOBAL_HOTKEY, mods | MOD_NOREPEAT, vk)
                            };
                            if ok != 0 {
                                Ok(())
                            } else {
                                let err = unsafe { GetLastError() };
                                if err == ERROR_HOTKEY_ALREADY_REGISTERED {
                                    Err("Shortcut is already registered by another app".to_string())
                                } else {
                                    Err(format!("Failed to register global shortcut (error {err})"))
                                }
                            }
                        }
                        None => Ok(()),
                    };
                    let _ = req.reply.send(res);
                }
                0
            }
            WM_APP_SHUTDOWN => {
                let icon = TRAY_ICON.load(Ordering::SeqCst) as Hicon;
                let mut nid = unsafe { make_nid(hwnd, icon) };
                unsafe {
                    let _ = UnregisterHotKey(hwnd, ID_GLOBAL_HOTKEY);
                    Shell_NotifyIconW(NIM_DELETE, &mut nid);
                }
                0
            }
            WM_HOTKEY => {
                if wparam == ID_GLOBAL_HOTKEY as usize {
                    unsafe {
                        restore_main_window(hwnd);
                    }
                }
                0
            }
            WM_TRAYICON => {
                let event = (lparam & 0xFFFF) as u32;
                match event {
                    WM_LBUTTONUP | WM_LBUTTONDBLCLK => unsafe {
                        restore_main_window(hwnd);
                    },
                    WM_RBUTTONUP | WM_CONTEXTMENU => unsafe {
                        show_context_menu(hwnd);
                    },
                    _ => {}
                }
                0
            }
            WM_COMMAND => {
                let cmd_id = wparam & 0xFFFF;
                match cmd_id {
                    ID_TRAY_SHOW => unsafe {
                        restore_main_window(hwnd);
                    },
                    ID_TRAY_QUIT => {
                        let icon = TRAY_ICON.load(Ordering::SeqCst) as Hicon;
                        let mut nid = unsafe { make_nid(hwnd, icon) };
                        unsafe {
                            let _ = UnregisterHotKey(hwnd, ID_GLOBAL_HOTKEY);
                            Shell_NotifyIconW(NIM_DELETE, &mut nid);
                        }
                        let target = TARGET_HWND.load(Ordering::SeqCst) as Hwnd;
                        if !target.is_null() && unsafe { IsWindow(target) } != 0 {
                            unsafe {
                                ShowWindow(target, SW_SHOW);
                                PostMessageW(target, WM_CLOSE, 0, 0);
                            }
                        } else {
                            std::process::exit(0);
                        }
                    }
                    _ => {}
                }
                0
            }
            WM_DESTROY => {
                let icon = TRAY_ICON.load(Ordering::SeqCst) as Hicon;
                let mut nid = unsafe { make_nid(hwnd, icon) };
                unsafe {
                    let _ = UnregisterHotKey(hwnd, ID_GLOBAL_HOTKEY);
                    Shell_NotifyIconW(NIM_DELETE, &mut nid);
                }
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    fn ensure_tray_thread() -> Hwnd {
        static INIT: OnceLock<isize> = OnceLock::new();
        *INIT.get_or_init(|| {
            let (tx, rx): (Sender<isize>, _) = mpsc::channel();
            std::thread::Builder::new()
                .name("vmd-tray".to_string())
                .spawn(move || unsafe {
                    let hinstance = GetModuleHandleW(null());
                    let class_name = wide("VmdTrayWindowClass");
                    let wc = WndClassW {
                        style: 0,
                        lpfn_wnd_proc: Some(tray_wnd_proc),
                        cb_cls_extra: 0,
                        cb_wnd_extra: 0,
                        h_instance: hinstance,
                        h_icon: null_mut(),
                        h_cursor: null_mut(),
                        hbr_background: null_mut(),
                        lpsz_menu_name: null(),
                        lpsz_class_name: class_name.as_ptr(),
                    };
                    RegisterClassW(&wc);

                    let icon = load_vmd_hicon();
                    TRAY_ICON.store(icon as isize, Ordering::SeqCst);

                    let title = wide("VMD Tray");
                    let hwnd = CreateWindowExW(
                        0,
                        class_name.as_ptr(),
                        title.as_ptr(),
                        0,
                        0,
                        0,
                        0,
                        0,
                        null_mut(),
                        null_mut(),
                        hinstance,
                        null_mut(),
                    );
                    TRAY_HWND.store(hwnd as isize, Ordering::SeqCst);
                    let _ = tx.send(hwnd as isize);

                    let mut msg = std::mem::zeroed::<Msg>();
                    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                })
                .ok();
            rx.recv().unwrap_or(0)
        }) as Hwnd
    }

    unsafe extern "system" fn find_own_window_proc(hwnd: Hwnd, lparam: isize) -> i32 {
        unsafe {
            let tray_hwnd = TRAY_HWND.load(Ordering::SeqCst) as Hwnd;
            if hwnd == tray_hwnd || IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == GetCurrentProcessId() {
                let slot = &mut *(lparam as *mut Hwnd);
                *slot = hwnd;
                return 0; // stop enumeration
            }
            1
        }
    }

    unsafe fn find_main_window() -> Hwnd {
        unsafe {
            let my_pid = GetCurrentProcessId();
            for candidate in [GetActiveWindow(), GetForegroundWindow()] {
                if !candidate.is_null() {
                    let mut pid = 0u32;
                    GetWindowThreadProcessId(candidate, &mut pid);
                    if pid == my_pid && candidate != (TRAY_HWND.load(Ordering::SeqCst) as Hwnd) {
                        return candidate;
                    }
                }
            }
            let cached = TARGET_HWND.load(Ordering::SeqCst) as Hwnd;
            if !cached.is_null() && IsWindow(cached) != 0 {
                return cached;
            }
            let mut found: Hwnd = null_mut();
            EnumWindows(find_own_window_proc, &mut found as *mut Hwnd as isize);
            found
        }
    }

    /// Hides the VMD window into the Windows System Tray, remembering whether it was maximized.
    /// Returns `true` if the window was successfully minimized to the tray.
    pub fn minimize_to_tray() -> bool {
        let tray_hwnd = ensure_tray_thread();
        if tray_hwnd.is_null() {
            return false;
        }
        let main_hwnd = unsafe { find_main_window() };
        if main_hwnd.is_null() {
            return false;
        }
        TARGET_HWND.store(main_hwnd as isize, Ordering::SeqCst);
        let is_maximized = unsafe { IsZoomed(main_hwnd) } != 0;
        WAS_MAXIMIZED.store(is_maximized, Ordering::SeqCst);
        unsafe {
            PostMessageW(tray_hwnd, WM_APP_SHOW_TRAY, 0, 0);
            ShowWindow(main_hwnd, SW_HIDE);
        }
        true
    }

    /// Registers or unregisters the system-wide global hotkey to restore & focus VMD.
    /// Returns `Ok(Some(canonical))` when active, `Ok(None)` when disabled, or `Err(reason)`.
    pub fn set_global_hotkey(spec: &str) -> Result<Option<String>, String> {
        let parsed = parse_global_hotkey(spec)?;
        if parsed.is_none() && (TRAY_HWND.load(Ordering::SeqCst) as Hwnd).is_null() {
            // Avoid spawning the background tray thread at all when hotkey is disabled.
            return Ok(None);
        }

        // Cache the main window handle if visible so WM_HOTKEY always knows which window to show.
        let main_hwnd = unsafe { find_main_window() };
        if !main_hwnd.is_null() {
            TARGET_HWND.store(main_hwnd as isize, Ordering::SeqCst);
        }

        let tray_hwnd = ensure_tray_thread();
        if tray_hwnd.is_null() {
            return Err("Failed to initialize Windows hotkey message loop".to_string());
        }

        let (reply_tx, reply_rx) = mpsc::channel();
        let req = Box::new(HotkeyUpdateRequest {
            spec: parsed.as_ref().map(|s| (s.modifiers, s.vk)),
            reply: reply_tx,
        });
        let raw_ptr = Box::into_raw(req);
        let posted =
            unsafe { PostMessageW(tray_hwnd, WM_APP_UPDATE_HOTKEY, 0, raw_ptr as isize) };
        if posted == 0 {
            let _ = unsafe { Box::from_raw(raw_ptr) };
            return Err("Failed to dispatch global shortcut update".to_string());
        }

        match reply_rx.recv_timeout(std::time::Duration::from_secs(2)) {
            Ok(Ok(())) => Ok(parsed.map(|s| s.canonical)),
            Ok(Err(err)) => Err(err),
            Err(_) => Err("Timed out registering global shortcut".to_string()),
        }
    }

    /// Removes the tray icon (keeping any registered global hotkey active).
    pub fn cleanup_tray() {
        let tray_hwnd = TRAY_HWND.load(Ordering::SeqCst) as Hwnd;
        if !tray_hwnd.is_null() {
            unsafe {
                PostMessageW(tray_hwnd, WM_APP_REMOVE_TRAY, 0, 0);
            }
        }
    }

    /// Removes the tray icon AND unregisters any global hotkey on application exit.
    pub fn shutdown_tray() {
        let tray_hwnd = TRAY_HWND.load(Ordering::SeqCst) as Hwnd;
        if !tray_hwnd.is_null() {
            unsafe {
                PostMessageW(tray_hwnd, WM_APP_SHUTDOWN, 0, 0);
            }
        }
    }

    /// Restores the VMD window if hidden in the tray or minimized (preserving maximized state),
    /// and optionally brings it to the foreground.
    pub fn restore_or_focus_window(focus: bool) -> bool {
        let hwnd = unsafe { find_main_window() };
        if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 {
            return false;
        }
        TARGET_HWND.store(hwnd as isize, Ordering::SeqCst);
        unsafe {
            show_and_focus_window(hwnd, focus);
        }
        cleanup_tray();
        true
    }

    /// Toggles native Win32 Always-on-Top (`HWND_TOPMOST` / `HWND_NOTOPMOST`) for sidecar pinning.
    pub fn set_always_on_top(enabled: bool) -> bool {
        const HWND_TOPMOST: isize = -1;
        const HWND_NOTOPMOST: isize = -2;
        const SWP_NOSIZE: u32 = 0x0001;
        const SWP_NOMOVE: u32 = 0x0002;
        const SWP_NOACTIVATE: u32 = 0x0010;

        let hwnd = unsafe { find_main_window() };
        if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 {
            return false;
        }
        TARGET_HWND.store(hwnd as isize, Ordering::SeqCst);
        let insert_after = if enabled {
            HWND_TOPMOST as Hwnd
        } else {
            HWND_NOTOPMOST as Hwnd
        };
        unsafe {
            SetWindowPos(
                hwnd,
                insert_after,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            ) != 0
        }
    }

    /// Grants foreground activation permission to a running VMD instance before sending an IPC command.
    pub fn allow_foreground_process(pid: u32) {
        unsafe {
            let _ = AllowSetForegroundWindow(pid);
        }
    }
}

#[cfg(windows)]
pub use win::{
    allow_foreground_process, minimize_to_tray, restore_or_focus_window, set_always_on_top,
    set_global_hotkey, shutdown_tray,
};

#[cfg(not(windows))]
pub fn minimize_to_tray() -> bool {
    false
}

#[cfg(not(windows))]
pub fn set_global_hotkey(spec: &str) -> Result<Option<String>, String> {
    parse_global_hotkey(spec).map(|opt| opt.map(|s| s.canonical))
}

#[cfg(not(windows))]
pub fn shutdown_tray() {}

#[cfg(not(windows))]
pub fn restore_or_focus_window(_focus: bool) -> bool {
    false
}

#[cfg(not(windows))]
pub fn set_always_on_top(_enabled: bool) -> bool {
    false
}

#[cfg(not(windows))]
pub fn allow_foreground_process(_pid: u32) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_global_hotkeys_and_rejects_invalid_ones() {
        assert_eq!(parse_global_hotkey("").unwrap(), None);
        assert_eq!(parse_global_hotkey("off").unwrap(), None);
        assert_eq!(parse_global_hotkey("None").unwrap(), None);

        let v = parse_global_hotkey("ctrl + alt + v").unwrap().unwrap();
        assert_eq!(v.modifiers, MOD_CONTROL | MOD_ALT);
        assert_eq!(v.vk, b'V' as u32);
        assert_eq!(v.canonical, "Ctrl+Alt+V");

        let space = parse_global_hotkey("Shift+Ctrl+Space").unwrap().unwrap();
        assert_eq!(space.modifiers, MOD_CONTROL | MOD_SHIFT);
        assert_eq!(space.vk, 0x20);
        assert_eq!(space.canonical, "Ctrl+Shift+Space");

        let fn_key = parse_global_hotkey("Win+Alt+F12").unwrap().unwrap();
        assert_eq!(fn_key.modifiers, MOD_WIN | MOD_ALT);
        assert_eq!(fn_key.vk, 0x7B);
        assert_eq!(fn_key.canonical, "Alt+Win+F12");

        // Bare key without modifier must be rejected
        assert!(parse_global_hotkey("V").is_err());
        // Modifiers without key must be rejected
        assert!(parse_global_hotkey("Ctrl+Alt").is_err());
        // Unknown key must be rejected
        assert!(parse_global_hotkey("Ctrl+NotAKey").is_err());
    }
}
