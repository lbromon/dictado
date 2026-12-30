//! The speech models on this PC: which there are, downloading and deleting them.
use crate::packs::{LANGS, PACKS, REVISION};
use crate::{dir, log, settings, wide};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::Security::Cryptography::*;

pub struct Pack {
    pub file: &'static str,
    pub size: usize,
    pub sha: &'static str,
    pub langs: &'static [&'static str],
}

impl Pack {
    pub fn path(&self) -> PathBuf {
        dir().join("models").join(format!("{}.tzf", self.file))
    }

    pub fn names(&self) -> String {
        self.langs.iter().map(|l| name(l)).collect::<Vec<_>>().join(", ")
    }
}

pub fn name(code: &str) -> &'static str {
    LANGS.iter().find(|l| l.0 == code).map_or("", |l| l.1)
}

/// "ES", also for variants ("ZH" for zh-Hans).
pub fn short(code: &str) -> String {
    code.split(['-', '_']).next().unwrap_or(code).to_uppercase()
}

pub fn rtl(code: &str) -> bool {
    matches!(code, "ar" | "fa" | "he" | "ur" | "ku-Sorani")
}

/// Written without spaces between sentences.
pub fn spaceless(code: &str) -> bool {
    matches!(code, "zh-Hans" | "zh-Hant" | "yue" | "ja" | "th" | "lo" | "my" | "km")
}

pub fn installed() -> Vec<&'static Pack> {
    PACKS.iter().filter(|p| p.path().exists()).collect()
}

/// Languages the installed models understand, in the order of LANGS.
pub fn available() -> Vec<&'static str> {
    let packs = installed();
    LANGS.iter().map(|l| l.0).filter(|l| packs.iter().any(|p| p.langs.contains(l))).collect()
}

/// The fewest models for these languages: only those take up memory.
pub fn needed(langs: &[String], packs: &[&'static Pack]) -> Vec<&'static Pack> {
    let mut left: Vec<&str> = langs.iter().map(String::as_str).collect();
    let mut out = Vec::new();
    while !left.is_empty() {
        let covers = |p: &Pack| left.iter().filter(|l| p.langs.contains(l)).count();
        // the first of the best
        let Some(p) = packs.iter().rev().max_by_key(|p| covers(p)).filter(|p| covers(p) > 0) else { break };
        left.retain(|l| !p.langs.contains(l));
        out.push(*p);
    }
    out
}

pub fn delete(p: &Pack) {
    if let Err(e) = std::fs::remove_file(p.path()) {
        log(&format!("{}: {e}", p.file));
    }
    settings::keep_one();
    crate::reload();
}

pub struct Download {
    pub lang: &'static str,
    /// 0..1.
    pub done: f32,
    pub failed: bool,
}

pub static DOWNLOAD: Mutex<Option<Download>> = Mutex::new(None);
static CANCEL: AtomicBool = AtomicBool::new(false);

/// The model for a language, which is then dictated in too. One at a time.
pub fn download(lang: &'static str) {
    let Some(p) = PACKS.iter().find(|p| p.langs.contains(&lang)) else { return };
    let mut d = DOWNLOAD.lock().unwrap();
    if d.as_ref().is_some_and(|d| !d.failed) {
        return;
    }
    CANCEL.store(false, SeqCst);
    *d = Some(Download { lang, done: 0.0, failed: false });
    std::thread::spawn(move || {
        let r = fetch(p);
        let mut d = DOWNLOAD.lock().unwrap();
        match r {
            Ok(()) => {
                *d = None;
                settings::enable(lang);
                crate::reload();
            }
            Err(_) if CANCEL.load(SeqCst) => *d = None,
            Err(e) => {
                log(&format!("download of {}: {e}", p.file));
                if let Some(d) = &mut *d {
                    d.failed = true;
                }
            }
        }
        drop(d);
        crate::ui::written();
    });
}

pub fn cancel() {
    CANCEL.store(true, SeqCst);
}

fn fetch(p: &Pack) -> Result<(), String> {
    let gz = get(&format!("/TelegramMessenger/TinyASR/resolve/{REVISION}/models/{}.tzf.gz", p.file), p.size)?;
    install(p, &gz)
}

/// Nothing but the official file gets through, whole.
fn install(p: &Pack, gz: &[u8]) -> Result<(), String> {
    if sha256(gz) != p.sha {
        return Err("not the official file".into());
    }
    let raw = gunzip(gz)?;
    let tmp = p.path().with_extension("part");
    std::fs::write(&tmp, raw).and_then(|_| std::fs::rename(&tmp, p.path())).map_err(|e| e.to_string())
}

fn sha256(b: &[u8]) -> String {
    let mut h = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, null(), 0, b.as_ptr(), b.len() as u32, h.as_mut_ptr(), 32) };
    h.iter().map(|b| format!("{b:02x}")).collect()
}

fn gunzip(b: &[u8]) -> Result<Vec<u8>, String> {
    let bad = || "bad gzip".to_string();
    let flags = *b.get(3).ok_or_else(bad)?;
    let mut at = 10;
    if flags & 4 != 0 {
        at += 2 + u16::from_le_bytes([*b.get(at).ok_or_else(bad)?, *b.get(at + 1).ok_or_else(bad)?]) as usize;
    }
    // file name, comment
    for f in [8, 16] {
        if flags & f != 0 {
            at += b.get(at..).ok_or_else(bad)?.iter().position(|&c| c == 0).ok_or_else(bad)? + 1;
        }
    }
    if flags & 2 != 0 {
        at += 2;
    }
    miniz_oxide::inflate::decompress_to_vec_with_limit(b.get(at..).ok_or_else(bad)?, 200 << 20).map_err(|e| e.to_string())
}

struct Handle(*mut core::ffi::c_void);
impl Handle {
    fn new(h: *mut core::ffi::c_void) -> Result<Handle, String> {
        if h.is_null() { Err(err()) } else { Ok(Handle(h)) }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn err() -> String {
    format!("network error {}", unsafe { windows_sys::Win32::Foundation::GetLastError() })
}

fn get(path: &str, size: usize) -> Result<Vec<u8>, String> {
    unsafe {
        let s = Handle::new(WinHttpOpen(wide("Dictado").as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0))?;
        let c = Handle::new(WinHttpConnect(s.0, wide("huggingface.co").as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let r = Handle::new(WinHttpOpenRequest(c.0, wide("GET").as_ptr(), wide(path).as_ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE))?;
        if WinHttpSendRequest(r.0, null(), 0, null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(r.0, null_mut()) == 0 {
            return Err(err());
        }
        let (mut status, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), &mut status as *mut _ as _, &mut n, null_mut());
        if status != 200 {
            return Err(format!("status {status}"));
        }
        let mut out = Vec::with_capacity(size);
        let mut buf = vec![0u8; 1 << 16];
        loop {
            let mut n = 0;
            if WinHttpReadData(r.0, buf.as_mut_ptr() as _, buf.len() as u32, &mut n) == 0 {
                return Err(err());
            }
            if n == 0 {
                return Ok(out);
            }
            out.extend_from_slice(&buf[..n as usize]);
            if CANCEL.load(SeqCst) || out.len() > size {
                return Err("stopped".into());
            }
            if let Some(d) = &mut *DOWNLOAD.lock().unwrap() {
                d.done = out.len() as f32 / size as f32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fewest_models() {
        let all: Vec<&Pack> = PACKS.iter().collect();
        let f = |l: &[&str], p: &[&'static Pack]| needed(&l.iter().map(|s| s.to_string()).collect::<Vec<_>>(), p).iter().map(|p| p.file).collect::<Vec<_>>();
        assert_eq!(f(&["en", "es", "de"], &all), ["en-es-it-pt", "fr-de"]);
        assert_eq!(f(&["en"], &all), ["en-es-it-pt"]);
        assert_eq!(f(&["en", "ru"], &all), ["en-ru-uk"]);
        assert_eq!(f(&["ja"], &all[..2]), [""; 0]);
    }

    /// cargo test -- --ignored: a real download (30 MB), loaded and deleted again.
    #[test]
    #[ignore]
    fn real_download() {
        let p = PACKS.iter().find(|p| p.file == "en-fa").unwrap();
        std::fs::create_dir_all(dir().join("models")).unwrap();
        fetch(p).unwrap();
        assert!(installed().iter().any(|q| q.file == p.file) && available() == ["en", "fa"]);
        let m = tinyasr::Models::load_file(p.path(), concat!(env!("CARGO_MANIFEST_DIR"), "/app/models/silero_vad.onnx")).unwrap();
        assert_eq!(m.langs(), p.langs);
        std::fs::remove_file(p.path()).unwrap();
    }

    #[test]
    fn checksum_and_gzip() {
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        // printf hola | gzip -n
        let gz = [0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3, 0xcb, 0xc8, 0xcf, 0x49, 4, 0, 0x26, 0x9e, 0x2d, 0x7a, 4, 0, 0, 0];
        assert_eq!(gunzip(&gz).unwrap(), b"hola");
        assert!(gunzip(&gz[..5]).is_err());
        // anything else is refused
        assert!(install(&PACKS[3], &gz).is_err() && !PACKS[3].path().exists());
    }
}
