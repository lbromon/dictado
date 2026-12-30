//! Puts text where the cursor is, through the clipboard, and gives the clipboard back.
use crate::hotkey::{held, send};
use std::ptr::null_mut;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

const CF_UNICODETEXT: u32 = 13;
/// Slow programs read the clipboard well after Ctrl+V.
const GIVE_BACK: Duration = Duration::from_millis(700);
const MAX_SAVED: usize = 64 << 20;

struct Clipboard;
impl Clipboard {
    fn open() -> Option<Clipboard> {
        for _ in 0..40 {
            if unsafe { OpenClipboard(null_mut()) } != 0 {
                return Some(Clipboard);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        None
    }
}
impl Drop for Clipboard {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

unsafe fn put(format: u32, bytes: &[u8]) -> bool {
    let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1));
    if h.is_null() {
        return false;
    }
    let p = GlobalLock(h) as *mut u8;
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
    GlobalUnlock(h);
    if SetClipboardData(format, h).is_null() {
        GlobalFree(h);
        return false;
    }
    true
}

/// Everything that is plain memory; the handle formats (bitmaps, metafiles, private ones) have a plain twin or can't be copied.
unsafe fn save() -> Vec<(u32, Vec<u8>)> {
    let (mut out, mut total, mut f) = (Vec::new(), 0, 0);
    loop {
        f = EnumClipboardFormats(f);
        if f == 0 {
            return out;
        }
        if matches!(f, 2 | 3 | 9 | 14 | 0x80..=0x8E | 0x200..=0x3FF) {
            continue;
        }
        let h = GetClipboardData(f);
        let n = if h.is_null() { 0 } else { GlobalSize(h) };
        if n == 0 || total + n > MAX_SAVED {
            continue;
        }
        let p = GlobalLock(h) as *const u8;
        if !p.is_null() {
            out.push((f, std::slice::from_raw_parts(p, n).to_vec()));
            total += n;
            GlobalUnlock(h);
        }
    }
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// `passing`: keep it out of the Win+V history and of clipboard managers.
fn set_text(text: &str, passing: bool) -> bool {
    let Some(_c) = Clipboard::open() else { return false };
    unsafe {
        EmptyClipboard();
        if passing {
            for name in ["ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"] {
                put(RegisterClipboardFormatW(crate::wide(name).as_ptr()), &[0; 4]);
            }
        }
        put(CF_UNICODETEXT, &utf16(&text.replace('\n', "\r\n")))
    }
}

pub fn copy(text: &str) {
    set_text(text, false);
}

/// Ctrl+V only works once the keys of the shortcut are up.
fn wait_for_release() {
    let keys = [VK_LCONTROL, VK_RCONTROL, VK_LWIN, VK_RWIN, VK_LSHIFT, VK_RSHIFT, VK_LMENU, VK_RMENU];
    let t = Instant::now();
    while keys.iter().any(|&k| held(k)) {
        if t.elapsed() > Duration::from_secs(2) {
            send(&keys.iter().filter(|&&k| held(k)).map(|&k| (k, false)).collect::<Vec<_>>());
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn paste(text: &str) -> Result<(), String> {
    wait_for_release();
    let saved = {
        let _c = Clipboard::open().ok_or("the clipboard is busy")?;
        unsafe { save() }
    };
    if !set_text(text, true) {
        return Err("the clipboard is busy".into());
    }
    let ours = unsafe { GetClipboardSequenceNumber() };
    send(&[(VK_LCONTROL, true), (VK_V, true), (VK_V, false), (VK_LCONTROL, false)]);
    std::thread::sleep(GIVE_BACK);
    // Somebody copied something meanwhile: theirs stays.
    if unsafe { GetClipboardSequenceNumber() } == ours {
        if let Some(_c) = Clipboard::open() {
            unsafe {
                EmptyClipboard();
                for (f, b) in &saved {
                    put(*f, b);
                }
            }
        }
    }
    Ok(())
}
