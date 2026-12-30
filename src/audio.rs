//! The default microphone, open only while dictating.
use crate::engine::RATE;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Media::Audio::*;
use windows_sys::Win32::System::Threading::*;

const BLOCK: usize = RATE / 50; // 20 ms
const BLOCKS: usize = 50;

pub struct Mic {
    h: HWAVEIN,
    ready: HANDLE,
    // Windows keeps pointers into these: never moved or resized while open
    hdr: Vec<WAVEHDR>,
    _pcm: Vec<i16>,
    next: usize,
}

impl Mic {
    pub fn open() -> Result<Mic, String> {
        let fmt = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: RATE as u32,
            nAvgBytesPerSec: 2 * RATE as u32,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        unsafe {
            let ready = CreateEventW(null_mut(), 0, 0, null_mut());
            let mut h = null_mut();
            let e = waveInOpen(&mut h, WAVE_MAPPER, &fmt, ready as usize, 0, CALLBACK_EVENT);
            if e != 0 {
                CloseHandle(ready);
                return Err(format!("waveInOpen {e}"));
            }
            let mut pcm = vec![0i16; BLOCK * BLOCKS];
            let mut hdr: Vec<WAVEHDR> = vec![std::mem::zeroed(); BLOCKS];
            for (i, w) in hdr.iter_mut().enumerate() {
                w.lpData = pcm.as_mut_ptr().add(i * BLOCK) as _;
                w.dwBufferLength = 2 * BLOCK as u32;
                waveInPrepareHeader(h, w, size_of::<WAVEHDR>() as u32);
                waveInAddBuffer(h, w, size_of::<WAVEHDR>() as u32);
            }
            let mic = Mic { h, ready, hdr, _pcm: pcm, next: 0 };
            match waveInStart(h) {
                0 => Ok(mic),
                e => Err(format!("waveInStart {e}")),
            }
        }
    }

    /// What has been recorded since the last call; waits up to 20 ms for it.
    pub fn read(&mut self) -> Vec<f32> {
        unsafe { WaitForSingleObject(self.ready, 20) };
        self.drain(true)
    }

    fn drain(&mut self, again: bool) -> Vec<f32> {
        let mut out = Vec::new();
        for _ in 0..BLOCKS {
            let w = &mut self.hdr[self.next];
            unsafe {
                if std::ptr::read_volatile(&raw const w.dwFlags) & WHDR_DONE == 0 {
                    break;
                }
                let x = std::slice::from_raw_parts(w.lpData as *const i16, w.dwBytesRecorded as usize / 2);
                out.extend(x.iter().map(|&v| v as f32 / 32768.0));
                w.dwFlags &= !WHDR_DONE;
                w.dwBytesRecorded = 0;
                if again {
                    waveInAddBuffer(self.h, w, size_of::<WAVEHDR>() as u32);
                }
            }
            self.next = (self.next + 1) % BLOCKS;
        }
        out
    }

    /// The rest, down to the last sample.
    pub fn close(mut self) -> Vec<f32> {
        unsafe { waveInReset(self.h) };
        self.drain(false)
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        unsafe {
            waveInReset(self.h);
            for w in &mut self.hdr {
                waveInUnprepareHeader(self.h, w, size_of::<WAVEHDR>() as u32);
            }
            waveInClose(self.h);
            CloseHandle(self.ready);
        }
    }
}
