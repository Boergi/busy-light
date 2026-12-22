//! Windows: Ist der Bildschirm gesperrt, liegt die Eingabe auf dem Desktop "Winlogon".
//! Ein normaler Prozess darf den dann nicht öffnen (`OpenInputDesktop` schlägt fehl);
//! gelingt es doch, muss der Name des Eingabe-Desktops "Default" sein.

use super::LockDetector;
use std::ffi::c_void;
use windows_sys::Win32::System::StationsAndDesktops::{
    CloseDesktop, GetUserObjectInformationW, OpenInputDesktop, DESKTOP_READOBJECTS, UOI_NAME,
};

pub struct InputDesktopDetector;

impl LockDetector for InputDesktopDetector {
    fn locked(&mut self) -> Result<bool, String> {
        let desk = unsafe { OpenInputDesktop(0, 0, DESKTOP_READOBJECTS) };
        if desk.is_null() {
            return Ok(true);
        }
        let mut buf = [0u16; 256];
        let mut needed = 0u32;
        let ok = unsafe {
            GetUserObjectInformationW(
                desk,
                UOI_NAME,
                buf.as_mut_ptr().cast::<c_void>(),
                (buf.len() * 2) as u32,
                &mut needed,
            )
        };
        unsafe { CloseDesktop(desk) };
        if ok == 0 {
            return Err("Name des Eingabe-Desktops nicht lesbar".into());
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let name = String::from_utf16_lossy(&buf[..len]);
        Ok(!name.eq_ignore_ascii_case("Default"))
    }
}
