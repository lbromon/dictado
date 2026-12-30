//! Ctrl+Win held: push to talk. Ctrl+Win+Space: hands-free, until pressed again. Esc: discard.
use std::cell::RefCell;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Start,
    Lock,
    Stop,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
enum Mode {
    #[default]
    Idle,
    Hold,
    Locked,
}

/// Holds shorter than this are slips of the finger, or a Ctrl+Win+Space whose Space comes late (ms).
pub const TAP: u64 = 300;
/// Nobody presses three keys at once: how far apart Space and Ctrl+Win may be, in either order.
const TOGETHER: u64 = 400;
/// Space acts again within one Ctrl+Win only after this long without it. A key remapped with
/// AutoHotkey repeats as separate presses, the first after up to 1 s, and would start and stop over and over.
const REPEAT: u64 = 1100;

#[derive(Default)]
pub struct Keys {
    mode: Mode,
    chord: bool,
    /// When Ctrl+Win was completed.
    since: u64,
    /// Locked, and Ctrl+Win was pressed again with nothing else: letting go ends it.
    ending: bool,
    /// The key whose press was swallowed: its repeats and release must be too.
    eaten: Option<u16>,
    /// Space has acted in this Ctrl+Win.
    spent: bool,
    space_at: u64,
    /// Space pressed with only one of Ctrl and Win down yet.
    early: Option<u64>,
    /// Ctrl+Win just let go, and whether a Space now still means hands-free (else it is only hidden).
    late: Option<(u64, bool)>,
}

fn is_modifier(vk: u16) -> bool {
    matches!(vk, VK_LCONTROL | VK_RCONTROL | VK_CONTROL | VK_LWIN | VK_RWIN | VK_LSHIFT | VK_RSHIFT | VK_SHIFT | VK_LMENU | VK_RMENU | VK_MENU)
}

impl Keys {
    /// `ctrl`, `win`: held once this event has happened; `now`: ms. Returns what to do and whether to hide the key from
    /// other programs.
    pub fn event(&mut self, vk: u16, down: bool, ctrl: bool, win: bool, now: u64) -> (Option<Action>, bool) {
        let was = std::mem::replace(&mut self.chord, ctrl && win);
        if self.eaten == Some(vk) {
            if !down {
                self.eaten = None;
            }
            return (None, true);
        }
        if is_modifier(vk) {
            return (self.chord_changed(was, now), false);
        }
        if !down {
            return (None, false);
        }
        if vk == VK_SPACE {
            return self.space(ctrl || win, now);
        }
        if vk == VK_ESCAPE && self.mode != Mode::Idle {
            self.mode = Mode::Idle;
            self.eaten = Some(vk);
            return (Some(Action::Cancel), true);
        }
        // Another shortcut, like Ctrl+Win+Right: not for us.
        self.ending = false;
        if self.mode == Mode::Hold {
            self.mode = Mode::Idle;
            return (Some(Action::Cancel), false);
        }
        (None, false)
    }

    fn space(&mut self, one_held: bool, now: u64) -> (Option<Action>, bool) {
        let gap = now - std::mem::replace(&mut self.space_at, now);
        if self.chord {
            self.eaten = Some(VK_SPACE);
            self.ending = false;
            if self.spent && gap < REPEAT {
                return (None, true);
            }
            return (Some(self.toggle()), true);
        }
        if let Some((_, wanted)) = self.late.take().filter(|l| now - l.0 < TOGETHER) {
            self.eaten = Some(VK_SPACE);
            self.late = Some((now, false));
            return (wanted.then(|| self.toggle()), true);
        }
        if one_held {
            self.early = Some(now);
        }
        (None, false)
    }

    fn toggle(&mut self) -> Action {
        self.spent = true;
        let (mode, action) = match self.mode {
            Mode::Locked => (Mode::Idle, Action::Stop),
            Mode::Hold | Mode::Idle => (Mode::Locked, Action::Lock),
        };
        self.mode = mode;
        action
    }

    fn chord_changed(&mut self, was: bool, now: u64) -> Option<Action> {
        if !was && self.chord {
            self.since = now;
            self.spent = false;
            self.late = None;
            if self.early.take().is_some_and(|t| now - t < TOGETHER) {
                return Some(self.toggle());
            }
        }
        match (was, self.chord, self.mode) {
            (false, true, Mode::Idle) => {
                self.mode = Mode::Hold;
                Some(Action::Start)
            }
            (false, true, Mode::Locked) => {
                self.ending = true;
                None
            }
            (true, false, Mode::Hold) => {
                self.mode = Mode::Idle;
                if now - self.since < TAP {
                    self.late = Some((now, true));
                }
                Some(Action::Stop)
            }
            (true, false, Mode::Locked) if self.ending => {
                self.ending = false;
                self.mode = Mode::Idle;
                self.late = Some((now, false));
                Some(Action::Stop)
            }
            _ => None,
        }
    }

    /// A release can go unseen (lock screen, a window running as administrator).
    pub fn poll(&mut self, ctrl: bool, win: bool, now: u64) -> Option<Action> {
        let was = self.chord;
        self.chord &= ctrl && win;
        self.chord_changed(was, now)
    }
}

/// Marks the keys we send, so that the hook lets them pass.
pub const OURS: usize = 0x4449_4354;
const WM_MASK: u32 = WM_APP + 1;

pub fn held(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

pub fn send(keys: &[(u16, bool)]) {
    let input: Vec<INPUT> = keys
        .iter()
        .map(|&(vk, down)| {
            let ext = if matches!(vk, VK_LWIN | VK_RWIN | VK_RCONTROL | VK_RMENU) { KEYEVENTF_EXTENDEDKEY } else { 0 };
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: ext | if down { 0 } else { KEYEVENTF_KEYUP }, time: 0, dwExtraInfo: OURS },
                },
            }
        })
        .collect();
    unsafe { SendInput(input.len() as u32, input.as_ptr(), size_of::<INPUT>() as i32) };
}

/// Diagnosis (DICTADO_TRACE=1): logs the keys of the shortcuts; all the rest are just "other".
pub static TRACE: AtomicBool = AtomicBool::new(false);

type Sink = Box<dyn Fn(Action)>;
thread_local!(static HOOK: RefCell<Option<(Keys, Sink)>> = const { RefCell::new(None) });

fn feed(f: impl FnOnce(&mut Keys) -> (Option<Action>, bool)) -> bool {
    HOOK.with(|h| {
        // Sending keys can re-enter the hook: never panic on that.
        let Ok(mut h) = h.try_borrow_mut() else { return false };
        let Some((keys, sink)) = h.as_mut() else { return false };
        let was = keys.chord;
        let (action, eat) = f(keys);
        if keys.chord && !was {
            unsafe { PostThreadMessageW(windows_sys::Win32::System::Threading::GetCurrentThreadId(), WM_MASK, 0, 0) };
        }
        if let Some(a) = action {
            sink(a);
        }
        eat
    })
}

unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = &*(lp as *const KBDLLHOOKSTRUCT);
        if k.dwExtraInfo != OURS {
            let vk = k.vkCode as u16;
            let down = matches!(wp as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            // Only the left Ctrl: the right one is often remapped to something else.
            let now = |key: u16| if key == vk { down } else { held(key) };
            let (ctrl, win) = (now(VK_LCONTROL), now(VK_LWIN) || now(VK_RWIN));
            let eat = feed(|s| s.event(vk, down, ctrl, win, GetTickCount64()));
            if TRACE.load(SeqCst) {
                let name = match vk {
                    VK_LCONTROL => "LCtrl",
                    VK_RCONTROL => "RCtrl",
                    VK_LWIN | VK_RWIN => "Win",
                    VK_SPACE => "Space",
                    _ => "other",
                };
                let injected = k.flags & LLKHF_INJECTED != 0;
                crate::log(&format!("key {name} {} injected={injected} ctrl={ctrl} win={win} hidden={eat}", if down { "down" } else { "up" }));
            }
            if eat {
                return 1;
            }
        }
    }
    CallNextHookEx(null_mut(), code, wp, lp)
}

/// Windows drops a slow hook without telling, so it gets a thread that does nothing else.
pub fn spawn(sink: impl Fn(Action) + Send + 'static) {
    std::thread::spawn(move || unsafe {
        use windows_sys::Win32::System::Threading::*;
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        HOOK.with(|h| *h.borrow_mut() = Some((Keys::default(), Box::new(sink))));
        let hh = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), null_mut(), 0);
        if hh.is_null() {
            crate::log(&format!("keyboard hook failed: {}", GetLastError()));
        }
        SetTimer(null_mut(), 0, 100, None);
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            match m.message {
                // A key between Win's press and release keeps the Start menu closed; 0xE8 means nothing to any program.
                WM_MASK => send(&[(0xE8, true), (0xE8, false)]),
                WM_TIMER => {
                    feed(|s| (s.poll(held(VK_LCONTROL), held(VK_LWIN) || held(VK_RWIN), GetTickCount64()), false));
                }
                _ => {
                    DispatchMessageW(&m);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;

    /// "+c" presses, "-c" releases: c Ctrl, w Win, s Space, e Esc, r Right, h Shift; a number waits that many ms (20 between events). Returns the actions and swallowed events.
    fn run(script: &str) -> (Vec<Action>, Vec<String>) {
        let (mut k, mut ctrl, mut win) = (Keys::default(), false, false);
        let (mut acts, mut eaten) = (vec![], vec![]);
        let mut now = 100_000;
        for ev in script.split(' ') {
            if let Ok(ms) = ev.trim_start_matches('~').parse::<u64>() {
                now += ms;
                continue;
            }
            now += 20;
            let down = ev.starts_with('+');
            let vk = match &ev[1..] {
                "c" => { ctrl = down; VK_LCONTROL }
                "w" => { win = down; VK_LWIN }
                "s" => VK_SPACE,
                "e" => VK_ESCAPE,
                "r" => VK_RIGHT,
                "h" => VK_LSHIFT,
                x => panic!("{x}"),
            };
            let (a, eat) = k.event(vk, down, ctrl, win, now);
            acts.extend(a);
            if eat {
                eaten.push(ev.to_string());
            }
        }
        (acts, eaten)
    }

    #[test]
    fn hold_either_order_and_repeats() {
        assert_eq!(run("+c +w +w +w -w -c").0, [Start, Stop]);
        assert_eq!(run("+w +c +c -w -c").0, [Start, Stop]);
        assert_eq!(run("+c +w -w +w -w -c").0, [Start, Stop, Start, Stop]);
    }

    #[test]
    fn lock_survives_release_and_ends_on_second_press() {
        let (a, e) = run("+c +w +s +s -s -w -c +c +w +s -s -w -c");
        assert_eq!(a, [Start, Lock, Stop]);
        assert_eq!(e, ["+s", "+s", "-s", "+s", "-s"]);
        // Space let go last
        assert_eq!(run("+c +w +s -w -c -s +c +w +s -w -c -s").0, [Start, Lock, Stop]);
        // Ctrl+Win alone ends it too
        assert_eq!(run("+c +w +s -s -w -c +c +w -w -c").0, [Start, Lock, Stop]);
    }

    #[test]
    fn space_a_little_early_or_late() {
        // between Ctrl and Win, both ways, still down or not
        assert_eq!(run("+c +s +w -s -w -c").0, [Lock]);
        assert_eq!(run("+w +s -s +c -w -c").0, [Lock]);
        // just after a quick Ctrl+Win: hidden, not typed
        let (a, e) = run("+c +w -w -c ~150 +s -s ~900 +s -s");
        assert_eq!(a, [Start, Stop, Lock]);
        assert_eq!(e, ["+s", "-s"]);
        // and when ending
        assert_eq!(run("+c +w +s -s -w -c ~3000 +c +s +w -s -w -c").0, [Start, Lock, Stop]);
        let (a, e) = run("+c +w +s -s -w -c ~3000 +c +w -w -c +s -s");
        assert_eq!((a, e.len()), (vec![Start, Lock, Stop], 4));
        // not when it is plain typing
        assert_eq!(run("+c +s -s ~600 +w ~900 -w -c").0, [Start, Stop]);
        assert_eq!(run("+s -s +c +w ~900 -w -c").0, [Start, Stop]);
        let (a, e) = run("+c +w ~2000 -w -c +s -s");
        assert_eq!((a, e.len()), (vec![Start, Stop], 0));
    }

    #[test]
    fn remapped_space_repeats_as_presses() {
        assert_eq!(run("+c +w +s -s ~500 +s -s ~30 +s -s ~30 +s -s -w -c").0, [Start, Lock]);
        assert_eq!(run("+c +w +s -s ~1000 +s -s ~30 +s -s -w -c ~2000 +c +w +s -s ~500 +s -s +s -s -w -c").0, [Start, Lock, Stop]);
        // Ctrl+Win kept down all along: a new press later does count
        assert_eq!(run("+c +w +s -s ~5000 +s -s -w -c").0, [Start, Lock, Stop]);
    }

    #[test]
    fn other_shortcuts_pass_and_do_not_dictate() {
        let (a, e) = run("+c +w +r -r -w -c");
        assert_eq!((a, e.len()), (vec![Start, Cancel], 0));
        // switching desktops while hands-free keeps it going
        assert_eq!(run("+c +w +s -s -w -c +c +w +r -r -w -c").0, [Start, Lock]);
    }

    #[test]
    fn typing_is_untouched() {
        let (a, e) = run("+s -s +c +s -s -c +w +s -s -w +e -e +c -c +w -w +c +h -h -c");
        assert_eq!((a.len(), e.len()), (0, 0));
    }

    #[test]
    fn escape_discards() {
        let (a, e) = run("+c +w +s -s -w -c +e -e +e -e");
        assert_eq!(a, [Start, Lock, Cancel]);
        assert_eq!(e, ["+s", "-s", "+e", "-e"]);
    }

    #[test]
    fn missed_release() {
        let mut k = Keys::default();
        k.event(VK_LCONTROL, true, true, false, 5000);
        assert_eq!(k.event(VK_LWIN, true, true, true, 5020).0, Some(Start));
        assert_eq!(k.poll(true, true, 5100), None);
        assert_eq!(k.poll(false, false, 9000), Some(Stop));
        assert_eq!(k.poll(false, false, 9000), None);
    }
}
