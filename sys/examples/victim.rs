//! An ordinary app with one window, for the tests. Its title is its first argument.
fn main() { unsafe {
    use windows::{core::*, Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*}};
    unsafe extern "system" fn proc(h: HWND, m: u32, a: WPARAM, l: LPARAM) -> LRESULT { if m == WM_DESTROY { PostQuitMessage(0); } DefWindowProcW(h, m, a, l) }
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("Victim"), hbrBackground: HBRUSH(6 as _), ..Default::default() });
    let t: Vec<u16> = std::env::args().nth(1).unwrap_or("Victim".into()).encode_utf16().chain([0]).collect();
    let _ = CreateWindowExW(Default::default(), w!("Victim"), PCWSTR(t.as_ptr()), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 700, 200, 1000, 700, None, None, None, None);
    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).as_bool() { DispatchMessageW(&m); }
} }
