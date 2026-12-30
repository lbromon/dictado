//! What can be chosen, in settings.txt next to the program.
use crate::{dir, models, wide, words};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::Mutex;
use windows_sys::Win32::System::Registry::*;

/// Languages dictated in, also those whose model is not here now.
static DICTATE: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// The one of them spoken now, or none: detect it.
static FIXED: Mutex<Option<String>> = Mutex::new(None);
/// Show the words while talking.
pub static LIVE: AtomicBool = AtomicBool::new(true);
pub static HISTORY: AtomicBool = AtomicBool::new(true);
/// Language of the interface: 0 as Windows, else 1 + index into words::LANGS.
pub static UI: AtomicUsize = AtomicUsize::new(0);

/// Those that can be: their model is installed.
pub fn dictated() -> Vec<String> {
    let on = DICTATE.lock().unwrap();
    models::available().into_iter().filter(|l| on.iter().any(|o| o == l)).map(String::from).collect()
}

pub fn fixed() -> Option<String> {
    let f = FIXED.lock().unwrap().clone();
    f.filter(|f| dictated().contains(f))
}

pub fn fix(lang: Option<String>) {
    *FIXED.lock().unwrap() = lang;
    save();
}

/// What the next dictation may be in.
pub fn expected() -> Vec<String> {
    fixed().map_or_else(dictated, |f| vec![f])
}

pub fn enable(lang: &str) {
    let mut on = DICTATE.lock().unwrap();
    if !on.iter().any(|l| l == lang) {
        on.push(lang.into());
    }
    drop(on);
    save();
}

/// On or off; the last one stays on.
pub fn toggle(lang: &str) {
    if !dictated().iter().any(|l| l == lang) {
        return enable(lang);
    }
    if dictated().len() > 1 {
        DICTATE.lock().unwrap().retain(|l| l != lang);
        save();
    }
}

/// After deleting a model.
pub fn keep_one() {
    if dictated().is_empty() {
        if let Some(l) = models::available().first() {
            enable(l);
        }
    }
}

pub fn load() {
    // the first time: Windows's own language, and English
    let own = words::locale().split('-').next().unwrap_or("en").to_string();
    *DICTATE.lock().unwrap() = models::available().into_iter().filter(|l| *l == own || *l == "en").map(String::from).collect();
    for l in std::fs::read_to_string(dir().join("settings.txt")).unwrap_or_default().lines() {
        let Some((k, v)) = l.split_once('=') else { continue };
        match k {
            "dictate" => *DICTATE.lock().unwrap() = v.split(',').map(String::from).collect(),
            "speaking" => *FIXED.lock().unwrap() = Some(v.to_string()).filter(|v| v != "auto"),
            "live" => LIVE.store(v != "0", SeqCst),
            "history" => HISTORY.store(v != "0", SeqCst),
            "interface" => UI.store(words::LANGS.iter().position(|l| l.0 == v).map_or(0, |i| i + 1), SeqCst),
            _ => {}
        }
    }
    keep_one();
}

pub fn save() {
    let ui = match UI.load(SeqCst) {
        0 => "auto",
        i => words::LANGS[i - 1].0,
    };
    let (live, history) = (LIVE.load(SeqCst) as u8, HISTORY.load(SeqCst) as u8);
    // apart: fixed() needs the list too
    let speaking = fixed().unwrap_or("auto".into());
    let dictate = DICTATE.lock().unwrap().join(",");
    let s = format!("dictate={dictate}\nspeaking={speaking}\nlive={live}\nhistory={history}\ninterface={ui}\n");
    if let Err(e) = std::fs::write(dir().join("settings.txt"), s) {
        crate::log(&format!("settings: {e}"));
    }
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

fn command() -> String {
    format!("\"{}\" --background", std::env::current_exe().unwrap_or_default().display())
}

/// Whether Windows starts this very copy at sign-in.
pub fn autostart() -> bool {
    let mut b = [0u16; 1024];
    let mut n = size_of_val(&b) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide("Dictado").as_ptr(), RRF_RT_REG_SZ, null_mut(), b.as_mut_ptr() as _, &mut n) };
    r == 0 && String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]).eq_ignore_ascii_case(&command())
}

pub fn set_autostart(on: bool) {
    let v = wide(&command());
    let (key, name) = (wide(RUN), wide("Dictado"));
    let r = unsafe {
        if on {
            RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, v.as_ptr() as _, 2 * v.len() as u32)
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr())
        }
    };
    if r != 0 {
        crate::log(&format!("autostart: error {r}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fixed_language_is_saved() {
        let m = &crate::packs::PACKS[0];
        std::fs::create_dir_all(dir().join("models")).unwrap();
        std::fs::write(m.path(), "").unwrap();
        *DICTATE.lock().unwrap() = vec!["en".into(), "es".into()];
        assert_eq!(expected(), ["en", "es"]);
        fix(Some("es".into()));
        *FIXED.lock().unwrap() = None;
        load();
        assert_eq!(expected(), ["es"]);
        // no longer among the chosen: detects again
        toggle("es");
        assert_eq!((fixed(), expected()), (None, vec!["en".to_string()]));
        std::fs::remove_file(m.path()).unwrap();
        std::fs::remove_file(dir().join("settings.txt")).unwrap();
    }
}
