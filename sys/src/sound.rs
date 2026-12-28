//! Muting one program, the way the volume mixer does.
use crate::win::{exe_of, file_name, path_of};
use windows::{
    core::Interface,
    Win32::{Media::Audio::*, System::Com::*},
};

/// Call once on the thread that will use `mute`.
pub fn ready() { unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); } }

pub fn mute(exe: &str, on: bool) { unsafe { let _ = each(exe, on); } }

unsafe fn each(exe: &str, on: bool) -> windows::core::Result<()> {
    let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let outputs = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
    for d in 0..outputs.GetCount()? {
        let Ok(m) = outputs.Item(d).and_then(|o| o.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)) else { continue };
        let Ok(list) = m.GetSessionEnumerator() else { continue };
        for i in 0..list.GetCount().unwrap_or(0) {
            let Ok(s) = list.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            let pid = s.GetProcessId().unwrap_or(0);
            if pid == 0 || path_of(pid).map(|p| file_name(&p)).or_else(|| exe_of(pid)).as_deref() != Some(exe) { continue; }
            if let Ok(v) = s.cast::<ISimpleAudioVolume>() {
                if v.GetMute().is_ok_and(|now| now.as_bool() != on) { let _ = v.SetMute(on, std::ptr::null()); }
            }
        }
    }
    Ok(())
}
