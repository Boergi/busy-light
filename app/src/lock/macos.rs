//! macOS: `CGSessionCopyCurrentDictionary()` beschreibt die Anmeldesitzung. Ist der
//! Bildschirm gesperrt, enthält sie `CGSSessionScreenIsLocked = true`; sonst fehlt der Schlüssel.

use super::LockDetector;
use std::ffi::{c_char, c_void};
use std::ptr;

type CfTypeRef = *const c_void;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGSessionCopyCurrentDictionary() -> CfTypeRef;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFStringCreateWithCString(alloc: CfTypeRef, s: *const c_char, encoding: u32) -> CfTypeRef;
    fn CFDictionaryGetValue(dict: CfTypeRef, key: CfTypeRef) -> CfTypeRef;
    fn CFGetTypeID(cf: CfTypeRef) -> usize;
    fn CFBooleanGetTypeID() -> usize;
    fn CFBooleanGetValue(b: CfTypeRef) -> u8;
    fn CFRelease(cf: CfTypeRef);
}

const UTF8: u32 = 0x0800_0100;
const KEY: &[u8] = b"CGSSessionScreenIsLocked\0";

pub struct SessionDetector;

impl LockDetector for SessionDetector {
    fn locked(&mut self) -> Result<bool, String> {
        let dict = unsafe { CGSessionCopyCurrentDictionary() };
        if dict.is_null() {
            return Err("keine Anmeldesitzung (CGSessionCopyCurrentDictionary)".into());
        }
        let key = unsafe { CFStringCreateWithCString(ptr::null(), KEY.as_ptr().cast(), UTF8) };
        let locked = if key.is_null() {
            false
        } else {
            // Der Wert gehört dem Dictionary (Get-Regel), wird also nicht freigegeben.
            let value = unsafe { CFDictionaryGetValue(dict, key) };
            let locked = !value.is_null()
                && unsafe { CFGetTypeID(value) == CFBooleanGetTypeID() }
                && unsafe { CFBooleanGetValue(value) } != 0;
            unsafe { CFRelease(key) };
            locked
        };
        unsafe { CFRelease(dict) };
        Ok(locked)
    }
}
