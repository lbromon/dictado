//! The window: what was dictated, and a few settings. Everything of it is freed when it closes.
use crate::gfx::*;
use crate::history::{self, Entry};
use crate::models::{self, DOWNLOAD};
use crate::packs;
use crate::settings::{self, HISTORY, LIVE, UI};
use crate::wide;
use crate::words::{self, t, T};
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Globalization::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Time::*;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const PAD: f32 = 18.0;
const CARD: Rgb = [35.0, 35.0, 42.0];
const OVER: Rgb = [43.0, 43.0, 52.0];
const DIM: Rgb = [150.0, 150.0, 164.0];
/// Longer dictations are cut to this until clicked.
const FOLDED: f32 = 82.0;
/// The search looks through everything, but shows this many.
const SHOWN: usize = 500;
const COPY: &str = "\u{E8C8}";
const BIN: &str = "\u{E74D}";
const TICK: &str = "\u{E73E}";
const LENS: &str = "\u{E721}";
const DOWN: &str = "\u{E70D}";
const PLUS: &str = "\u{E710}";
const CROSS: &str = "\u{E711}";

/// What a place in the window does. Entries by their place in `entries`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Tab(bool),
    Entry(usize),
    Copy(usize),
    Delete(usize),
    /// By its place in packs::LANGS.
    Lang(usize),
    /// Delete the model at this place in packs::PACKS.
    Model(usize),
    AddLanguage,
    CancelDownload,
    Live,
    Save,
    Autostart,
    Interface,
    Clear,
    Thumb,
}

struct Item {
    e: Entry,
    chars: Vec<u16>,
    open: bool,
    /// Of the whole text; 0: to be measured.
    height: f32,
}

struct Panel {
    h: HWND,
    edit: HWND,
    edit_font: HFONT,
    k: f32,
    c: Option<Canvas>,
    body: Font,
    small: Font,
    bold: Font,
    glyph: Font,
    settings: bool,
    entries: Vec<Item>,
    /// Those the search leaves.
    found: Vec<usize>,
    hits: Vec<([f32; 4], Hit)>,
    over: Option<Hit>,
    scroll: f32,
    scroll_to: f32,
    /// Height of all there is to scroll.
    content: f32,
    /// Where in the thumb it was grabbed.
    drag: Option<f32>,
    copied: Option<(usize, Instant)>,
    /// Asked to delete this once: the second click does it.
    sure: Option<(Hit, Instant)>,
    autostart: bool,
    /// Live, save, autostart: where their switches are on their way.
    knobs: [f32; 3],
    last: Instant,
}

thread_local!(static PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) });

fn has(r: &[f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]
}

/// Local time.
fn clock(at: u64) -> SYSTEMTIME {
    let v = at * 10_000_000 + 116_444_736_000_000_000;
    let f = FILETIME { dwLowDateTime: v as u32, dwHighDateTime: (v >> 32) as u32 };
    unsafe {
        let (mut utc, mut s): (SYSTEMTIME, SYSTEMTIME) = std::mem::zeroed();
        FileTimeToSystemTime(&f, &mut utc);
        SystemTimeToTzSpecificLocalTime(null(), &utc, &mut s);
        s
    }
}

fn day(s: &SYSTEMTIME) -> (u16, u16, u16) {
    (s.wYear, s.wMonth, s.wDay)
}

fn day_name(s: &SYSTEMTIME) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if day(s) == day(&clock(now)) {
        return t(T::Today).into();
    }
    if day(s) == day(&clock(now.saturating_sub(86400))) {
        return t(T::Yesterday).into();
    }
    let mut b = [0u16; 120];
    let n = unsafe { GetDateFormatEx(wide(&words::date_locale()).as_ptr(), DATE_LONGDATE, s, null(), b.as_mut_ptr(), 120, null()) };
    String::from_utf16_lossy(&b[..(n - 1).max(0) as usize])
}

fn hour(s: &SYSTEMTIME) -> String {
    let mut b = [0u16; 40];
    let n = unsafe { GetTimeFormatEx(wide(&words::date_locale()).as_ptr(), TIME_NOSECONDS, s, null(), b.as_mut_ptr(), 40) };
    String::from_utf16_lossy(&b[..(n - 1).max(0) as usize])
}

/// Lower case without accents: "cancion" finds "canción".
fn plain(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

impl Panel {
    fn size(&self) -> (f32, f32) {
        let mut r: RECT = unsafe { std::mem::zeroed() };
        unsafe { GetClientRect(self.h, &mut r) };
        (r.right as f32 / self.k, r.bottom as f32 / self.k)
    }

    fn top(&self) -> f32 {
        if self.settings { 62.0 } else { 104.0 }
    }

    fn read(&mut self) {
        self.entries = history::load().into_iter().map(|e| Item { chars: utf16(&e.text), e, open: false, height: 0.0 }).collect();
        self.copied = None;
        self.over = None;
        self.search();
    }

    fn search(&mut self) {
        let mut b = [0u16; 200];
        let n = unsafe { GetWindowTextW(self.edit, b.as_mut_ptr(), 200) };
        let q = plain(&String::from_utf16_lossy(&b[..n.max(0) as usize]));
        let words: Vec<&str> = q.split_whitespace().collect();
        self.found = (0..self.entries.len())
            .filter(|&i| {
                words.is_empty() || {
                    let t = plain(&self.entries[i].e.text);
                    words.iter().all(|w| t.contains(w))
                }
            })
            .take(SHOWN)
            .collect();
        self.redraw();
    }

    fn redraw(&self) {
        unsafe { InvalidateRect(self.h, null(), 0) };
    }

    /// Search box in its place; canvas of the window's size.
    fn fit(&mut self) {
        let (w, k) = (self.size().0, self.k);
        let px = |v: f32| (v * k).round() as i32;
        self.c = None;
        for i in &mut self.entries {
            i.height = 0.0;
        }
        unsafe {
            SetWindowPos(self.edit, null_mut(), px(PAD + 34.0), px(66.0), px(w - 2.0 * PAD - 46.0), px(20.0), SWP_NOZORDER | SWP_NOACTIVATE);
            ShowWindow(self.edit, if self.settings { SW_HIDE } else { SW_SHOWNA });
        }
        self.redraw();
    }

    fn fonts(&mut self, dpi: u32) {
        self.k = dpi as f32 / 96.0;
        unsafe {
            let old = self.edit_font;
            self.edit_font = CreateFontW(-(14.0 * self.k) as i32, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, CLEARTYPE_QUALITY as u32, 0, wide("Segoe UI").as_ptr());
            SendMessageW(self.edit, WM_SETFONT, self.edit_font as usize, 1);
            DeleteObject(old);
        }
    }

    fn paint(&mut self, screen: HDC) {
        let (w, h) = self.size();
        if self.c.is_none() {
            let mut r: RECT = unsafe { std::mem::zeroed() };
            unsafe { GetClientRect(self.h, &mut r) };
            self.c = Canvas::new(SIZE { cx: r.right.max(1), cy: r.bottom.max(1) }, self.k);
        }
        let Some(c) = self.c.take() else { return };
        c.clear(0xFF18181D);
        self.hits.clear();
        let top = self.top();
        c.clip(0.0, top, w, h - top);
        let y = top - self.scroll;
        self.content = if self.settings { self.paint_settings(&c, w, y) } else { self.paint_history(&c, w, h, y) } - y + PAD;
        c.unclip();
        // what scrolled under the header can't be clicked
        for (r, _) in &mut self.hits {
            let cut = (top - r[1]).max(0.0);
            (r[1], r[3]) = (r[1] + cut, r[3] - cut);
        }
        let most = (self.content - (h - top)).max(0.0);
        self.scroll_to = self.scroll_to.clamp(0.0, most);
        if most > 0.0 {
            let (y, l) = self.thumb();
            let hot = self.drag.is_some() || self.over == Some(Hit::Thumb);
            c.pill(w - 8.0, y, 4.0, l, 2.0, if hot { 0.5 } else { 0.22 }, WHITE);
            self.hits.push(([w - 13.0, y, 13.0, l], Hit::Thumb));
        }

        let mut x = PAD;
        for (tab, name) in [(false, T::History), (true, T::Settings)] {
            let s = utf16(t(name));
            let l = c.width(&s, &self.bold) + 24.0;
            let on = self.settings == tab;
            if on || self.over == Some(Hit::Tab(tab)) {
                c.pill(x, 14.0, l, 32.0, 16.0, 1.0, if on { OVER } else { CARD });
            }
            c.write(&s, &self.bold, x + 12.0, 20.0, 1.0, if on { WHITE } else { DIM });
            self.hits.push(([x, 14.0, l, 32.0], Hit::Tab(tab)));
            x += l + 6.0;
        }
        if !self.settings {
            c.pill(PAD, 58.0, w - 2.0 * PAD, 34.0, 17.0, 1.0, CARD);
            c.write(&utf16(LENS), &self.glyph, PAD + 13.0, 68.0, 1.0, DIM);
        }
        c.flush();
        unsafe { BitBlt(screen, 0, 0, c.size.cx, c.size.cy, c.dc, 0, 0, SRCCOPY) };
        self.c = Some(c);
    }

    /// Top and length.
    fn thumb(&self) -> (f32, f32) {
        let (top, h) = (self.top(), self.size().1);
        let room = h - top - 8.0;
        let l = (room * (h - top) / self.content).clamp(30.0, room.max(30.0));
        let most = (self.content - (h - top)).max(1.0);
        (top + 4.0 + (room - l) * (self.scroll / most).clamp(0.0, 1.0), l)
    }

    /// These draw from `y` down and return where they end.
    fn paint_history(&mut self, c: &Canvas, w: f32, h: f32, mut y: f32) -> f32 {
        if self.found.is_empty() {
            let mut y = y + (h - self.top()) * 0.32;
            let lines: &[(T, bool)] = if self.entries.is_empty() { &[(T::Empty, true), (T::HowHold, false), (T::HowFree, false)] } else { &[(T::NoMatch, true)] };
            for &(s, strong) in lines {
                let (s, f) = (utf16(t(s)), if strong { &self.bold } else { &self.small });
                c.write(&s, f, (w - c.width(&s, f)) / 2.0, y, 1.0, if strong { WHITE } else { DIM });
                y += if strong { 30.0 } else { 21.0 };
            }
            return 0.0;
        }
        let inner = w - 2.0 * PAD - 28.0;
        let mut today = None;
        for n in 0..self.found.len() {
            let i = self.found[n];
            let when = clock(self.entries[i].e.at);
            if today != Some(day(&when)) {
                today = Some(day(&when));
                if y > -40.0 && y < h {
                    c.write(&utf16(&day_name(&when)), &self.small, PAD + 2.0, y + 7.0, 1.0, DIM);
                }
                y += 30.0;
            }
            let it = &mut self.entries[i];
            if it.height == 0.0 {
                it.height = c.height_in(&it.chars, &self.body, inner).ceil() + 1.0;
            }
            let folds = it.height > FOLDED;
            let text = if folds && !it.open { FOLDED } else { it.height };
            let card = text + 40.0;
            if y + card > 0.0 && y < h {
                let r = [PAD, y, w - 2.0 * PAD, card];
                let here = matches!(self.over, Some(Hit::Entry(j) | Hit::Copy(j) | Hit::Delete(j)) if j == i);
                c.pill(r[0], r[1], r[2], r[3], 12.0, 1.0, if here { OVER } else { CARD });
                c.write(&utf16(&format!("{}  ·  {}", hour(&when), models::short(&it.e.lang))), &self.small, PAD + 14.0, y + 9.0, 1.0, DIM);
                c.right_to_left(models::rtl(&it.e.lang));
                c.write_in(&it.chars, &self.body, PAD + 14.0, y + 29.0, inner, text, 1.0, WHITE);
                c.right_to_left(false);
                let done = self.copied.is_some_and(|(j, at)| j == i && at.elapsed() < Duration::from_millis(1400));
                if folds {
                    self.hits.push((r, Hit::Entry(i)));
                }
                for (right, glyph, hit) in [(58.0, if done { TICK } else { COPY }, Hit::Copy(i)), (32.0, BIN, Hit::Delete(i))] {
                    let x = w - PAD - right;
                    if here || (done && hit == Hit::Copy(i)) {
                        let colour = match hit {
                            Hit::Copy(_) if done => BLUE,
                            Hit::Delete(_) if self.over == Some(hit) => RED,
                            _ if self.over == Some(hit) => WHITE,
                            _ => DIM,
                        };
                        c.write(&utf16(glyph), &self.glyph, x + 5.0, y + 9.0, 1.0, colour);
                    }
                    self.hits.push(([x, y + 2.0, 26.0, 28.0], hit));
                }
                if !folds {
                    // no click, but the buttons show
                    self.hits.insert(0, (r, Hit::Entry(i)));
                }
            }
            y += card + 8.0;
        }
        y
    }

    fn paint_settings(&mut self, c: &Canvas, w: f32, mut y: f32) -> f32 {
        let inner = w - 2.0 * PAD - 28.0;
        let x0 = PAD + 14.0;
        // languages
        let on = settings::dictated();
        let langs: Vec<(usize, &str, Vec<u16>)> = models::available()
            .into_iter()
            .filter_map(|l| packs::LANGS.iter().position(|x| x.0 == l).map(|i| (i, l, utf16(packs::LANGS[i].1))))
            .collect();
        let widths: Vec<f32> = langs.iter().map(|l| c.width(&l.2, &self.body) + 26.0).collect();
        let (mut cx, mut rows, mut places) = (0.0, 0.0, vec![]);
        for l in &widths {
            if cx > 0.0 && cx + l > inner {
                (cx, rows) = (0.0, rows + 1.0);
            }
            places.push((cx, rows));
            cx += l + 7.0;
        }
        let note = utf16(t(T::LanguagesNote));
        let note_h = c.height_in(&note, &self.small, inner);
        let card = 48.0 + note_h + (rows + 1.0) * 37.0 + 10.0;
        c.pill(PAD, y, w - 2.0 * PAD, card, 12.0, 1.0, CARD);
        c.write(&utf16(t(T::Languages)), &self.body, x0, y + 12.0, 1.0, WHITE);
        c.write_in(&note, &self.small, x0, y + 34.0, inner, note_h + 2.0, 1.0, DIM);
        for (((i, code, name), &(cx, row)), l) in langs.iter().zip(&places).zip(&widths) {
            let (cx, cy, hit) = (x0 + cx, y + 46.0 + note_h + row * 37.0, Hit::Lang(*i));
            let on = on.iter().any(|o| o == code);
            let base = if self.over == Some(hit) { [66.0, 66.0, 78.0] } else { [54.0, 54.0, 64.0] };
            c.pill(cx, cy, *l, 30.0, 15.0, 1.0, if on { BLUE } else { base });
            c.write(name, &self.body, cx + 13.0, cy + 5.0, 1.0, if on { DARK } else { WHITE });
            self.hits.push(([cx, cy, *l, 30.0], hit));
        }
        y += card + 8.0;

        // models
        let installed: Vec<(usize, &models::Pack)> = packs::PACKS.iter().enumerate().filter(|(_, p)| p.path().exists()).collect();
        let room = inner - 92.0;
        let rows: Vec<(usize, Vec<u16>, f32, u64, bool)> = installed
            .iter()
            .map(|(i, p)| {
                let sure = self.sure.is_some_and(|s| s.0 == Hit::Model(*i));
                let s = utf16(&if sure { t(T::DeleteSure).to_string() } else { p.names() });
                let size = std::fs::metadata(p.path()).map_or(0, |m| m.len());
                let h = c.height_in(&s, &self.small, room);
                (*i, s, h, size, sure)
            })
            .collect();
        let note = utf16(t(T::ModelsNote));
        let note_h = c.height_in(&note, &self.small, inner);
        let card = 46.0 + note_h + rows.iter().map(|r| r.2 + 16.0).sum::<f32>() + 48.0;
        c.pill(PAD, y, w - 2.0 * PAD, card, 12.0, 1.0, CARD);
        c.write(&utf16(t(T::Models)), &self.body, x0, y + 12.0, 1.0, WHITE);
        c.write_in(&note, &self.small, x0, y + 34.0, inner, note_h + 2.0, 1.0, DIM);
        let mut my = y + 42.0 + note_h;
        for (i, s, h, size, sure) in &rows {
            let hit = Hit::Model(*i);
            c.write_in(s, &self.small, x0, my + 8.0, room, h + 2.0, 1.0, if *sure { RED } else { WHITE });
            let s = utf16(&format!("{} MB", (size + 500_000) / 1_000_000));
            c.write(&s, &self.small, w - PAD - 44.0 - c.width(&s, &self.small), my + 8.0, 1.0, DIM);
            // the last one stays
            if rows.len() > 1 {
                c.write(&utf16(BIN), &self.glyph, w - PAD - 30.0, my + 9.0, 1.0, if *sure || self.over == Some(hit) { RED } else { DIM });
                self.hits.push(([w - PAD - 38.0, my, 32.0, h + 16.0], hit));
            }
            my += h + 16.0;
        }
        let (bx, by, bw) = (x0, my + 5.0, inner);
        let d = DOWNLOAD.lock().unwrap();
        match &*d {
            Some(d) if !d.failed => {
                c.pill(bx, by, bw, 32.0, 10.0, 1.0, OVER);
                c.pill(bx, by, (bw * d.done).max(20.0), 32.0, 10.0, 0.45, BLUE);
                c.write(&utf16(&format!("{}  ·  {:.0} %", models::name(d.lang), d.done * 100.0)), &self.body, bx + 13.0, by + 6.0, 1.0, WHITE);
                c.write(&utf16(CROSS), &self.glyph, bx + bw - 24.0, by + 10.0, 1.0, if self.over == Some(Hit::CancelDownload) { WHITE } else { DIM });
                self.hits.push(([bx + bw - 34.0, by, 34.0, 32.0], Hit::CancelDownload));
            }
            d => {
                let hot = self.over == Some(Hit::AddLanguage);
                c.pill(bx, by, bw, 32.0, 10.0, 1.0, if hot { [66.0, 66.0, 78.0] } else { [54.0, 54.0, 64.0] });
                let s = utf16(t(if d.is_some() { T::NoDownload } else { T::AddLanguage }));
                let l = c.width(&s, &self.body) + 22.0;
                let x = bx + (bw - l) / 2.0;
                let colour = if d.is_some() { RED } else { WHITE };
                c.write(&utf16(PLUS), &self.glyph, x, by + 10.0, 1.0, colour);
                c.write(&s, &self.body, x + 22.0, by + 6.0, 1.0, colour);
                self.hits.push(([bx, by, bw, 32.0], Hit::AddLanguage));
            }
        }
        drop(d);
        y += card + 8.0;

        for (n, (name, note, hit)) in [(T::Live, None, Hit::Live), (T::Save, Some(T::SaveNote), Hit::Save), (T::Autostart, None, Hit::Autostart)].into_iter().enumerate() {
            let (s, room) = (utf16(t(name)), inner - 56.0);
            let sh = c.height_in(&s, &self.body, room);
            let card = sh + if note.is_some() { 42.0 } else { 25.0 };
            c.pill(PAD, y, w - 2.0 * PAD, card, 12.0, 1.0, if self.over == Some(hit) { OVER } else { CARD });
            c.write_in(&s, &self.body, x0, y + 12.0, room, sh + 2.0, 1.0, WHITE);
            if let Some(note) = note {
                c.write(&utf16(t(note)), &self.small, x0, y + 13.0 + sh, 1.0, DIM);
            }
            let v = self.knobs[n];
            let (sx, sy) = (w - PAD - 14.0 - 38.0, y + card / 2.0 - 11.0);
            c.pill(sx, sy, 38.0, 22.0, 11.0, 1.0, std::array::from_fn(|j| 74.0 + (BLUE[j] - 74.0) * v));
            c.pill(sx + 3.0 + 16.0 * v, sy + 3.0, 16.0, 16.0, 8.0, 1.0, [250.0; 3]);
            self.hits.push(([PAD, y, w - 2.0 * PAD, card], hit));
            y += card + 8.0;
        }

        // language of the interface
        let s = utf16(match UI.load(SeqCst) {
            0 => t(T::AsWindows),
            i => words::LANGS[i - 1].1,
        });
        c.pill(PAD, y, w - 2.0 * PAD, 46.0, 12.0, 1.0, if self.over == Some(Hit::Interface) { OVER } else { CARD });
        c.write(&utf16(t(T::Interface)), &self.body, x0, y + 13.0, 1.0, WHITE);
        c.write(&s, &self.body, w - PAD - 34.0 - c.width(&s, &self.body), y + 13.0, 1.0, DIM);
        c.write(&utf16(DOWN), &self.glyph, w - PAD - 28.0, y + 17.0, 1.0, DIM);
        self.hits.push(([PAD, y, w - 2.0 * PAD, 46.0], Hit::Interface));
        y += 54.0;

        if !self.entries.is_empty() {
            let sure = self.sure.is_some_and(|s| s.0 == Hit::Clear);
            let s = utf16(t(if sure { T::ClearSure } else { T::Clear }));
            let hot = self.over == Some(Hit::Clear);
            let colour = if sure { RED } else if hot { OVER } else { CARD };
            c.pill(PAD, y, w - 2.0 * PAD, 44.0, 12.0, 1.0, colour);
            c.write(&s, &self.body, (w - c.width(&s, &self.body)) / 2.0, y + 12.0, 1.0, if sure { DARK } else { RED });
            self.hits.push(([PAD, y, w - 2.0 * PAD, 44.0], Hit::Clear));
            y += 52.0;
        }
        for s in [T::HowHold, T::HowFree] {
            let s = utf16(t(s));
            c.write(&s, &self.small, (w - c.width(&s, &self.small)) / 2.0, y + 8.0, 1.0, DIM);
            y += 20.0;
        }
        y + 8.0
    }

    fn at(&self, x: f32, y: f32) -> Option<Hit> {
        self.hits.iter().rev().find(|(r, _)| has(r, x, y)).map(|h| h.1)
    }

    fn animate(&mut self) {
        self.last = Instant::now();
        unsafe { SetTimer(self.h, 1, 15, None) };
    }

    fn switches(&self) -> [f32; 3] {
        [LIVE.load(SeqCst), HISTORY.load(SeqCst), self.autostart].map(|b| b as u8 as f32)
    }

    /// One step of what is moving; the timer stops when nothing is.
    fn step(&mut self) {
        let dt = self.last.elapsed().as_secs_f32().min(0.1);
        self.last = Instant::now();
        ease(&mut self.scroll, self.scroll_to, dt, 0.06);
        let mut moving = (self.scroll - self.scroll_to).abs() > 0.4;
        if !moving {
            self.scroll = self.scroll_to;
        }
        let to = self.switches();
        for (v, to) in self.knobs.iter_mut().zip(to) {
            ease(v, to, dt, 0.05);
            if (*v - to).abs() < 0.01 {
                *v = to;
            } else {
                moving = true;
            }
        }
        if self.copied.is_some_and(|c| c.1.elapsed() > Duration::from_millis(1400)) {
            self.copied = None;
        }
        if self.sure.is_some_and(|s| s.1.elapsed() > Duration::from_secs(4)) {
            self.sure = None;
        }
        moving |= DOWNLOAD.lock().unwrap().as_ref().is_some_and(|d| !d.failed);
        if !moving && self.copied.is_none() && self.sure.is_none() {
            unsafe { KillTimer(self.h, 1) };
        }
        self.redraw();
    }

    fn scroll_by(&mut self, d: f32) {
        self.scroll_to = (self.scroll_to + d).clamp(0.0, (self.content - (self.size().1 - self.top())).max(0.0));
        self.animate();
    }

    fn click(&mut self, x: f32, y: f32) -> After {
        let hit = self.at(x, y);
        let sure = self.sure.take().is_some_and(|s| Some(s.0) == hit);
        let flip = |b: &AtomicBool| {
            b.fetch_xor(true, SeqCst);
            settings::save();
        };
        match hit {
            Some(Hit::Tab(s)) if s != self.settings => {
                self.settings = s;
                (self.scroll, self.scroll_to) = (0.0, 0.0);
                self.autostart = settings::autostart();
                self.knobs = self.switches();
                self.fit();
            }
            Some(Hit::Entry(i)) => self.entries[i].open ^= true,
            Some(Hit::Copy(i)) => {
                self.copied = Some((i, Instant::now()));
                self.animate();
                return After::Copy(self.entries[i].e.text.clone());
            }
            Some(Hit::Delete(i)) => {
                history::delete(&self.entries.remove(i).e);
                (self.over, self.copied) = (None, None);
                self.search();
            }
            Some(Hit::Lang(i)) => {
                settings::toggle(packs::LANGS[i].0);
                crate::reload();
            }
            Some(Hit::Model(i)) if sure => models::delete(&packs::PACKS[i]),
            Some(hit @ (Hit::Model(_) | Hit::Clear)) if !sure => self.sure = Some((hit, Instant::now())),
            Some(Hit::AddLanguage) => return After::AddLanguage,
            Some(Hit::CancelDownload) => models::cancel(),
            Some(Hit::Live) => flip(&LIVE),
            Some(Hit::Save) => flip(&HISTORY),
            Some(Hit::Autostart) => {
                settings::set_autostart(!self.autostart);
                self.autostart = settings::autostart();
            }
            Some(Hit::Interface) => return After::ChooseInterface,
            Some(Hit::Clear) => {
                history::clear();
                self.read();
            }
            Some(Hit::Thumb) => {
                self.drag = Some(y - self.thumb().0);
                return After::Capture;
            }
            _ => {}
        }
        self.animate();
        self.redraw();
        After::Nothing
    }

    fn mouse(&mut self, x: f32, y: f32) {
        if let Some(grab) = self.drag {
            let (h, l) = (self.size().1, self.thumb().1);
            let (top, most) = (self.top(), (self.content - (h - self.top())).max(0.0));
            self.scroll = ((y - grab - top - 4.0) / (h - top - 8.0 - l).max(1.0)).clamp(0.0, 1.0) * most;
            self.scroll_to = self.scroll;
            return self.redraw();
        }
        let over = self.at(x, y);
        if over != self.over {
            self.over = over;
            self.redraw();
        }
    }
}

/// What must wait until the panel is free again: these make Windows call back into it.
enum After {
    Nothing,
    Copy(String),
    ChooseInterface,
    AddLanguage,
    Capture,
}

/// Shows a menu at the mouse and returns the choice, or 0.
unsafe fn pick(h: HWND, m: HMENU) -> usize {
    let mut p: POINT = std::mem::zeroed();
    GetCursorPos(&mut p);
    let i = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTALIGN, p.x, p.y, 0, h, null());
    DestroyMenu(m);
    i as usize
}

unsafe fn after(h: HWND, a: After) {
    match a {
        After::Nothing => {}
        After::Copy(s) => crate::paste::copy(&s),
        After::Capture => {
            SetCapture(h);
        }
        After::AddLanguage => {
            let have = models::available();
            let m = CreatePopupMenu();
            let mut n = 0;
            for (i, (code, name)) in packs::LANGS.iter().enumerate().filter(|(_, l)| !have.contains(&l.0)) {
                // in columns
                let column = if n > 0 && n % 20 == 0 { MF_MENUBARBREAK } else { 0 };
                n += 1;
                let mb = packs::PACKS.iter().find(|p| p.langs.contains(code)).map_or(0, |p| (p.size + 500_000) / 1_000_000);
                AppendMenuW(m, MF_STRING | column, i + 1, wide(&format!("{name}\t{mb} MB")).as_ptr());
            }
            let i = pick(h, m);
            if i > 0 {
                models::download(packs::LANGS[i - 1].0);
                with(Panel::animate);
            }
        }
        After::ChooseInterface => {
            let m = CreatePopupMenu();
            let now = UI.load(SeqCst);
            for i in 0..=words::LANGS.len() {
                let s = if i == 0 { t(T::AsWindows) } else { words::LANGS[i - 1].1 };
                AppendMenuW(m, MF_STRING | if i == now { MF_CHECKED } else { 0 }, i + 1, wide(s).as_ptr());
            }
            let i = pick(h, m);
            if i > 0 {
                UI.store(i - 1, SeqCst);
                settings::save();
                InvalidateRect(h, null(), 0);
                crate::ui::language_changed();
            }
        }
    }
}

fn with<R>(f: impl FnOnce(&mut Panel) -> R) -> Option<R> {
    PANEL.with(|p| p.try_borrow_mut().ok()?.as_mut().map(f))
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let point = |k: f32| ((l as i16) as f32 / k, ((l >> 16) as i16) as f32 / k);
    match m {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            with(|p| p.paint(dc));
            EndPaint(h, &ps);
        }
        WM_ERASEBKGND => return 1,
        WM_CTLCOLOREDIT => {
            let rgb = |c: Rgb| c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16;
            SetTextColor(w as HDC, rgb(WHITE));
            SetBkColor(w as HDC, rgb(CARD));
            SetDCBrushColor(w as HDC, rgb(CARD));
            return GetStockObject(DC_BRUSH) as LRESULT;
        }
        WM_COMMAND if (w >> 16) as u32 == EN_CHANGE => {
            with(|p| {
                (p.scroll, p.scroll_to) = (0.0, 0.0);
                p.search()
            });
        }
        WM_SIZE if w as u32 != SIZE_MINIMIZED => {
            with(Panel::fit);
        }
        WM_GETMINMAXINFO => {
            let k = GetDpiForWindow(h) as f32 / 96.0;
            (*(l as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (380.0 * k) as i32, y: (360.0 * k) as i32 };
        }
        WM_DPICHANGED => {
            with(|p| p.fonts(w as u32 & 0xFFFF));
            let r = &*(l as *const RECT);
            SetWindowPos(h, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            with(Panel::fit);
        }
        WM_MOUSEWHEEL => {
            with(|p| p.scroll_by(-((w >> 16) as i16 as f32) * 0.75));
        }
        WM_MOUSEMOVE => {
            with(|p| p.mouse(point(p.k).0, point(p.k).1));
            let mut e = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut e);
        }
        WM_MOUSELEAVE => {
            with(|p| {
                p.over = None;
                p.redraw()
            });
        }
        WM_LBUTTONDOWN => {
            if let Some(a) = with(|p| p.click(point(p.k).0, point(p.k).1)) {
                after(h, a);
            }
        }
        WM_LBUTTONUP => {
            if with(|p| p.drag.take()).flatten().is_some() {
                ReleaseCapture();
            }
        }
        WM_SETCURSOR if (l & 0xFFFF) as u32 == HTCLIENT => {
            let hand = with(|p| match p.over {
                None | Some(Hit::Thumb) => false,
                Some(Hit::Entry(i)) => p.entries.get(i).is_some_and(|e| e.height > FOLDED),
                _ => true,
            });
            if w as HWND != h {
                return DefWindowProcW(h, m, w, l);
            }
            SetCursor(LoadCursorW(null_mut(), if hand == Some(true) { IDC_HAND } else { IDC_ARROW }));
            return 1;
        }
        WM_TIMER => {
            with(Panel::step);
        }
        WM_DESTROY => {
            let p = PANEL.with(|p| p.borrow_mut().take());
            if let Some(p) = p {
                DeleteObject(p.edit_font);
            }
        }
        _ => return DefWindowProcW(h, m, w, l),
    }
    0
}

/// Keys the search box would keep to itself. True: used.
pub fn key(m: &MSG) -> bool {
    if m.message != WM_KEYDOWN {
        return false;
    }
    let Some(h) = with(|p| p.h).filter(|&h| m.hwnd == h || unsafe { IsChild(h, m.hwnd) } != 0) else { return false };
    let page = |d: f32| with(|p| p.scroll_by(d * (p.size().1 - p.top() - 40.0)));
    match m.wParam as u16 {
        VK_ESCAPE => {
            unsafe { DestroyWindow(h) };
        }
        VK_NEXT => drop(page(1.0)),
        VK_PRIOR => drop(page(-1.0)),
        VK_DOWN => drop(page(0.15)),
        VK_UP => drop(page(-0.15)),
        _ => return false,
    }
    true
}

/// Something was dictated.
pub fn refresh() {
    with(Panel::read);
}

pub fn is_open() -> bool {
    with(|_| ()).is_some()
}

pub fn open() {
    unsafe {
        if let Some(h) = with(|p| p.h) {
            ShowWindow(h, SW_RESTORE);
            SetForegroundWindow(h);
            return;
        }
        let class = wide("DictadoPanel");
        let mut c: WNDCLASSW = std::mem::zeroed();
        c.lpfnWndProc = Some(proc);
        c.hInstance = GetModuleHandleW(null());
        c.lpszClassName = class.as_ptr();
        c.style = CS_HREDRAW | CS_VREDRAW;
        RegisterClassW(&c); // the second time it just fails
        let h = CreateWindowExW(0, class.as_ptr(), wide("Dictado").as_ptr(), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, CW_USEDEFAULT, 0, 100, 100, null_mut(), null_mut(), c.hInstance, null());
        // dark title bar of the window's own colour (Windows 11; ignored before)
        for (what, v) in [(20, 1u32), (35, 0x1D1818)] {
            DwmSetWindowAttribute(h, what, &v as *const _ as _, 4);
        }
        // in the middle of the screen the mouse is on
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        let mut p: POINT = std::mem::zeroed();
        GetCursorPos(&mut p);
        GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut mi);
        let a = mi.rcWork;
        SetWindowPos(h, null_mut(), a.left, a.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        let dpi = GetDpiForWindow(h);
        let k = dpi as f32 / 96.0;
        let (w, t) = ((460.0 * k) as i32, ((640.0 * k) as i32).min(a.bottom - a.top));
        SetWindowPos(h, null_mut(), (a.left + a.right - w) / 2, (a.top + a.bottom - t) / 2, w, t, SWP_NOZORDER | SWP_NOACTIVATE);
        for (which, size) in [(ICON_SMALL, 16.0), (ICON_BIG, 32.0)] {
            SendMessageW(h, WM_SETICON, which as usize, crate::ui::icon((size * k) as i32) as LPARAM);
        }
        let edit = CreateWindowExW(0, wide("EDIT").as_ptr(), null(), WS_CHILD | ES_AUTOHSCROLL as u32, 0, 0, 10, 10, h, null_mut(), c.hInstance, null());
        let mut p = Panel {
            h,
            edit,
            edit_font: null_mut(),
            k,
            c: None,
            body: Font::new("Segoe UI", 14.0, false),
            small: Font::new("Segoe UI", 12.0, false),
            bold: Font::new("Segoe UI Semibold", 14.0, false),
            glyph: Font::new("Segoe MDL2 Assets", 13.0, false),
            settings: false,
            entries: vec![],
            found: vec![],
            hits: vec![],
            over: None,
            scroll: 0.0,
            scroll_to: 0.0,
            content: 0.0,
            drag: None,
            copied: None,
            sure: None,
            autostart: settings::autostart(),
            knobs: [0.0; 3],
            last: Instant::now(),
        };
        p.fonts(dpi);
        p.read();
        PANEL.with(|x| *x.borrow_mut() = Some(p));
        with(Panel::fit);
        ShowWindow(h, SW_SHOW);
        SetForegroundWindow(h);
        SetFocus(edit);
    }
}

/// For tests: shows the settings.
pub fn show_settings() {
    with(|p| {
        p.settings = true;
        p.knobs = p.switches();
        p.fit()
    });
}
