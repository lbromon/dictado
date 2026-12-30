//! What was dictated, in history.txt next to the program and nowhere else. A line each: time, language, text.
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

static FILE: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Seconds since 1970.
    pub at: u64,
    pub lang: String,
    pub text: String,
}

fn path() -> PathBuf {
    crate::dir().join("history.txt")
}

fn to_line(e: &Entry) -> String {
    let t = e.text.replace('\\', r"\\").replace('\n', r"\n").replace('\r', "").replace('\t', " ");
    format!("{}\t{}\t{t}\n", e.at, e.lang)
}

fn from_line(l: &str) -> Option<Entry> {
    let mut p = l.splitn(3, '\t');
    let (at, lang, t) = (p.next()?.parse().ok()?, p.next()?.to_string(), p.next()?);
    let mut text = String::with_capacity(t.len());
    let mut c = t.chars();
    while let Some(ch) = c.next() {
        text.push(match ch {
            '\\' => match c.next() {
                Some('n') => '\n',
                Some(x) => x,
                None => '\\',
            },
            x => x,
        });
    }
    Some(Entry { at, lang, text })
}

pub fn add(lang: &str, text: &str) {
    let _l = FILE.lock().unwrap();
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let line = to_line(&Entry { at, lang: lang.into(), text: text.into() });
    let r = fs::OpenOptions::new().create(true).append(true).open(path()).and_then(|mut f| f.write_all(line.as_bytes()));
    if let Err(e) = r {
        crate::log(&format!("history: {e}"));
    }
}

/// Newest first.
pub fn load() -> Vec<Entry> {
    let _l = FILE.lock().unwrap();
    let b = fs::read(path()).unwrap_or_default();
    String::from_utf8_lossy(&b).lines().rev().filter_map(from_line).collect()
}

pub fn delete(e: &Entry) {
    let _l = FILE.lock().unwrap();
    let Ok(b) = fs::read(path()) else { return };
    let s = String::from_utf8_lossy(&b);
    let mut gone = false;
    let mut rest = String::with_capacity(s.len());
    for l in s.lines() {
        if !gone && from_line(l).as_ref() == Some(e) {
            gone = true;
        } else {
            rest.push_str(l);
            rest.push('\n');
        }
    }
    // never half a history: the new one replaces the old in one go
    let tmp = path().with_extension("tmp");
    if let Err(e) = fs::write(&tmp, rest).and_then(|_| fs::rename(&tmp, path())) {
        crate::log(&format!("history: {e}"));
    }
}

pub fn clear() {
    let _l = FILE.lock().unwrap();
    if let Err(e) = fs::write(path(), "") {
        crate::log(&format!("history: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_round_trip() {
        for t in ["Hola, ¿qué tal?", "a\nb\n\nc", r"C:\new\temp \\ \", "日本語", ""] {
            let e = Entry { at: 5, lang: "es".into(), text: t.into() };
            let l = to_line(&e);
            assert_eq!(l.lines().count(), 1);
            assert_eq!(from_line(l.trim_end_matches('\n')), Some(e));
        }
        assert_eq!(from_line("garbage"), None);
    }

    #[test]
    fn file() {
        // next to the test program
        clear();
        for t in ["one", "two", "two", "three"] {
            add("en", t);
        }
        let l = load();
        assert_eq!(l.iter().map(|e| &e.text[..]).collect::<Vec<_>>(), ["three", "two", "two", "one"]);
        delete(&l[1]);
        assert_eq!(load().iter().map(|e| &e.text[..]).collect::<Vec<_>>(), ["three", "two", "one"]);
        clear();
        assert_eq!(load(), []);
    }
}
