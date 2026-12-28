//! Asking Windows things: which program a window belongs to, its icon, where games are, colors.
//!
//! Other processes are never opened; names come from the system's own process list.
use base64::Engine as _;
use std::{ffi::c_void, sync::{atomic::{AtomicBool, AtomicIsize, Ordering}, mpsc::Sender, OnceLock}};
use edgeless_core::{art, detect::App, update};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        Networking::WinHttp::*,
        Security::Cryptography::*,
        Storage::FileSystem::*,
        System::{Diagnostics::ToolHelp::*, LibraryLoader::GetModuleHandleW, Threading::{GetCurrentProcess, TerminateProcess}},
        UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub(crate) fn narrow(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
}

#[link(name = "ntdll")]
extern "system" {
    fn NtQuerySystemInformation(class: u32, info: *mut c_void, len: u32, ret: *mut u32) -> i32;
}
#[repr(C)]
struct ProcessIdInfo {
    pid: usize,
    len: u16,
    max: u16,
    buf: *mut u16,
}

/// Full path of a process' program, asked from Windows rather than from the process.
fn nt_path(pid: u32) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut info = ProcessIdInfo { pid: pid as usize, len: 0, max: 2046, buf: buf.as_mut_ptr() };
    let ok = unsafe { NtQuerySystemInformation(0x58, &mut info as *mut _ as _, size_of::<ProcessIdInfo>() as u32, std::ptr::null_mut()) } >= 0;
    (ok && info.len > 0).then(|| String::from_utf16_lossy(&buf[..info.len as usize / 2]))
}

/// "\Device\HarddiskVolume3\Games\x.exe" to "C:\Games\x.exe".
fn dos_path(nt: &str) -> String {
    let drives = unsafe { GetLogicalDrives() };
    for i in (0..26u8).filter(|i| drives & (1 << i) != 0) {
        let name = format!("{}:", (b'A' + i) as char);
        let mut buf = [0u16; 512];
        if unsafe { QueryDosDeviceW(PCWSTR(wide(&name).as_ptr()), Some(&mut buf)) } > 0 {
            let dev = narrow(&buf);
            if let Some(rest) = nt.strip_prefix(&dev).filter(|r| r.starts_with('\\')) {
                return name + rest;
            }
        }
    }
    nt.to_string()
}

pub fn path_of(pid: u32) -> Option<String> {
    nt_path(pid).map(|p| dos_path(&p))
}
pub fn file_name(path: &str) -> String {
    path.rsplit('\\').next().unwrap_or(path).to_lowercase()
}
/// The program's name from the process list, for the few whose path isn't given out.
pub fn exe_of(pid: u32) -> Option<String> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        let mut found = None;
        while more && found.is_none() {
            if e.th32ProcessID == pid { found = Some(narrow(&e.szExeFile).to_lowercase()); }
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
        found
    }
}

/// What a program is called and looks like, read from its file.
pub fn app(path: &str, title: &str) -> App {
    let file = path.rsplit('\\').next().unwrap_or(path);
    App { exe: file.to_lowercase(), name: edgeless_core::detect::name(description(path).as_deref(), title, file), path: path.into(), icon: icon(path, 128) }
}

/// The friendly name a program file carries.
fn description(path: &str) -> Option<String> {
    let p = wide(path);
    unsafe {
        let n = GetFileVersionInfoSizeW(PCWSTR(p.as_ptr()), None);
        if n == 0 {
            return None;
        }
        let mut data = vec![0u8; n as usize];
        GetFileVersionInfoW(PCWSTR(p.as_ptr()), None, n, data.as_mut_ptr() as _).ok()?;
        let (mut ptr, mut len) = (std::ptr::null_mut::<c_void>(), 0u32);
        if !VerQueryValueW(data.as_ptr() as _, w!("\\VarFileInfo\\Translation"), &mut ptr, &mut len).as_bool() || len < 4 {
            return None;
        }
        let t = *(ptr as *const [u16; 2]);
        let key = wide(&format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", t[0], t[1]));
        if !VerQueryValueW(data.as_ptr() as _, PCWSTR(key.as_ptr()), &mut ptr, &mut len).as_bool() || len < 2 {
            return None;
        }
        let s = narrow(std::slice::from_raw_parts(ptr as *const u16, len as usize)).trim().to_string();
        (!s.is_empty() && s.len() < 50).then_some(s)
    }
}

/// The program's icon as a PNG data URL, read from its file on disk.
pub fn icon(path: &str, size: i32) -> Option<String> {
    let mut name = [0u16; 260];
    let p = wide(path);
    if p.len() > 260 {
        return None;
    }
    name[..p.len()].copy_from_slice(&p);
    unsafe {
        let mut icons = [HICON::default()];
        if PrivateExtractIconsW(&name, 0, size, size, Some(&mut icons), None, 0) == 0 || icons[0].is_invalid() {
            return None;
        }
        let mut info = ICONINFO::default();
        let got = GetIconInfo(icons[0], &mut info);
        let _ = DestroyIcon(icons[0]);
        got.ok()?;
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size, biHeight: -size, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut px = vec![0u8; (size * size * 4) as usize];
        let dc = CreateCompatibleDC(None);
        let lines = GetDIBits(dc, info.hbmColor, 0, size as u32, Some(px.as_mut_ptr() as _), &mut bmi, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
        if lines == 0 {
            return None;
        }
        let opaque = px.chunks(4).all(|p| p[3] == 0);
        for p in px.chunks_mut(4) {
            p.swap(0, 2);
            if opaque {
                p[3] = 255;
            }
        }
        let mut out = vec![];
        let mut enc = png::Encoder::new(&mut out, size as u32, size as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().ok()?.write_image_data(&px).ok()?;
        Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(out)))
    }
}

/// Where games might be, from Windows' and the launchers' own records.
pub fn game_places() -> edgeless_core::games::Places {
    use winreg::{enums::*, RegKey};
    let (user, pc) = (RegKey::predef(HKEY_CURRENT_USER), RegKey::predef(HKEY_LOCAL_MACHINE));
    let drives = unsafe { GetLogicalDrives() };
    let roots = (0..26u8).filter(|i| drives & (1 << i) != 0).map(|i| format!("{}:\\", (b'A' + i) as char))
        .filter(|r| matches!(unsafe { GetDriveTypeW(PCWSTR(wide(r).as_ptr())) }, 2 | 3)) // removable or fixed, not network
        .map(Into::into).collect();
    let steam = steam_folders();
    let mut installed = vec![];
    const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    for (k, flag) in [(&pc, KEY_WOW64_64KEY), (&pc, KEY_WOW64_32KEY), (&user, 0)] {
        let Ok(all) = k.open_subkey_with_flags(UNINSTALL, KEY_READ | flag) else { continue };
        for one in all.enum_keys().flatten().filter_map(|n| all.open_subkey_with_flags(n, KEY_READ).ok()) {
            let get = |v: &str| one.get_value::<String, _>(v).unwrap_or_default().trim().trim_matches('"').to_string();
            let (name, dir) = (get("DisplayName"), get("InstallLocation"));
            if !name.is_empty() && !dir.is_empty() {
                installed.push((name, get("Publisher"), dir.into()));
            }
        }
    }
    let epic = std::env::var_os("ProgramData").map(|d| std::path::PathBuf::from(d).join(r"Epic\EpicGamesLauncher\Data\Manifests"));
    edgeless_core::games::Places { roots, steam, epic, installed }
}

/// Programs Windows has down as games, from the Game Bar's own records.
pub fn windows_games() -> Vec<String> {
    use winreg::{enums::*, RegKey};
    let Ok(all) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"System\GameConfigStore\Children") else { return vec![] };
    let names: Vec<String> = all.enum_keys().flatten().collect();
    names.iter().filter_map(|n| all.open_subkey(n).ok()?.get_value::<String, _>("MatchedExeFullPath").ok()).filter(|p| !p.is_empty()).collect()
}

// ---------------------------------------------------------------- the shortcut

static HIDDEN: AtomicIsize = AtomicIsize::new(0);
static PRESSED: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
/// Did Windows accept the shortcut? No means another program has it.
pub static HOTKEY_OK: AtomicBool = AtomicBool::new(true);
const SET_HOTKEY: u32 = WM_APP + 1;
/// From another copy of Edgeless, or from the installer. `installer.nsi` has the same number for QUIT.
const SHOW: u32 = WM_APP + 2;
const QUIT: u32 = WM_APP + 3;
type Asked = Box<dyn Fn(bool) + Send + Sync>;
static ASKED: OnceLock<Asked> = OnceLock::new();
/// What to do when asked to show the window (true) or to quit (false).
pub fn when_asked(f: impl Fn(bool) + Send + Sync + 'static) { let _ = ASKED.set(Box::new(f)); }

/// A window nobody sees, because Windows sends shortcuts to one. This is an ordinary shortcut
/// registration, not a keyboard hook.
pub fn listen(pressed: impl Fn() + Send + Sync + 'static) {
    let _ = PRESSED.set(Box::new(pressed));
    let (tx, ready): (Sender<()>, _) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let inst = GetModuleHandleW(None).unwrap_or_default();
        let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), lpszClassName: w!("EdgelessHidden"), ..Default::default() };
        RegisterClassW(&class);
        let h = CreateWindowExW(Default::default(), class.lpszClassName, w!(""), Default::default(), 0, 0, 0, 0, None, None, Some(inst.into()), None);
        // Running as administrator, Windows would keep these two away from normal programs, such as
        // the shortcut in the Start menu and the installer. They can do nothing else with it.
        if let Ok(h) = h { for m in [SHOW, QUIT] { let _ = ChangeWindowMessageFilterEx(h, m, MSGFLT_ALLOW, None); } }
        HIDDEN.store(h.map(|h| h.0 as isize).unwrap_or(0), Ordering::SeqCst);
        let _ = tx.send(());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    });
    let _ = ready.recv();
}
/// Sets the shortcut, and says whether Windows gave it to us.
pub fn set_hotkey(k: &edgeless_core::model::Hotkey) -> bool {
    let h = HIDDEN.load(Ordering::SeqCst);
    if h == 0 { return false; }
    let mods = [(k.alt, MOD_ALT), (k.ctrl, MOD_CONTROL), (k.shift, MOD_SHIFT), (k.win, MOD_WIN)].iter().filter(|m| m.0).fold(MOD_NOREPEAT.0, |a, m| a | m.1 .0);
    unsafe { SendMessageW(HWND(h as _), SET_HOTKEY, Some(WPARAM(mods as usize)), Some(LPARAM(if k.on { k.vk as isize } else { 0 }))); }
    HOTKEY_OK.load(Ordering::SeqCst)
}
unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        SET_HOTKEY => {
            let _ = UnregisterHotKey(Some(h), 1);
            let ok = lp.0 == 0 || RegisterHotKey(Some(h), 1, HOT_KEY_MODIFIERS(wp.0 as u32), lp.0 as u32).is_ok();
            HOTKEY_OK.store(ok, Ordering::SeqCst);
        }
        SHOW | QUIT => return LRESULT(ASKED.get().map(|f| f(msg == SHOW)).is_some() as isize),
        WM_HOTKEY => if let Some(f) = PRESSED.get() { f() },
        _ => return DefWindowProcW(h, msg, wp, lp),
    }
    LRESULT(0)
}

// ---------------------------------------------------------------- odds and ends

pub fn open(target: &str) -> bool {
    let t = wide(target);
    // By way of Explorer, so the browser doesn't become administrator along with Edgeless.
    if is_admin() { return unsafe { ShellExecuteW(None, w!("open"), w!("explorer.exe"), PCWSTR(t.as_ptr()), None, SW_SHOWNORMAL).0 as isize > 32 }; }
    unsafe { ShellExecuteW(None, w!("open"), PCWSTR(t.as_ptr()), PCWSTR::null(), None, SW_SHOWNORMAL).0 as isize > 32 }
}
/// Starts a second copy that Windows asks permission for. False if the user said no.
pub fn start_as_admin(args: &str) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let (exe, args) = (wide(&exe.display().to_string()), wide(args));
    unsafe { ShellExecuteW(None, w!("runas"), PCWSTR(exe.as_ptr()), PCWSTR(args.as_ptr()), None, SW_SHOWNORMAL).0 as isize > 32 }
}
fn other() -> Option<HWND> { unsafe { FindWindowW(w!("EdgelessHidden"), None).ok().filter(|h| !h.is_invalid()) } }
pub fn already_running() -> bool { other().is_some() }
/// Has the copy that's already running show its window. False if there's none, or it doesn't answer.
pub fn show_running() -> bool {
    let Some(h) = other() else { return false };
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
        let _ = AllowSetForegroundWindow(pid);
        // It may have only just started itself, and not be ready to be asked.
        for _ in 0..12 {
            let mut done = 0usize;
            if SendMessageTimeoutW(h, SHOW, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 1000, Some(&mut done)).0 != 0 && done == 1 { return true; }
            if !IsWindow(Some(h)).as_bool() { return false; }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }
    false
}

/// Gets a file over https with Windows' own networking, which follows its proxy settings.
/// `key` is sent as a bearer token, to SteamGridDB only. Redirects are followed by hand, so each
/// new address is held to the same list as the first.
pub fn fetch(url: &str, key: Option<&str>) -> Result<Vec<u8>, String> {
    let mut url = url.to_string();
    for _ in 0..6 {
        if !art::allowed(&url) { break; }
        match fetch_one(&url, key.filter(|_| art::takes_key(&url)), "art site")? {
            Got::File(b) => return Ok(b),
            Got::Moved(to) => match art::next_hop(&url, &to) { Some(u) => url = u, None => break },
            Got::Refused(code) => return Err(format!("The art site answered with an error ({code})")),
        }
    }
    Err("That address isn't one Edgeless gets pictures from".into())
}
/// The same for updates, which only ever come from GitHub and never carry a key.
pub fn fetch_update(url: &str) -> Result<Vec<u8>, String> {
    let mut url = url.to_string();
    for _ in 0..6 {
        if !update::allowed(&url) { break; }
        match fetch_one(&url, None, "update site")? {
            Got::File(b) => return Ok(b),
            Got::Moved(to) => url = to,
            Got::Refused(404) => return Err("There’s no published release to update to yet".into()),
            Got::Refused(code) => return Err(format!("GitHub answered with an error ({code}). Try again later.")),
        }
    }
    Err("That address isn't one Edgeless gets updates from".into())
}
enum Got { File(Vec<u8>), Moved(String), Refused(u32) }
fn fetch_one(url: &str, key: Option<&str>, site: &str) -> Result<Got, String> {
    struct Handle(*mut c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() { unsafe { let _ = WinHttpCloseHandle(self.0); } }
        }
    }
    let offline = || format!("Couldn’t reach the {site}. Check your internet connection.");
    let rest = url.strip_prefix("https://").ok_or("Only https is allowed")?;
    let at = rest.find(['/', '?']).unwrap_or(rest.len());
    let (host, path) = (wide(&rest[..at]), wide(if at == rest.len() { "/" } else { &rest[at..] }));
    let agent = wide(concat!("Edgeless/", env!("CARGO_PKG_VERSION")));
    unsafe {
        let s = Handle(WinHttpOpen(PCWSTR(agent.as_ptr()), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0));
        if s.0.is_null() { return Err(offline()); }
        let _ = WinHttpSetTimeouts(s.0, 6000, 6000, 8000, 12000);
        let c = Handle(WinHttpConnect(s.0, PCWSTR(host.as_ptr()), 443, 0));
        if c.0.is_null() { return Err(offline()); }
        let r = Handle(WinHttpOpenRequest(c.0, w!("GET"), PCWSTR(path.as_ptr()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE));
        if r.0.is_null() { return Err(offline()); }
        let never = WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes();
        WinHttpSetOption(Some(r.0 as _), WINHTTP_OPTION_REDIRECT_POLICY, Some(&never)).map_err(|_| offline())?;
        // Without a closing zero: the length goes along.
        let head: Option<Vec<u16>> = key.map(|k| format!("Authorization: Bearer {k}\r\n").encode_utf16().collect());
        WinHttpSendRequest(r.0, head.as_deref(), None, 0, 0, 0).map_err(|_| offline())?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(|_| offline())?;
        let (mut code, mut len) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut code as *mut _ as _), &mut len, std::ptr::null_mut()).map_err(|_| offline())?;
        if matches!(code, 301 | 302 | 303 | 307 | 308) {
            let mut to = [0u16; 4096];
            let mut bytes = size_of_val(&to) as u32;
            WinHttpQueryHeaders(r.0, WINHTTP_QUERY_LOCATION, PCWSTR::null(), Some(to.as_mut_ptr() as _), &mut bytes, std::ptr::null_mut()).map_err(|_| offline())?;
            return Ok(Got::Moved(narrow(&to)));
        }
        if code != 200 { return Ok(Got::Refused(code)); }
        let mut out = vec![];
        let mut buf = vec![0u8; 65536];
        loop {
            let mut n = 0u32;
            WinHttpReadData(r.0, buf.as_mut_ptr() as _, buf.len() as u32, &mut n).map_err(|_| offline())?;
            if n == 0 { return Ok(Got::File(out)); }
            out.extend_from_slice(&buf[..n as usize]);
            if out.len() > 30_000_000 { return Err("That download is too big".into()); }
        }
    }
}

/// Locks text to this Windows account (DPAPI): the saved bytes are no use on another PC or to
/// another user.
pub fn protect(plain: &[u8]) -> Option<Vec<u8>> { dpapi(plain, true) }
pub fn unprotect(locked: &[u8]) -> Option<Vec<u8>> { dpapi(locked, false) }
fn dpapi(data: &[u8], lock: bool) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if lock {
            CryptProtectData(&input, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        } else {
            CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData as _)));
        Some(v)
    }
}

/// Steam's folders, from its own entries in the registry. Empty if it isn't installed.
pub fn steam_folders() -> Vec<std::path::PathBuf> {
    use winreg::{enums::*, RegKey};
    let (user, pc) = (RegKey::predef(HKEY_CURRENT_USER), RegKey::predef(HKEY_LOCAL_MACHINE));
    [(&user, r"Software\Valve\Steam", "SteamPath"), (&pc, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath")].iter()
        .filter_map(|(k, p, v)| k.open_subkey(p).ok()?.get_value::<String, _>(v).ok()).map(std::path::PathBuf::from)
        .filter(|p| p.join("steamapps").is_dir()).collect()
}

/// Ends Edgeless at once. Everything that matters is already saved and put back by then.
pub fn end() -> ! {
    unsafe { let _ = TerminateProcess(GetCurrentProcess(), 0); }
    std::process::exit(0)
}

/// The local time as "2026-12-25 22-08-41", fit for a file name.
pub fn stamp() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:04}-{:02}-{:02} {:02}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub fn accent() -> Vec<String> {
    use winreg::{enums::*, RegKey};
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let hex = |c: &[u8]| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
    let palette = user.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent").and_then(|k| k.get_raw_value("AccentPalette")).map(|v| v.bytes.to_vec()).unwrap_or_default();
    if palette.len() >= 28 {
        return palette.chunks_exact(4).take(7).map(hex).collect();
    }
    // Without the shades, the color itself. Stored as blue, green, red.
    let one = user.open_subkey(r"Software\Microsoft\Windows\DWM").and_then(|k| k.get_value::<u32, _>("AccentColor")).unwrap_or(0xffd47800);
    vec![hex(&one.to_le_bytes())]
}
pub fn autostart() -> bool {
    winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(RUN).and_then(|k| k.get_value::<String, _>("Edgeless")).is_ok()
}
pub fn set_autostart(on: bool) -> Result<(), String> {
    let (k, _) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).create_subkey(RUN).map_err(|e| e.to_string())?;
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        k.set_value("Edgeless", &format!("\"{}\" --hidden", exe.display())).map_err(|e| e.to_string())
    } else {
        k.delete_value("Edgeless").or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }).map_err(|e| e.to_string())
    }
}
pub fn is_admin() -> bool {
    #[cfg(debug_assertions)] // for trying the other case where everything runs as administrator
    if std::env::var_os("EDGELESS_TEST_NORMAL").is_some() { return false; }
    unsafe { IsUserAnAdmin().as_bool() }
}
