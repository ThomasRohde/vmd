//! Pure-Rust Windows 11 `IExplorerCommand` COM DLL for "Open in VMD".
//!
//! Loaded out-of-process by Windows Explorer's COM surrogate (`dllhost.exe`) via the
//! sparse AppX manifest (`AppxManifest.xml`) so "Open in VMD" appears natively in the
//! Windows 11 modern right-click menu alongside VS Code, PowerToys, etc.

#![cfg(windows)]
#![allow(non_snake_case, non_camel_case_types)]

use std::ffi::c_void;
use std::ptr::{copy_nonoverlapping, null, null_mut};
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};

type HRESULT = i32;
type BOOL = i32;
type DWORD = u32;
type HMODULE = *mut c_void;
type HANDLE = *mut c_void;

const S_OK: HRESULT = 0;
const S_FALSE: HRESULT = 1;
const E_NOINTERFACE: HRESULT = 0x8000_4002u32 as i32;
const E_POINTER: HRESULT = 0x8000_4003u32 as i32;
const E_FAIL: HRESULT = 0x8000_4005u32 as i32;
const E_NOTIMPL: HRESULT = 0x8000_4001u32 as i32;
const E_OUTOFMEMORY: HRESULT = 0x8007_000Eu32 as i32;
const CLASS_E_NOAGGREGATION: HRESULT = 0x8004_0110u32 as i32;
const CLASS_E_CLASSNOTAVAILABLE: HRESULT = 0x8004_0111u32 as i32;

const DLL_PROCESS_ATTACH: DWORD = 1;
const SIGDN_FILESYSPATH: u32 = 0x8005_8000;
const ECS_ENABLED: u32 = 0;
const ECF_DEFAULT: u32 = 0;
const INVALID_FILE_ATTRIBUTES: DWORD = u32::MAX;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct GUID {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

// {E7A93B2C-6F41-4D8E-9A1B-5C3D2F8E1A04}
const CLSID_VMD_EXPLORER_COMMAND: GUID = GUID {
    data1: 0xE7A9_3B2C,
    data2: 0x6F41,
    data3: 0x4D8E,
    data4: [0x9A, 0x1B, 0x5C, 0x3D, 0x2F, 0x8E, 0x1A, 0x04],
};

// {00000000-0000-0000-C000-000000000046}
const IID_IUNKNOWN: GUID = GUID {
    data1: 0x0000_0000,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};

// {00000001-0000-0000-C000-000000000046}
const IID_ICLASSFACTORY: GUID = GUID {
    data1: 0x0000_0001,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};

// {A08CE4D0-FA25-44AB-B57C-C7B1C323E0B9}
const IID_IEXPLORERCOMMAND: GUID = GUID {
    data1: 0xA08C_E4D0,
    data2: 0xFA25,
    data3: 0x44AB,
    data4: [0xB5, 0x7C, 0xC7, 0xB1, 0xC3, 0x23, 0xE0, 0xB9],
};

static DLL_HMODULE: AtomicIsize = AtomicIsize::new(0);
static LIVE_OBJECTS: AtomicU32 = AtomicU32::new(0);
static SERVER_LOCKS: AtomicU32 = AtomicU32::new(0);

#[repr(C)]
struct STARTUPINFOW {
    cb: DWORD,
    lpReserved: *mut u16,
    lpDesktop: *mut u16,
    lpTitle: *mut u16,
    dwX: DWORD,
    dwY: DWORD,
    dwXSize: DWORD,
    dwYSize: DWORD,
    dwXCountChars: DWORD,
    dwYCountChars: DWORD,
    dwFillAttribute: DWORD,
    dwFlags: DWORD,
    wShowWindow: u16,
    cbReserved2: u16,
    lpReserved2: *mut u8,
    hStdInput: HANDLE,
    hStdOutput: HANDLE,
    hStdError: HANDLE,
}

#[repr(C)]
struct PROCESS_INFORMATION {
    hProcess: HANDLE,
    hThread: HANDLE,
    dwProcessId: DWORD,
    dwThreadId: DWORD,
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemAlloc(cb: usize) -> *mut c_void;
    fn CoTaskMemFree(pv: *mut c_void);
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn DisableThreadLibraryCalls(hLibModule: HMODULE) -> BOOL;
    fn GetModuleFileNameW(hModule: HMODULE, lpFilename: *mut u16, nSize: DWORD) -> DWORD;
    fn GetFileAttributesW(lpFileName: *const u16) -> DWORD;
    fn CreateProcessW(
        lpApplicationName: *const u16,
        lpCommandLine: *mut u16,
        lpProcessAttributes: *const c_void,
        lpThreadAttributes: *const c_void,
        bInheritHandles: BOOL,
        dwCreationFlags: DWORD,
        lpEnvironment: *const c_void,
        lpCurrentDirectory: *const u16,
        lpStartupInfo: *const STARTUPINFOW,
        lpProcessInformation: *mut PROCESS_INFORMATION,
    ) -> BOOL;
    fn CloseHandle(hObject: HANDLE) -> BOOL;
}

// ============================================================================
// Helpers
// ============================================================================

fn alloc_co_wide(units: &[u16]) -> Result<*mut u16, HRESULT> {
    let len_with_nul = units.len() + 1;
    let bytes = len_with_nul * std::mem::size_of::<u16>();
    let mem = unsafe { CoTaskMemAlloc(bytes) } as *mut u16;
    if mem.is_null() {
        return Err(E_OUTOFMEMORY);
    }
    unsafe {
        copy_nonoverlapping(units.as_ptr(), mem, units.len());
        *mem.add(units.len()) = 0;
    }
    Ok(mem)
}

fn alloc_co_str(s: &str) -> Result<*mut u16, HRESULT> {
    let units: Vec<u16> = s.encode_utf16().collect();
    alloc_co_wide(&units)
}

fn dll_directory_wide() -> Option<Vec<u16>> {
    let hmod = DLL_HMODULE.load(Ordering::Acquire) as HMODULE;
    let mut buf = vec![0u16; 1024];
    let len = unsafe { GetModuleFileNameW(hmod, buf.as_mut_ptr(), buf.len() as DWORD) } as usize;
    if len == 0 || len >= buf.len() {
        return None;
    }
    buf.truncate(len);
    let slash = buf.iter().rposition(|&c| c == b'\\' as u16 || c == b'/' as u16)?;
    buf.truncate(slash);
    Some(buf)
}

fn join_wide_path(dir: &[u16], file_ascii: &str) -> Vec<u16> {
    let mut out = Vec::with_capacity(dir.len() + 1 + file_ascii.len());
    out.extend_from_slice(dir);
    out.push(b'\\' as u16);
    out.extend(file_ascii.encode_utf16());
    out
}

fn file_exists_wide(path: &[u16]) -> bool {
    let mut nul = Vec::with_capacity(path.len() + 1);
    nul.extend_from_slice(path);
    nul.push(0);
    unsafe { GetFileAttributesW(nul.as_ptr()) != INVALID_FILE_ATTRIBUTES }
}

fn append_quoted_arg(cmd: &mut Vec<u16>, arg: &[u16]) {
    cmd.push(b'"' as u16);
    let mut backslashes = 0usize;
    for &ch in arg {
        if ch == b'\\' as u16 {
            backslashes += 1;
            cmd.push(ch);
        } else if ch == b'"' as u16 {
            for _ in 0..backslashes {
                cmd.push(b'\\' as u16);
            }
            cmd.push(b'\\' as u16);
            cmd.push(ch);
            backslashes = 0;
        } else {
            backslashes = 0;
            cmd.push(ch);
        }
    }
    // Escape trailing backslashes (e.g. `C:\`) so they do not escape the closing quote.
    for _ in 0..backslashes {
        cmd.push(b'\\' as u16);
    }
    cmd.push(b'"' as u16);
}

// Minimal COM vtable wrappers for IShellItemArray and IShellItem
#[repr(C)]
struct IShellItemVtbl {
    query_interface: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    bind_to_handler: usize,
    get_parent: usize,
    get_display_name: unsafe extern "system" fn(*mut c_void, u32, *mut *mut u16) -> HRESULT,
}

#[repr(C)]
struct IShellItem {
    vtbl: *const IShellItemVtbl,
}

#[repr(C)]
struct IShellItemArrayVtbl {
    query_interface: usize,
    add_ref: usize,
    release: usize,
    bind_to_handler: usize,
    get_property_store: usize,
    get_property_description_list: usize,
    get_attributes: usize,
    get_count: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    get_item_at: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
struct IShellItemArray {
    vtbl: *const IShellItemArrayVtbl,
}

unsafe fn extract_shell_paths(psi_item_array: *mut c_void) -> Vec<Vec<u16>> {
    let mut paths = Vec::new();
    if psi_item_array.is_null() {
        return paths;
    }
    let arr = psi_item_array as *const IShellItemArray;
    let vtbl = unsafe { &*(*arr).vtbl };
    let mut count: u32 = 0;
    if unsafe { (vtbl.get_count)(psi_item_array, &mut count) } != S_OK {
        return paths;
    }
    let max_items = count.min(32);
    for i in 0..max_items {
        let mut item_ptr: *mut c_void = null_mut();
        if unsafe { (vtbl.get_item_at)(psi_item_array, i, &mut item_ptr) } != S_OK
            || item_ptr.is_null()
        {
            continue;
        }
        let item = item_ptr as *const IShellItem;
        let item_vtbl = unsafe { &*(*item).vtbl };
        let mut name_ptr: *mut u16 = null_mut();
        if unsafe { (item_vtbl.get_display_name)(item_ptr, SIGDN_FILESYSPATH, &mut name_ptr) }
            == S_OK
            && !name_ptr.is_null()
        {
            let mut len = 0usize;
            while unsafe { *name_ptr.add(len) } != 0 {
                len += 1;
            }
            let slice = unsafe { std::slice::from_raw_parts(name_ptr, len) };
            if !slice.is_empty() {
                paths.push(slice.to_vec());
            }
            unsafe { CoTaskMemFree(name_ptr as *mut c_void) };
        }
        unsafe { (item_vtbl.release)(item_ptr) };
    }
    paths
}

// ============================================================================
// IExplorerCommand Implementation
// ============================================================================

#[repr(C)]
struct IExplorerCommandVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_title: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut u16) -> HRESULT,
    get_icon: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut u16) -> HRESULT,
    get_tooltip: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut u16) -> HRESULT,
    get_canonical_name: unsafe extern "system" fn(*mut c_void, *mut GUID) -> HRESULT,
    get_state: unsafe extern "system" fn(*mut c_void, *mut c_void, BOOL, *mut u32) -> HRESULT,
    invoke: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> HRESULT,
    get_flags: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    enum_sub_commands: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
struct VmdExplorerCommand {
    vtbl: *const IExplorerCommandVtbl,
    refs: AtomicU32,
}

static EXPLORER_CMD_VTBL: IExplorerCommandVtbl = IExplorerCommandVtbl {
    query_interface: cmd_query_interface,
    add_ref: cmd_add_ref,
    release: cmd_release,
    get_title: cmd_get_title,
    get_icon: cmd_get_icon,
    get_tooltip: cmd_get_tooltip,
    get_canonical_name: cmd_get_canonical_name,
    get_state: cmd_get_state,
    invoke: cmd_invoke,
    get_flags: cmd_get_flags,
    enum_sub_commands: cmd_enum_sub_commands,
};

impl VmdExplorerCommand {
    fn new_boxed() -> *mut Self {
        LIVE_OBJECTS.fetch_add(1, Ordering::AcqRel);
        Box::into_raw(Box::new(Self {
            vtbl: &EXPLORER_CMD_VTBL,
            refs: AtomicU32::new(1),
        }))
    }
}

unsafe extern "system" fn cmd_query_interface(
    this: *mut c_void,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if ppv.is_null() {
        return E_POINTER;
    }
    unsafe { *ppv = null_mut() };
    if riid.is_null() {
        return E_POINTER;
    }
    let iid = unsafe { *riid };
    if iid == IID_IUNKNOWN || iid == IID_IEXPLORERCOMMAND {
        unsafe { *ppv = this };
        unsafe { cmd_add_ref(this) };
        S_OK
    } else {
        E_NOINTERFACE
    }
}

unsafe extern "system" fn cmd_add_ref(this: *mut c_void) -> u32 {
    let obj = unsafe { &*(this as *const VmdExplorerCommand) };
    obj.refs.fetch_add(1, Ordering::Relaxed) + 1
}

unsafe extern "system" fn cmd_release(this: *mut c_void) -> u32 {
    let obj = unsafe { &*(this as *const VmdExplorerCommand) };
    let prev = obj.refs.fetch_sub(1, Ordering::Release);
    if prev == 1 {
        std::sync::atomic::fence(Ordering::Acquire);
        drop(unsafe { Box::from_raw(this as *mut VmdExplorerCommand) });
        LIVE_OBJECTS.fetch_sub(1, Ordering::AcqRel);
        0
    } else {
        prev - 1
    }
}

unsafe extern "system" fn cmd_get_title(
    _this: *mut c_void,
    _psi_item_array: *mut c_void,
    ppsz_name: *mut *mut u16,
) -> HRESULT {
    if ppsz_name.is_null() {
        return E_POINTER;
    }
    match alloc_co_str("Open in VMD") {
        Ok(ptr) => {
            unsafe { *ppsz_name = ptr };
            S_OK
        }
        Err(hr) => {
            unsafe { *ppsz_name = null_mut() };
            hr
        }
    }
}

unsafe extern "system" fn cmd_get_icon(
    _this: *mut c_void,
    _psi_item_array: *mut c_void,
    ppsz_icon: *mut *mut u16,
) -> HRESULT {
    if ppsz_icon.is_null() {
        return E_POINTER;
    }
    let Some(dir) = dll_directory_wide() else {
        unsafe { *ppsz_icon = null_mut() };
        return E_FAIL;
    };
    let ico = join_wide_path(&dir, "vmd.ico");
    let mut icon_spec = if file_exists_wide(&ico) {
        ico
    } else {
        join_wide_path(&dir, "vmd.exe")
    };
    icon_spec.extend(",0".encode_utf16());

    match alloc_co_wide(&icon_spec) {
        Ok(ptr) => {
            unsafe { *ppsz_icon = ptr };
            S_OK
        }
        Err(hr) => {
            unsafe { *ppsz_icon = null_mut() };
            hr
        }
    }
}

unsafe extern "system" fn cmd_get_tooltip(
    _this: *mut c_void,
    _psi_item_array: *mut c_void,
    ppsz_infotip: *mut *mut u16,
) -> HRESULT {
    if ppsz_infotip.is_null() {
        return E_POINTER;
    }
    match alloc_co_str("Open in VMD") {
        Ok(ptr) => {
            unsafe { *ppsz_infotip = ptr };
            S_OK
        }
        Err(hr) => {
            unsafe { *ppsz_infotip = null_mut() };
            hr
        }
    }
}

unsafe extern "system" fn cmd_get_canonical_name(
    _this: *mut c_void,
    pguid: *mut GUID,
) -> HRESULT {
    if pguid.is_null() {
        return E_POINTER;
    }
    unsafe { *pguid = CLSID_VMD_EXPLORER_COMMAND };
    S_OK
}

unsafe extern "system" fn cmd_get_state(
    _this: *mut c_void,
    _psi_item_array: *mut c_void,
    _ok_to_be_slow: BOOL,
    p_cmd_state: *mut u32,
) -> HRESULT {
    if p_cmd_state.is_null() {
        return E_POINTER;
    }
    unsafe { *p_cmd_state = ECS_ENABLED };
    S_OK
}

unsafe extern "system" fn cmd_invoke(
    _this: *mut c_void,
    psi_item_array: *mut c_void,
    _pbc: *mut c_void,
) -> HRESULT {
    let Some(dir) = dll_directory_wide() else {
        return E_FAIL;
    };
    let exe_path = join_wide_path(&dir, "vmd.exe");
    let mut exe_nul = exe_path.clone();
    exe_nul.push(0);

    let paths = unsafe { extract_shell_paths(psi_item_array) };

    let mut cmd_line = Vec::with_capacity(exe_path.len() + 260);
    append_quoted_arg(&mut cmd_line, &exe_path);
    for p in &paths {
        cmd_line.push(b' ' as u16);
        append_quoted_arg(&mut cmd_line, p);
    }
    cmd_line.push(0);

    let si = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as DWORD,
        lpReserved: null_mut(),
        lpDesktop: null_mut(),
        lpTitle: null_mut(),
        dwX: 0,
        dwY: 0,
        dwXSize: 0,
        dwYSize: 0,
        dwXCountChars: 0,
        dwYCountChars: 0,
        dwFillAttribute: 0,
        dwFlags: 0,
        wShowWindow: 0,
        cbReserved2: 0,
        lpReserved2: null_mut(),
        hStdInput: null_mut(),
        hStdOutput: null_mut(),
        hStdError: null_mut(),
    };
    let mut pi = PROCESS_INFORMATION {
        hProcess: null_mut(),
        hThread: null_mut(),
        dwProcessId: 0,
        dwThreadId: 0,
    };

    let ok = unsafe {
        CreateProcessW(
            exe_nul.as_ptr(),
            cmd_line.as_mut_ptr(),
            null(),
            null(),
            0,
            0,
            null(),
            null(),
            &si,
            &mut pi,
        )
    };
    if ok == 0 {
        return E_FAIL;
    }
    unsafe {
        if !pi.hThread.is_null() {
            CloseHandle(pi.hThread);
        }
        if !pi.hProcess.is_null() {
            CloseHandle(pi.hProcess);
        }
    }
    S_OK
}

unsafe extern "system" fn cmd_get_flags(_this: *mut c_void, p_flags: *mut u32) -> HRESULT {
    if p_flags.is_null() {
        return E_POINTER;
    }
    unsafe { *p_flags = ECF_DEFAULT };
    S_OK
}

unsafe extern "system" fn cmd_enum_sub_commands(
    _this: *mut c_void,
    pp_enum: *mut *mut c_void,
) -> HRESULT {
    if !pp_enum.is_null() {
        unsafe { *pp_enum = null_mut() };
    }
    E_NOTIMPL
}

// ============================================================================
// IClassFactory Implementation
// ============================================================================

#[repr(C)]
struct IClassFactoryVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    create_instance:
        unsafe extern "system" fn(*mut c_void, *mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    lock_server: unsafe extern "system" fn(*mut c_void, BOOL) -> HRESULT,
}

#[repr(C)]
struct VmdClassFactory {
    vtbl: *const IClassFactoryVtbl,
}

unsafe impl Sync for VmdClassFactory {}

static CLASS_FACTORY_VTBL: IClassFactoryVtbl = IClassFactoryVtbl {
    query_interface: cf_query_interface,
    add_ref: cf_add_ref,
    release: cf_release,
    create_instance: cf_create_instance,
    lock_server: cf_lock_server,
};

static CLASS_FACTORY: VmdClassFactory = VmdClassFactory {
    vtbl: &CLASS_FACTORY_VTBL,
};

unsafe extern "system" fn cf_query_interface(
    this: *mut c_void,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if ppv.is_null() {
        return E_POINTER;
    }
    unsafe { *ppv = null_mut() };
    if riid.is_null() {
        return E_POINTER;
    }
    let iid = unsafe { *riid };
    if iid == IID_IUNKNOWN || iid == IID_ICLASSFACTORY {
        unsafe { *ppv = this };
        S_OK
    } else {
        E_NOINTERFACE
    }
}

unsafe extern "system" fn cf_add_ref(_this: *mut c_void) -> u32 {
    2
}

unsafe extern "system" fn cf_release(_this: *mut c_void) -> u32 {
    1
}

unsafe extern "system" fn cf_create_instance(
    _this: *mut c_void,
    p_unk_outer: *mut c_void,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if ppv.is_null() {
        return E_POINTER;
    }
    unsafe { *ppv = null_mut() };
    if !p_unk_outer.is_null() {
        return CLASS_E_NOAGGREGATION;
    }
    let obj = VmdExplorerCommand::new_boxed() as *mut c_void;
    let hr = unsafe { cmd_query_interface(obj, riid, ppv) };
    unsafe { cmd_release(obj) };
    hr
}

unsafe extern "system" fn cf_lock_server(_this: *mut c_void, f_lock: BOOL) -> HRESULT {
    if f_lock != 0 {
        SERVER_LOCKS.fetch_add(1, Ordering::AcqRel);
    } else {
        SERVER_LOCKS.fetch_sub(1, Ordering::AcqRel);
    }
    S_OK
}

// ============================================================================
// DLL Exports
// ============================================================================

#[unsafe(no_mangle)]
pub extern "system" fn DllMain(
    hinst_dll: HMODULE,
    fdw_reason: DWORD,
    _lpv_reserved: *mut c_void,
) -> BOOL {
    if fdw_reason == DLL_PROCESS_ATTACH {
        DLL_HMODULE.store(hinst_dll as isize, Ordering::Release);
        unsafe { DisableThreadLibraryCalls(hinst_dll) };
    }
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if ppv.is_null() {
        return E_POINTER;
    }
    unsafe { *ppv = null_mut() };
    if rclsid.is_null() || riid.is_null() {
        return E_POINTER;
    }
    if unsafe { *rclsid } != CLSID_VMD_EXPLORER_COMMAND {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    unsafe {
        cf_query_interface(
            (&CLASS_FACTORY as *const VmdClassFactory) as *mut c_void,
            riid,
            ppv,
        )
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if LIVE_OBJECTS.load(Ordering::Acquire) == 0 && SERVER_LOCKS.load(Ordering::Acquire) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}
