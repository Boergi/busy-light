//! CoreAudio, ohne Mikrofon-Berechtigung (es werden keine Audiodaten gelesen).
//!
//! Ab macOS 14 führt CoreAudio eine Liste der Prozesse, die Audio benutzen
//! (`kAudioHardwarePropertyProcessObjectList`). Ein Prozess mit
//! `kAudioProcessPropertyIsRunningInput == 1` nimmt gerade auf; PID und Bundle-ID
//! verraten, welche App das ist. Auf älteren Systemen bleibt nur
//! `kAudioDevicePropertyDeviceIsRunningSomewhere`: Das Mikrofon läuft, App unbekannt.

use super::{MicDetector, MicUser};
use std::ffi::{c_char, c_void, CStr};
use std::mem::size_of;
use std::ptr;

type AudioObjectId = u32;
type OsStatus = i32;
type CfStringRef = *const c_void;

#[repr(C)]
struct PropertyAddress {
    selector: u32,
    scope: u32,
    element: u32,
}

#[link(name = "CoreAudio", kind = "framework")]
extern "C" {
    fn AudioObjectGetPropertyDataSize(
        object: AudioObjectId,
        address: *const PropertyAddress,
        qualifier_size: u32,
        qualifier: *const c_void,
        out_size: *mut u32,
    ) -> OsStatus;

    fn AudioObjectGetPropertyData(
        object: AudioObjectId,
        address: *const PropertyAddress,
        qualifier_size: u32,
        qualifier: *const c_void,
        io_size: *mut u32,
        out_data: *mut c_void,
    ) -> OsStatus;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFStringGetCString(s: CfStringRef, buf: *mut c_char, size: isize, encoding: u32) -> u8;
    fn CFRelease(cf: *const c_void);
}

extern "C" {
    // libproc (libSystem)
    fn proc_name(pid: i32, buffer: *mut c_void, size: u32) -> i32;
}

const fn fourcc(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}

const SYSTEM_OBJECT: AudioObjectId = 1;
const ELEMENT_MAIN: u32 = 0;
const SCOPE_GLOBAL: u32 = fourcc(b"glob");
const SCOPE_INPUT: u32 = fourcc(b"inpt");
const HARDWARE_DEVICES: u32 = fourcc(b"dev#");
const HARDWARE_PROCESSES: u32 = fourcc(b"prs#");
const DEVICE_STREAMS: u32 = fourcc(b"stm#");
const DEVICE_RUNNING_SOMEWHERE: u32 = fourcc(b"gone");
const PROCESS_PID: u32 = fourcc(b"ppid");
const PROCESS_BUNDLE_ID: u32 = fourcc(b"pbid");
const PROCESS_RUNNING_INPUT: u32 = fourcc(b"piri");
const UTF8: u32 = 0x0800_0100;

fn address(selector: u32, scope: u32) -> PropertyAddress {
    PropertyAddress {
        selector,
        scope,
        element: ELEMENT_MAIN,
    }
}

fn data_size(object: AudioObjectId, addr: &PropertyAddress) -> Result<u32, OsStatus> {
    let mut size = 0u32;
    // SAFETY: gültige Zeiger auf lokale Variablen, kein Qualifier.
    let status = unsafe { AudioObjectGetPropertyDataSize(object, addr, 0, ptr::null(), &mut size) };
    if status == 0 {
        Ok(size)
    } else {
        Err(status)
    }
}

/// Liste von Objekt-IDs (Geräte oder Prozesse) des Systemobjekts.
fn object_list(selector: u32) -> Result<Vec<AudioObjectId>, OsStatus> {
    let addr = address(selector, SCOPE_GLOBAL);
    let mut size = data_size(SYSTEM_OBJECT, &addr)?;
    let mut ids: Vec<AudioObjectId> = vec![0; size as usize / size_of::<AudioObjectId>()];
    // SAFETY: Puffer ist mindestens `size` Bytes groß.
    let status = unsafe {
        AudioObjectGetPropertyData(
            SYSTEM_OBJECT,
            &addr,
            0,
            ptr::null(),
            &mut size,
            ids.as_mut_ptr().cast(),
        )
    };
    if status != 0 {
        return Err(status);
    }
    ids.truncate(size as usize / size_of::<AudioObjectId>());
    Ok(ids)
}

/// 32-Bit-Eigenschaft lesen (UInt32 oder pid_t).
fn get_u32(object: AudioObjectId, selector: u32, scope: u32) -> Option<u32> {
    let addr = address(selector, scope);
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: `value` ist 4 Bytes groß, `size` passt dazu.
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            &addr,
            0,
            ptr::null(),
            &mut size,
            (&mut value as *mut u32).cast(),
        )
    };
    (status == 0).then_some(value)
}

fn bundle_id(process: AudioObjectId) -> String {
    let addr = address(PROCESS_BUNDLE_ID, SCOPE_GLOBAL);
    let mut s: CfStringRef = ptr::null();
    let mut size = size_of::<CfStringRef>() as u32;
    // SAFETY: CoreAudio schreibt eine CFStringRef, die wir besitzen und freigeben.
    let status = unsafe {
        AudioObjectGetPropertyData(
            process,
            &addr,
            0,
            ptr::null(),
            &mut size,
            (&mut s as *mut CfStringRef).cast(),
        )
    };
    if status != 0 || s.is_null() {
        return String::new();
    }
    let mut buf = [0 as c_char; 256];
    // SAFETY: `s` ist eine gültige CFString, `buf` hat die angegebene Länge.
    let ok = unsafe { CFStringGetCString(s, buf.as_mut_ptr(), buf.len() as isize, UTF8) };
    // SAFETY: wir besitzen `s` (Copy-Semantik der Eigenschaft).
    unsafe { CFRelease(s) };
    if ok == 0 {
        return String::new();
    }
    // SAFETY: CFStringGetCString hat einen nullterminierten String geschrieben.
    unsafe { CStr::from_ptr(buf.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

fn process_name(pid: i32) -> String {
    let mut buf = [0u8; 256];
    // SAFETY: `buf` hat die angegebene Länge, proc_name schreibt höchstens so viel.
    let len = unsafe { proc_name(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf8_lossy(&buf[..len as usize]).into_owned()
}

/// macOS 14+: alle Prozesse, die gerade aufnehmen. `Err`, wenn das System die Liste nicht kennt.
fn recording_processes() -> Result<Vec<MicUser>, OsStatus> {
    Ok(object_list(HARDWARE_PROCESSES)?
        .into_iter()
        .filter(|&p| get_u32(p, PROCESS_RUNNING_INPUT, SCOPE_GLOBAL).is_some_and(|v| v != 0))
        .map(|p| {
            let pid = get_u32(p, PROCESS_PID, SCOPE_GLOBAL).map_or(-1, |v| v as i32);
            let id = bundle_id(p);
            let mut name = if pid > 0 {
                process_name(pid)
            } else {
                String::new()
            };
            if name.is_empty() {
                name = id.clone();
            }
            if name.is_empty() && pid > 0 {
                name = format!("PID {pid}");
            }
            MicUser { name, id }
        })
        .collect())
}

/// Vor macOS 14: läuft irgendein Eingabegerät?
fn any_input_running() -> Result<bool, String> {
    let devices =
        object_list(HARDWARE_DEVICES).map_err(|s| format!("CoreAudio Geräteliste: {s}"))?;
    Ok(devices.into_iter().any(|d| {
        data_size(d, &address(DEVICE_STREAMS, SCOPE_INPUT)).is_ok_and(|s| s > 0)
            && get_u32(d, DEVICE_RUNNING_SOMEWHERE, SCOPE_GLOBAL).is_some_and(|v| v != 0)
    }))
}

pub struct CoreAudioDetector;

impl MicDetector for CoreAudioDetector {
    fn users(&mut self) -> Result<Vec<MicUser>, String> {
        match recording_processes() {
            Ok(users) => Ok(users),
            Err(_) => Ok(if any_input_running()? {
                vec![MicUser::unknown()]
            } else {
                Vec::new()
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Auf macOS 14+ muss die Prozessliste lesbar sein, sonst greift nur der Rückfall ohne App-Namen.
    #[test]
    fn process_list_readable() {
        let list =
            object_list(HARDWARE_PROCESSES).expect("kAudioHardwarePropertyProcessObjectList");
        let named = list
            .iter()
            .filter(|&&p| {
                get_u32(p, PROCESS_PID, SCOPE_GLOBAL)
                    .is_some_and(|pid| !process_name(pid as i32).is_empty())
            })
            .count();
        eprintln!(
            "{} Audio-Prozesse, {} mit Namen, z. B. {:?}",
            list.len(),
            named,
            list.iter()
                .take(5)
                .map(|&p| (
                    bundle_id(p),
                    get_u32(p, PROCESS_PID, SCOPE_GLOBAL).map(|x| process_name(x as i32))
                ))
                .collect::<Vec<_>>()
        );
        assert!(named > 0);
    }
}
