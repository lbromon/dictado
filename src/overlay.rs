//! What floats at the bottom of the screen while dictating: a sound wave, and above it the words as they are heard.
use crate::engine::Preview;
use crate::gfx::*;
use crate::ui::Show;
use std::ptr::null_mut;
use std::time::Instant;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// All sizes at 96 dpi.
const W: f32 = 620.0;
const H: f32 = 150.0;
const ROW: f32 = 38.0;
const LINE: f32 = 23.0;
const LINES: usize = 3;
const MARGIN: f32 = 20.0;
const WRAP: f32 = 540.0;
const SPACE: f32 = 4.3;
const BARS: usize = 23;
const STEP: f32 = 6.0;

struct Word {
    text: String,
    chars: Vec<u16>,
    width: f32,
    /// Without a space before it.
    join: bool,
    /// 0..1: how far its entrance has got; negative: still waiting for its turn.
    born: f32,
    /// 0..1: how settled it looks.
    solid: f32,
    x: f32,
    line: f32,
}

pub struct Overlay {
    h: HWND,
    c: Canvas,
    font: Font,
    small: Font,
    at: POINT,


    last: Instant,
    start: Instant,
    words: Vec<Word>,
    settled: usize,
    lang: String,
    /// The last thing shown: it stays while fading out.
    look: Show,
    seen: f32,
    width: f32,
    lines: f32,
    text_h: f32,
    scroll: f32,
    level: f32,
    bars: [f32; BARS],
    colour: Rgb,
}

impl Overlay {
    pub fn new(h: HWND) -> Option<Overlay> {
        unsafe {
            // the screen being worked on
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY), &mut mi);
            let a = mi.rcWork;
            SetWindowPos(h, HWND_TOPMOST, a.left, a.top, 0, 0, SWP_NOACTIVATE | SWP_NOSIZE);
            let k = GetDpiForWindow(h) as f32 / 96.0;
            let size = SIZE { cx: (W * k) as i32, cy: (H * k) as i32 };
            let at = POINT { x: (a.left + a.right - size.cx) / 2, y: a.bottom - size.cy - (6.0 * k) as i32 };

            Some(Overlay {
                h,
                c: Canvas::new(size, k)?,
                font: Font::new("Segoe UI", 15.5, false),
                small: Font::new("Segoe UI", 10.5, true),
                at,
                last: Instant::now(),
                start: Instant::now(),
                words: Vec::new(),
                settled: 0,
                lang: String::new(),
                look: Show::Working,
                seen: 0.0,
                width: 120.0,
                lines: 0.0,
                text_h: 0.0,
                scroll: 0.0,
                level: 0.0,
                bars: [0.0; BARS],
                colour: BLUE,
            })
        }
    }

    fn set_text(&mut self, Preview { words: texts, settled, lang }: Preview) {
        (self.settled, self.lang) = (settled, lang);
        self.words.truncate(texts.len());
        let plain = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
        let mut new = 0;
        for (i, (t, join)) in texts.into_iter().enumerate() {
            if self.words.get(i).is_some_and(|w| w.text == t) {
                continue;
            }
            let chars: Vec<u16> = utf16(&t);
            let width = self.c.width(&chars, &self.font);
            if let Some(w) = self.words.get_mut(i) {
                // corrected: only a real change shows
                if plain(&w.text) != plain(&t) {
                    w.born = w.born.min(0.35);
                    w.solid = 0.0;
                }
                (w.text, w.chars, w.width, w.join) = (t, chars, width, join);
            } else {
                self.words.push(Word { text: t, chars, width, join, born: -0.18 * new as f32, solid: 0.0, x: 0.0, line: 0.0 });
                new += 1;
            }
        }
        let (mut x, mut line) = (0.0, 0);
        self.lines = 0.0;
        for w in &mut self.words {
            if x > 0.0 && x + SPACE + w.width > WRAP {
                (x, line) = (0.0, line + 1);
            } else if x > 0.0 && !w.join {
                x += SPACE;
            }
            (w.x, w.line) = (x, line as f32);
            x += w.width;
            self.lines = line as f32 + 1.0;
        }
    }

    fn text_width(&self) -> f32 {
        let top = self.lines - LINES as f32;
        self.words.iter().filter(|w| w.line >= top).map(|w| w.x + w.width).fold(0.0, f32::max)
    }

    /// Draws the next frame. False: there is nothing left to show.
    pub fn frame(&mut self, show: Show, news: Option<Preview>, level: f32) -> bool {
        let dt = self.last.elapsed().as_secs_f32().min(0.1);
        self.last = Instant::now();
        if let Some(t) = news {
            self.set_text(t);
        }
        let there = show != Show::Nothing;
        if there {
            self.look = show;
        } else if self.seen < 0.02 {
            return false;
        }
        ease(&mut self.seen, there as u8 as f32, dt, if there { 0.07 } else { 0.06 });

        let note = match &self.look {
            Show::Note(s) => Some(utf16(s)),
            _ => None,
        };
        let working = self.look == Show::Working;
        let c = match self.look {
            Show::Listening { hands_free: true } => WHITE,
            Show::Listening { .. } => BLUE,
            _ => AMBER,
        };
        for (v, to) in self.colour.iter_mut().zip(c) {
            ease(v, to, dt, 0.12);
        }

        let rows = if note.is_some() { 0.0 } else { self.lines.min(LINES as f32) };
        let wave = (BARS - 1) as f32 * STEP + 3.0;
        let want = match &note {
            Some(s) => self.c.width(s, &self.font) + 44.0,
            None => (wave + 84.0).max(if rows > 0.0 { self.text_width() + 2.0 * MARGIN } else { 0.0 }),
        };
        ease(&mut self.width, want, dt, 0.09);
        let mut text_h = self.text_h;
        ease(&mut text_h, if rows > 0.0 { rows * LINE + 12.0 } else { 0.0 }, dt, 0.09);
        self.text_h = text_h;
        ease(&mut self.scroll, (self.lines - LINES as f32).max(0.0), dt, 0.11);

        // the wave: each bar sways at its own pace, as high as the voice is loud
        let tau = if level > self.level { 0.04 } else { 0.16 };
        ease(&mut self.level, level, dt, tau);
        let t = self.start.elapsed().as_secs_f32();
        for i in 0..BARS {
            let u = i as f32 / (BARS - 1) as f32 * 2.0 - 1.0;
            let to = if working {
                // a ripple running along while the last words are written
                let d = (t * 1.6).fract() * 3.0 - 1.5 - u;
                0.08 + 0.55 * (-d * d * 9.0).exp()
            } else {
                let sway = 0.62 + 0.38 * (t * (6.0 + 2.6 * (i as f32 * 1.7).sin()) + i as f32 * 2.1).sin();
                0.07 + self.level * (1.0 - 0.72 * u * u) * sway
            };
            ease(&mut self.bars[i], to, dt, 0.05);
        }

        let settled = self.settled;
        for (i, w) in self.words.iter_mut().enumerate() {
            w.born = (w.born + dt / 0.22).min(1.0);
            ease(&mut w.solid, (i < settled || working) as u8 as f32, dt, 0.15);
        }

        unsafe {
            self.c.clear(0);
            let ht = ROW + self.text_h;
            let (x, y) = ((W - self.width) / 2.0, H - 10.0 - ht + (1.0 - self.seen) * 8.0);
            let radius = 19.0;
            for (grow, a) in [(4.0, 0.05), (2.5, 0.07), (1.0, 0.16)] {
                self.c.pill(x - grow, y - grow + 1.5, self.width + 2.0 * grow, ht + 2.0 * grow, radius + grow, a, [0.0; 3]);
            }
            self.c.pill(x, y, self.width, ht, radius, 0.96, DARK);

            let mid = H - 10.0 - ROW / 2.0 + (1.0 - self.seen) * 8.0;
            if let Some(s) = &note {
                self.c.write(s, &self.font, x + 22.0, mid - 10.5, 1.0, WHITE);
            } else {
                if self.text_h > 1.0 {
                    self.c.clip(x, y + 5.0, self.width, self.text_h - 5.0);
                    let rtl = crate::models::rtl(&self.lang);
                    for w in &self.words {
                        let row = w.line - self.scroll;
                        if w.born <= 0.0 || row < -1.0 || row > LINES as f32 {
                            continue;
                        }
                        let e = 1.0 - (1.0 - w.born).powi(3);
                        // lines scrolled out fade as they leave
                        let a = e * (1.0 + row.min(0.0)) * (0.5 + 0.5 * w.solid);
                        // right to left: mirrored
                        let at = if rtl { x + self.width - MARGIN - w.x - w.width } else { x + MARGIN + w.x };
                        self.c.write(&w.chars, &self.font, at, y + 9.0 + row * LINE + (1.0 - e) * 9.0, a, WHITE);
                    }
                    self.c.unclip();
                }
                let left = W / 2.0 - wave / 2.0;
                let pulse = 0.75 + 0.25 * (t * 3.2).sin();
                self.c.pill(left - 21.0, mid - 4.0, 8.0, 8.0, 4.0, pulse, self.colour);
                for (i, v) in self.bars.iter().enumerate() {
                    let h = (v * 26.0).clamp(3.0, 26.0);
                    // from the accent colour to white with loudness
                    let m = (v * 1.3).min(1.0);
                    let c: Rgb = std::array::from_fn(|j| WHITE[j] + (self.colour[j] - WHITE[j]) * m);
                    self.c.pill(left + i as f32 * STEP, mid - h / 2.0, 3.0, h, 1.5, 0.55 + 0.45 * m, c);
                }
                let code = utf16(&crate::models::short(&self.lang));
                self.c.write(&code, &self.small, left + wave + 11.0, mid - 7.0, 0.6, WHITE);
            }

            self.c.flush();
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: (self.seen * 255.0) as u8, AlphaFormat: AC_SRC_ALPHA as u8 };
            UpdateLayeredWindow(self.h, null_mut(), &self.at, &self.c.size, self.c.dc, &POINT { x: 0, y: 0 }, 0, &blend, ULW_ALPHA);
            if IsWindowVisible(self.h) == 0 {
                SetWindowPos(self.h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
            }
        }
        true
    }
}
