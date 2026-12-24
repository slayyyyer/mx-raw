//! What is heard: your engine and that of the lap you ride against, mixed and handed to Windows.
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows::Win32::Media::Audio::*;
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};

use crate::noise::{Engine, Table};

const RATE: f64 = 48000.0;
const SOFT: f64 = 0.012; // seconds in which most of a change comes through
const GAIN: f64 = 0.7;
const AHEAD: i64 = 300_000; // how much is made in advance, in tenths of a millionth of a second

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Voice {
    pub rpm: f64,
    pub gas: f64,
    pub loud: f64, // 0 to 1
}

/// Yours, and the other's.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Heard {
    pub voices: [Voice; 2],
}

#[derive(Default)]
pub struct Mix {
    pub engines: [Option<Engine>; 2],
    now: [Voice; 2],
}

impl Mix {
    /// The next moment, for a left and a right ear in turn.
    pub fn fill(&mut self, h: &Heard, out: &mut [f32]) {
        let k = 1.0 - (-1.0 / RATE / SOFT).exp();
        for pair in out.chunks_mut(2) {
            let mut sum = 0.0;
            for ((e, now), to) in self.engines.iter_mut().zip(&mut self.now).zip(&h.voices) {
                for (v, to) in [(&mut now.rpm, to.rpm), (&mut now.gas, to.gas), (&mut now.loud, to.loud)] {
                    *v += (to - *v) * k;
                }
                if let Some(e) = e.as_mut().filter(|_| now.loud > 1e-4) {
                    sum += e.next(now.rpm, now.gas, RATE) as f64 * now.loud * GAIN;
                }
            }
            pair.fill(sum.clamp(-1.0, 1.0) as f32);
        }
    }
}

type Tables = [Option<Table>; 2];

/// The sound while this lives.
pub struct Sound {
    heard: Arc<Mutex<Heard>>,
    tables: Sender<Tables>,
}

impl Sound {
    pub fn start() -> Sound {
        let (tables, new) = channel::<Tables>();
        let heard = Arc::new(Mutex::new(Heard::default()));
        let shared = heard.clone();
        std::thread::spawn(move || {
            let mut mix = Mix::default();
            unsafe { drop(CoInitializeEx(None, COINIT_MULTITHREADED).ok()) };
            // a device can come and go; look for one again until the game ends
            while unsafe { play(&mut mix, &shared, &new) }.is_err() {
                std::thread::sleep(Duration::from_secs(1));
            }
        });
        Sound { heard, tables }
    }

    pub fn load(&self, t: Tables) {
        drop(self.tables.send(t));
    }

    pub fn hear(&self, h: Heard) {
        *self.heard.lock().unwrap_or_else(|e| e.into_inner()) = h;
    }
}

unsafe fn play(mix: &mut Mix, heard: &Mutex<Heard>, new: &Receiver<Tables>) -> windows::core::Result<()> {
    let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let client: IAudioClient = all.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None)?;
    let rate = RATE as u32;
    let form = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16, nChannels: 2, nSamplesPerSec: rate, nAvgBytesPerSec: rate * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
    client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AHEAD, 0, &form, None)?;
    let (size, to): (u32, IAudioRenderClient) = (client.GetBufferSize()?, client.GetService()?);
    client.Start()?;
    loop {
        match new.try_recv() {
            Ok(t) => mix.engines = t.map(|t| t.map(Engine::new)),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => return client.Stop(),
        }
        let room = size - client.GetCurrentPadding()?;
        if room > 0 {
            let h = *heard.lock().unwrap_or_else(|e| e.into_inner());
            let data = to.GetBuffer(room)?;
            mix.fill(&h, std::slice::from_raw_parts_mut(data as *mut f32, room as usize * 2));
            to.ReleaseBuffer(room, 0)?;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
}

#[cfg(test)]
#[path = "tests/sound.rs"]
mod tests;
