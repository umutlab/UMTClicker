//! Başlama ve durma sesleri bellekte üretilir; ses dosyası yoktur.
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

const RATE: u32 = 22_050;

/// 16 bit tek kanallı WAV: iki kısa nota. `volume` 0-100.
pub fn wav(notes: [f32; 2], volume: u8) -> Vec<u8> {
    const NOTE: u32 = RATE / 18; // ~55 ms
    let data = NOTE * 2 * 2;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // tek kanal
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    let amplitude = f32::from(volume.min(100)) / 100.0 * 12_000.0;
    for note in notes {
        for i in 0..NOTE {
            // Kenarlarda yumuşatma: tıkırtı olmasın.
            let edge = (i.min(NOTE - i) as f32 / 120.0).min(1.0);
            let phase = std::f32::consts::TAU * note * i as f32 / RATE as f32;
            let sample = (phase.sin() * amplitude * edge) as i16;
            out.extend_from_slice(&sample.to_le_bytes());
        }
    }
    out
}

/// Çalan ses eşzamansız okunduğu için tamponlar burada yaşar.
pub struct Sounds {
    volume: u8,
    start: Vec<u8>,
    stop: Vec<u8>,
}

impl Sounds {
    pub fn new(volume: u8) -> Self {
        Self {
            volume,
            start: wav([660.0, 990.0], volume),
            stop: wav([660.0, 440.0], volume),
        }
    }

    pub fn set_volume(&mut self, volume: u8) {
        if volume != self.volume {
            silence();
            *self = Self::new(volume);
        }
    }

    pub fn play(&self, start: bool) {
        let data = if start { &self.start } else { &self.stop };
        // SAFETY: tampon `self` ile yaşar; değiştirilmeden önce ses susturulur.
        unsafe {
            PlaySoundW(
                data.as_ptr().cast(),
                std::ptr::null_mut(),
                SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
            )
        };
    }
}

fn silence() {
    // SAFETY: boş gösterici çalmayı durdurur.
    unsafe { PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0) };
}

impl Drop for Sounds {
    fn drop(&mut self) {
        silence();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_a_consistent_wave_file() {
        let data = wav([440.0, 880.0], 100);
        let size = u32::from_le_bytes([data[40], data[41], data[42], data[43]]) as usize;
        assert_eq!(&data[..4], b"RIFF");
        assert_eq!(data.len(), 44 + size);
        assert!(wav([440.0, 880.0], 0)[44..].iter().all(|&b| b == 0));
    }
}
