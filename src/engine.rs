//! Speech -> text. Recognition runs while you are still talking, so little is left to do on release.
use crate::models::{self, Pack};
use std::path::{Path, PathBuf};
use tinyasr::{lid, Event, Models, Options, Session, Transcription, Word};

pub const RATE: usize = 16_000;
/// Language detection while talking: the first try, then again this often until sure (or until `LID_LAST`).
const LID_FIRST: usize = RATE * 3 / 2;
const LID_STEP: usize = RATE / 2;
const LID_LAST: usize = 5 * RATE;
/// At least this sure is never checked again (measured on 42 recordings: no mistakes, from 1 s of speech on).
const SURE: f32 = 0.85;
/// Less than this is too little to start showing text in that language.
const GUESS: f32 = 0.5;

pub struct Engine {
    /// Of the languages in use only.
    packs: Vec<(&'static Pack, Models)>,
    threads: usize,
    dir: PathBuf,
    lid: lid::Model,
}

impl Engine {
    pub fn load(dir: &Path, threads: usize) -> Result<Engine, String> {
        let read = |f: &str| std::fs::read(dir.join(f)).map_err(|e| format!("{f}: {e}"));
        let mut lid = lid::Model::from_bytes(&read("tinylid.bin")?)?;
        lid.set_vad(&read("silero_vad.onnx")?)?;
        lid.set_threads(threads);
        Ok(Engine { packs: Vec::new(), lid, threads, dir: dir.into() })
    }

    /// Loads what these languages need and lets go of the rest. True: something changed.
    pub fn prepare(&mut self, langs: &[String]) -> Result<bool, String> {
        let want = models::needed(langs, &models::installed());
        let before = self.packs.len();
        self.packs.retain(|(p, _)| want.iter().any(|w| w.file == p.file));
        let mut changed = self.packs.len() != before;
        for p in want {
            if self.packs.iter().any(|(q, _)| q.file == p.file) {
                continue;
            }
            let mut m = Models::load_file(p.path(), self.dir.join("silero_vad.onnx")).map_err(|e| format!("{}: {e}", p.file))?;
            m.set_para_file(Some(&self.dir.join("tinypar.tpar")))?;
            m.set_threads(self.threads);
            self.packs.push((p, m));
            changed = true;
        }
        if self.packs.is_empty() { Err("no model for the languages chosen".into()) } else { Ok(changed) }
    }

    fn pack(&self, lang: &str) -> Result<&Models, String> {
        self.packs.iter().find(|(p, _)| p.langs.contains(&lang)).map(|(_, m)| m).ok_or(format!("no model for {lang}"))
    }

    /// `langs`: the languages to choose among; just one skips detection.
    pub fn job(&self, langs: Vec<String>) -> Job<'_> {
        Job { e: self, next_lid: if langs.len() == 1 { 0 } else { LID_FIRST }, langs, pcm: Vec::new(), run: None }
    }
}

struct Run<'e> {
    lang: String,
    sure: bool,
    s: Session<'e>,
    fed: usize,
    words: Vec<Word>,
    /// Not final yet: re-heard with full context, and the newest ones.
    open: Vec<Word>,
    tail: Vec<Word>,
}

impl Run<'_> {
    /// Whether the text changed.
    fn take(&mut self, events: Vec<Event>) -> bool {
        let mut changed = false;
        for e in events {
            match e {
                Event::Commit(w) => self.words.extend(w),
                Event::Replace(w) => self.words = w,
                Event::Partial { open, tail } => (self.open, self.tail) = (open, tail),
                Event::Eou { .. } => continue,
            }
            changed = true;
        }
        changed
    }
}

/// One dictation. The same live pass gives the text on screen and the final one: on 30 recordings it made fewer
/// mistakes (8.1 % of the words) than a separate pass over the finished recording (10.3 %), and is as quick to end.
pub struct Job<'e> {
    e: &'e Engine,
    langs: Vec<String>,
    pcm: Vec<f32>,
    /// Samples at which to detect the language next.
    next_lid: usize,
    run: Option<Run<'e>>,
}

#[derive(Default)]
pub struct Preview {
    /// And whether it goes without a space before it.
    pub words: Vec<(String, bool)>,
    pub settled: usize,
    pub lang: String,
}

pub struct Output {
    pub text: String,
    pub lang: String,
}

impl<'e> Job<'e> {
    fn detect(&self) -> Option<(String, f32)> {
        if let [one] = &self.langs[..] {
            return Some((one.clone(), 1.0));
        }
        let l: Vec<&str> = self.langs.iter().map(String::as_str).collect();
        self.e.lid.detect(&self.pcm, &l)
    }

    fn choose_language(&mut self) -> Result<(), String> {
        if self.pcm.len() < self.next_lid || self.run.as_ref().is_some_and(|r| r.sure) {
            return Ok(());
        }
        self.next_lid += LID_STEP;
        if self.run.is_some() && self.next_lid > LID_LAST {
            self.next_lid = usize::MAX;
        }
        let Some((lang, p)) = self.detect().filter(|d| d.1 >= GUESS) else { return Ok(()) };
        match &mut self.run {
            Some(r) if r.lang == lang => r.sure = p >= SURE,
            _ => {
                // a session hears everything again from the start
                let opt = Options { low_cpu: true, ..Default::default() };
                let s = Session::new(self.e.pack(&lang)?, &lang, opt)?;
                self.run = Some(Run { lang, sure: p >= SURE, s, fed: 0, words: vec![], open: vec![], tail: vec![] });
            }
        }
        Ok(())
    }

    /// Whether there is something new to show.
    pub fn push(&mut self, x: &[f32]) -> Result<bool, String> {
        self.pcm.extend_from_slice(x);
        self.choose_language()?;
        let Some(r) = &mut self.run else { return Ok(false) };
        let ev = r.s.push(&self.pcm[r.fed..]);
        r.fed = self.pcm.len();
        Ok(r.take(ev))
    }

    /// The words so far, how many of them are settled, and the language.
    pub fn preview(&self) -> Preview {
        let Some(r) = &self.run else { return Default::default() };
        let w = r.words.iter().chain(&r.open).chain(&r.tail).map(|w| (w.text.trim().to_string(), w.join)).filter(|w| !w.0.is_empty()).collect();
        Preview { words: w, settled: r.words.len() + r.open.len(), lang: r.lang.clone() }
    }

    /// None: nobody spoke.
    pub fn finish(mut self) -> Result<Option<Output>, String> {
        let mut lang = self.run.as_ref().map_or(String::new(), |r| r.lang.clone());
        // An unsure guess heard only the first seconds: check it against everything.
        if !self.run.as_ref().is_some_and(|r| r.sure) {
            let Some((l, _)) = self.detect() else { return Ok(None) };
            lang = l;
        }
        let words = match self.run.take().filter(|r| r.lang == lang) {
            Some(mut r) => {
                let ev = r.s.finish();
                r.take(ev);
                r.words
            }
            // too short to have started, or in the wrong language: all at once
            None => {
                let mut t = Transcription::new(self.e.pack(&lang)?, &lang, tinyasr::DEFAULT_BEAM)?;
                t.push(&self.pcm);
                t.finish();
                t.flatten().collect()
            }
        };
        let text = join(&words);
        Ok((!text.is_empty()).then_some(Output { text, lang }))
    }
}

/// Paragraph breaks arrive as words made of newlines.
pub fn join(words: &[Word]) -> String {
    let mut s = String::new();
    for w in words {
        if !s.is_empty() && !w.join && !s.ends_with('\n') && !w.text.starts_with('\n') {
            s.push(' ');
        }
        s.push_str(&w.text);
    }
    s.trim().to_string()
}
