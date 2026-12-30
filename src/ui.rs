//! The tray icon, and when to show the overlay.
use crate::engine::Preview;
use crate::overlay::Overlay;
use crate::words::{t, T};
use crate::{gfx, models, panel, settings, wide, LAST, LEVEL, PENDING, RECORDING};
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_WAKE: u32 = WM_APP + 1;
const WM_TRAY: u32 = WM_APP + 2;
const WM_OPEN: u32 = WM_APP + 3;
const WM_WRITTEN: u32 = WM_APP + 4;
const ID_OPEN: usize = 1;
const ID_COPY: usize = 2;
const ID_QUIT: usize = 3;
/// Detect; then one for each language.
const ID_LANG: usize = 100;

static WND: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(null_mut());
static TASKBAR: AtomicU32 = AtomicU32::new(0);
static NOTE: Mutex<Option<(String, Instant)>> = Mutex::new(None);
/// News for the overlay, taken by its next frame.
static TEXT: Mutex<Option<Preview>> = Mutex::new(None);
thread_local!(static OVERLAY: RefCell<Option<Overlay>> = const { RefCell::new(None) });

#[derive(Clone, PartialEq)]
pub enum Show {
    Nothing,
    Listening { hands_free: bool },
    Working,
    Note(String),
}

fn show() -> Show {
    match RECORDING.load(SeqCst) {
        0 => {}
        r => return Show::Listening { hands_free: r == 2 },
    }
    if let Some((s, t)) = &*NOTE.lock().unwrap() {
        if t.elapsed() < Duration::from_secs(2) {
            return Show::Note(s.clone());
        }
    }
    if PENDING.load(SeqCst) > 0 { Show::Working } else { Show::Nothing }
}

pub fn wake() {
    unsafe { PostMessageW(WND.load(SeqCst), WM_WAKE, 0, 0) };
}

pub fn note(s: T) {
    *NOTE.lock().unwrap() = Some((t(s).into(), Instant::now()));
    wake();
}

/// The history or the models have changed.
pub fn written() {
    unsafe { PostMessageW(WND.load(SeqCst), WM_WRITTEN, 0, 0) };
}

/// Opens the window of the Dictado already running.
pub fn open_running() {
    unsafe {
        let h = FindWindowW(wide("Dictado").as_ptr(), null());
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        AllowSetForegroundWindow(pid);
        PostMessageW(h, WM_OPEN, 0, 0);
    }
}

/// What the overlay shows above the wave.
pub fn text(t: Preview) {
    *TEXT.lock().unwrap() = Some(t);
}

pub unsafe fn icon(n: i32) -> HICON {
    let mut b: Vec<u8> = [40, n, 2 * n].iter().flat_map(|v| v.to_le_bytes()).collect();
    b.extend([1, 0, 32, 0]);
    b.extend([0u8; 24]);
    // bottom row first
    crate::icon::draw(n as usize).chunks(4 * n as usize).rev().for_each(|r| b.extend(r));
    b.extend(vec![0u8; (n + 31) as usize / 32 * 4 * n as usize]);
    CreateIconFromResourceEx(b.as_ptr(), b.len() as u32, 1, 0x30000, n, n, 0)
}

unsafe fn tray(h: HWND, what: u32) {
    let mut n: NOTIFYICONDATAW = std::mem::zeroed();
    n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = h;
    n.uID = 1;
    n.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    n.uCallbackMessage = WM_TRAY;
    n.hIcon = icon(GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForWindow(h)).max(16));
    for (d, s) in n.szTip.iter_mut().zip(wide(&format!("Dictado\n{}", t(T::HowHold)))) {
        *d = s;
    }
    Shell_NotifyIconW(what, &n);
    DestroyIcon(n.hIcon);
}

unsafe fn menu(h: HWND) {
    let m = CreatePopupMenu();
    let add = |id: usize, s: T, flags: u32| AppendMenuW(m, MF_STRING | flags, id, wide(t(s)).as_ptr());
    add(ID_OPEN, T::Open, 0);
    add(ID_COPY, T::CopyLast, if LAST.lock().unwrap().is_empty() { MF_GRAYED } else { 0 });
    AppendMenuW(m, MF_SEPARATOR, 0, null());
    // the language spoken now: detected, or always the same
    let (langs, fixed) = (settings::dictated(), settings::fixed());
    if langs.len() > 1 {
        add(ID_LANG, T::Detect, 0);
        for (i, l) in langs.iter().enumerate() {
            AppendMenuW(m, MF_STRING, ID_LANG + 1 + i, wide(models::name(l)).as_ptr());
        }
        let on = fixed.and_then(|f| langs.iter().position(|l| *l == f)).map_or(0, |i| i + 1);
        CheckMenuRadioItem(m, ID_LANG as u32, (ID_LANG + langs.len()) as u32, (ID_LANG + on) as u32, MF_BYCOMMAND);
        AppendMenuW(m, MF_SEPARATOR, 0, null());
    }
    add(ID_QUIT, T::Quit, 0);
    SetMenuDefaultItem(m, ID_OPEN as u32, 0);
    let mut p: POINT = std::mem::zeroed();
    GetCursorPos(&mut p);
    SetForegroundWindow(h); // or the menu would not close on a click elsewhere
    let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, h, null()) as usize;
    DestroyMenu(m);
    match id {
        ID_OPEN => panel::open(),
        i if i >= ID_LANG => settings::fix((i > ID_LANG).then(|| langs[i - ID_LANG - 1].clone())),
        ID_COPY => crate::paste::copy(&LAST.lock().unwrap()),
        ID_QUIT => {
            DestroyWindow(h);
        }
        _ => {}
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_WAKE => OVERLAY.with(|o| {
            let mut o = o.borrow_mut();
            if o.is_none() {
                *o = Overlay::new(h);
                SetTimer(h, 1, 15, None);
            }
        }),
        // Only while something shows: idle, there is no timer, no window and no picture in memory.
        WM_TIMER => OVERLAY.with(|o| {
            let mut o = o.borrow_mut();
            let news = TEXT.lock().unwrap().take();
            if !o.as_mut().is_some_and(|o| o.frame(show(), news, LEVEL.load(SeqCst) as f32 / 1000.0)) {
                KillTimer(h, 1);
                ShowWindow(h, SW_HIDE);
                *o = None;
            }
        }),
        WM_TRAY if l as u32 == WM_LBUTTONUP => panel::open(),
        WM_TRAY if l as u32 == WM_RBUTTONUP => menu(h),
        WM_OPEN => panel::open(),
        WM_WRITTEN => panel::refresh(),
        WM_DESTROY => {
            tray(h, NIM_DELETE);
            PostQuitMessage(0);
        }
        _ if m != 0 && m == TASKBAR.load(SeqCst) => tray(h, NIM_ADD), // Explorer restarted
        _ => return DefWindowProcW(h, m, w, l),
    }
    0
}

pub fn language_changed() {
    unsafe { tray(WND.load(SeqCst), NIM_MODIFY) };
}

pub fn run(open: bool, ready: impl FnOnce()) {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = wide("Dictado");
        let mut c: WNDCLASSW = std::mem::zeroed();
        c.lpfnWndProc = Some(proc);
        c.hInstance = GetModuleHandleW(null());
        c.lpszClassName = class.as_ptr();
        c.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        RegisterClassW(&c);
        // never takes the focus nor the mouse from the program being dictated into
        let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT;
        let h = CreateWindowExW(ex, class.as_ptr(), class.as_ptr(), WS_POPUP, 0, 0, 10, 10, null_mut(), null_mut(), c.hInstance, null());
        gfx::startup();
        WND.store(h, SeqCst);
        TASKBAR.store(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), SeqCst);
        tray(h, NIM_ADD);
        ready();
        if open {
            panel::open();
        }
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            if panel::key(&m) {
                continue;
            }
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

/// `dictado --window [settings]`: only the window, to look at it.
pub fn window_only(settings: bool) {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        gfx::startup();
        panel::open();
        if settings {
            panel::show_settings();
        }
        let mut m: MSG = std::mem::zeroed();
        while panel::is_open() && GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            if !panel::key(&m) {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
    }
}
