//! Dictado: hold a shortcut, talk, and the text appears where the cursor is. Everything runs on this PC.
#![windows_subsystem = "windows"]
mod audio;
mod engine;
mod gfx;
mod history;
mod hotkey;
mod icon;
mod models;
mod overlay;
mod packs;
mod panel;
mod paste;
mod settings;
mod ui;
mod words;

use engine::{Engine, RATE};
use hotkey::Action;
use words::T;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows_sys::Win32::System::Threading::*;

const MIN_HOLD: Duration = Duration::from_millis(hotkey::TAP);
/// Keep listening this long after release: people let go on the last syllable.
const TAIL: usize = RATE / 8;
/// A forgotten hands-free recording ends by itself.
const MAX_LEN: Duration = Duration::from_secs(20 * 60);

/// 0: no, 1: while held, 2: hands-free.
pub static RECORDING: AtomicUsize = AtomicUsize::new(0);
/// Dictations not written out yet.
pub static PENDING: AtomicUsize = AtomicUsize::new(0);
/// Loudness 0..1000.
pub static LEVEL: AtomicUsize = AtomicUsize::new(0);
pub static LAST: Mutex<String> = Mutex::new(String::new());

/// More than 4 gain nothing.
fn threads() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get()).min(4)
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn dir() -> PathBuf {
    std::env::current_exe().unwrap().parent().unwrap().to_path_buf()
}

/// Timings and errors only, never what was said (that is history.rs).
pub fn log(s: &str) {
    let p = dir().join("dictado.log");
    let big = std::fs::metadata(&p).is_ok_and(|m| m.len() > 1 << 20);
    let f = std::fs::OpenOptions::new().create(true).write(true).append(!big).truncate(big).open(p);
    if let Ok(mut f) = f {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let _ = writeln!(f, "{t} {s}");
    }
}

enum Sound {
    Begin,
    Audio(Vec<f32>),
    End,
    Drop,
    /// Other languages or models.
    Reload,
}

static SOUND: OnceLock<Sender<Sound>> = OnceLock::new();

/// After changing languages or models.
pub fn reload() {
    if let Some(s) = SOUND.get() {
        let _ = s.send(Sound::Reload);
    }
}

enum Source {
    Mic(audio::Mic),
    /// Tests: a file played at real speed instead of the microphone.
    File(std::vec::IntoIter<f32>),
}

impl Source {
    fn open() -> Result<Source, String> {
        match std::env::var("DICTADO_TEST_WAV") {
            Ok(f) => Ok(Source::File(wav(&f).into_iter())),
            Err(_) => audio::Mic::open().map(Source::Mic),
        }
    }
    fn read(&mut self) -> Vec<f32> {
        match self {
            Source::Mic(m) => m.read(),
            Source::File(f) => {
                std::thread::sleep(Duration::from_millis(20));
                f.by_ref().take(RATE / 50).collect()
            }
        }
    }
    fn close(self) -> Vec<f32> {
        match self {
            Source::Mic(m) => m.close(),
            Source::File(_) => Vec::new(),
        }
    }
}

fn hear(x: Vec<f32>, to: &Sender<Sound>) {
    if !x.is_empty() {
        let rms = (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
        // -55 dB .. -15 dB
        LEVEL.store((((20.0 * rms.max(1e-6).log10() + 55.0) / 40.0).clamp(0.0, 1.0) * 1000.0) as usize, SeqCst);
        let _ = to.send(Sound::Audio(x));
    }
}

fn record(actions: Receiver<Action>, to: Sender<Sound>) {
    while let Ok(a) = actions.recv() {
        let mut locked = a == Action::Lock;
        if !locked && a != Action::Start {
            continue;
        }
        let t = Instant::now();
        let mut src = match Source::open() {
            Ok(s) => s,
            Err(e) => {
                log(&format!("microphone: {e}"));
                ui::note(T::NoMic);
                continue;
            }
        };
        log(&format!("listening after {} ms", t.elapsed().as_millis()));
        let _ = to.send(Sound::Begin);
        RECORDING.store(1 + locked as usize, SeqCst);
        ui::wake();
        let keep = loop {
            hear(src.read(), &to);
            match actions.try_recv() {
                Ok(Action::Lock) => {
                    locked = true;
                    RECORDING.store(2, SeqCst);
                }
                Ok(Action::Stop) => break locked || t.elapsed() >= MIN_HOLD,
                Ok(Action::Cancel) => break false,
                _ if t.elapsed() > MAX_LEN => break true,
                _ => {}
            }
        };
        if keep {
            PENDING.fetch_add(1, SeqCst);
            let until = Instant::now() + Duration::from_millis((TAIL * 1000 / RATE) as u64);
            while Instant::now() < until {
                hear(src.read(), &to);
            }
            hear(src.close(), &to);
        }
        RECORDING.store(0, SeqCst);
        LEVEL.store(0, SeqCst);
        let _ = to.send(if keep { Sound::End } else { Sound::Drop });
    }
}

fn transcribe(from: Receiver<Sound>, to: Sender<(String, String)>) {
    let t = Instant::now();
    let mut e = Engine::load(&dir().join("models"), threads());
    let prepare = |e: &mut Result<Engine, String>| -> bool {
        match e.as_mut().map_err(|e| e.clone()).and_then(|e| e.prepare(&settings::dictated())) {
            Ok(changed) => {
                if changed {
                    pin_memory();
                }
                true
            }
            Err(e) => {
                log(&format!("models: {e}"));
                ui::note(T::NoModel);
                false
            }
        }
    };
    let mut ready = prepare(&mut e);
    log(&format!("models loaded in {} ms", t.elapsed().as_millis()));
    while let Ok(s) = from.recv() {
        match s {
            Sound::Reload => ready = prepare(&mut e),
            Sound::Begin if ready => {
                if e.as_ref().is_ok_and(|e| dictation(e, &from, &to)) {
                    ready = prepare(&mut e);
                }
            }
            Sound::End => {
                // no model: keep the counter right
                PENDING.fetch_sub(1, SeqCst);
                ui::note(T::NoModel);
            }
            _ => {}
        }
    }
}

/// From Begin to its end. True: a reload was asked for meanwhile.
fn dictation(e: &Engine, from: &Receiver<Sound>, to: &Sender<(String, String)>) -> bool {
    let mut job = e.job(settings::expected());
    ui::text(Default::default());
    let (mut secs, mut reload) = (0.0, false);
    for s in from {
        match s {
            Sound::Begin => {}
            Sound::Reload => reload = true,
            Sound::Audio(x) => {
                secs += x.len() as f32 / RATE as f32;
                match job.push(&x) {
                    Ok(true) if settings::LIVE.load(SeqCst) => ui::text(job.preview()),
                    Err(e) => log(&format!("recognizer: {e}")),
                    _ => {}
                }
            }
            Sound::Drop => break,
            Sound::End => {
                let t = Instant::now();
                match job.finish() {
                    Ok(Some(o)) => {
                        log(&format!("{secs:.1} s of {} written {} ms after the end", o.lang, t.elapsed().as_millis()));
                        *LAST.lock().unwrap() = o.text.clone();
                        if settings::HISTORY.load(SeqCst) {
                            history::add(&o.lang, &o.text);
                            ui::written();
                        }
                        let _ = to.send((o.text, o.lang));
                        return reload; // PENDING goes down once pasted
                    }
                    Err(e) => {
                        log(&format!("recognizer: {e}"));
                        ui::note(T::Failed);
                    }
                    _ => {
                        log(&format!("{secs:.1} s without speech"));
                        ui::note(T::Nothing);
                    }
                }
                PENDING.fetch_sub(1, SeqCst);
                break;
            }
        }
    }
    reload
}

fn write_out(from: Receiver<(String, String)>) {
    for (text, lang) in from {
        // The space separates it from the next dictation.
        if let Err(e) = paste::paste(&(text + if models::spaceless(&lang) { "" } else { " " })) {
            log(&format!("paste: {e}"));
            ui::note(if settings::HISTORY.load(SeqCst) { T::NoPaste } else { T::Failed });
        }
        PENDING.fetch_sub(1, SeqCst);
    }
}

fn wav(p: &str) -> Vec<f32> {
    let b = std::fs::read(p).unwrap();
    let i = b.windows(4).position(|w| w == b"data").unwrap() + 8;
    b[i..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect()
}

/// `dictado --bench a.wav b.wav`: 16 kHz mono 16-bit files, as if dictated.
fn bench(files: &[String]) {
    let mut e = Engine::load(&dir().join("models"), threads()).unwrap();
    e.prepare(&settings::dictated()).unwrap();
    for f in files {
        let x = wav(f);
        let mut j = e.job(settings::expected());
        let t = Instant::now();
        x.chunks(RATE / 50).for_each(|c| {
            j.push(c).unwrap();
        });
        let busy = t.elapsed().as_millis();
        let t = Instant::now();
        let o = j.finish().unwrap();
        println!("{f}: {:.1} s, {busy} ms while talking, {} ms after", x.len() as f32 / RATE as f32, t.elapsed().as_millis());
        println!("  {}", o.map_or("-".into(), |o| format!("[{}] {}", o.lang, o.text)));
    }
}

/// Keeps what is loaded now in RAM. Windows otherwise moves an idle program's memory out when it runs short, and the
/// next dictation waits seconds for it.
fn pin_memory() {
    use windows_sys::Win32::System::{Memory::*, ProcessStatus::*};
    unsafe {
        let p = GetCurrentProcess();
        let mut m: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        K32GetProcessMemoryInfo(p, &mut m, size_of_val(&m) as u32);
        // Only as much as the minimum working set can be locked.
        SetProcessWorkingSetSizeEx(p, m.PagefileUsage + (32 << 20), m.PagefileUsage * 8, 0);
        let (mut at, mut locked, mut failed) = (0usize, 0, 0);
        let mut r: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
        while VirtualQuery(at as _, &mut r, size_of_val(&r)) != 0 {
            if r.State == MEM_COMMIT && r.Type == MEM_PRIVATE && r.Protect == PAGE_READWRITE {
                let ok = VirtualLock(r.BaseAddress, r.RegionSize) != 0;
                *(if ok { &mut locked } else { &mut failed }) += r.RegionSize;
            }
            at = r.BaseAddress as usize + r.RegionSize;
        }
        log(&format!("{} MB kept in RAM, {} MB not", locked >> 20, failed >> 20));
    }
}

/// Ready at once: no efficiency mode, and ahead of background work.
fn stay_ready() {
    unsafe {
        let p = GetCurrentProcess();
        let s = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: 0,
        };
        SetProcessInformation(p, ProcessPowerThrottling, &s as *const _ as _, size_of_val(&s) as u32);
        SetPriorityClass(p, ABOVE_NORMAL_PRIORITY_CLASS);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    settings::load();
    if args.first().is_some_and(|a| a == "--bench") {
        return bench(&args[1..]);
    }
    if let [a, on] = &args[..] {
        if a == "--autostart" {
            return settings::set_autostart(on == "on");
        }
    }
    if args.first().is_some_and(|a| a == "--window") {
        return ui::window_only(args.len() > 1);
    }
    // started by Windows at sign-in; opened by hand, it shows its window
    let background = args.first().is_some_and(|a| a == "--background");
    unsafe {
        CreateMutexW(std::ptr::null(), 0, wide("Dictado-single-instance").as_ptr());
        if windows_sys::Win32::Foundation::GetLastError() == windows_sys::Win32::Foundation::ERROR_ALREADY_EXISTS {
            if !background {
                ui::open_running();
            }
            return;
        }
    }
    stay_ready();
    hotkey::TRACE.store(std::env::var("DICTADO_TRACE").is_ok(), SeqCst);
    let (act, acts) = channel();
    let (snd, snds) = channel();
    let (txt, txts) = channel();
    let _ = SOUND.set(snd.clone());
    std::thread::spawn(move || record(acts, snd));
    std::thread::spawn(move || transcribe(snds, txt));
    std::thread::spawn(move || write_out(txts));
    ui::run(!background, move || {
        hotkey::spawn(move |a| {
            if hotkey::TRACE.load(SeqCst) {
                log(&format!("  => {a:?}"));
            }
            let _ = act.send(a);
        })
    });
}
