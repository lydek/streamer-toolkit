//! `fake-services sounds <folder>`: a few short synthesized `.wav` tones (16-bit mono PCM), so sound alerts and
//! background music have something to play. Generated in code; no outside audio is bundled.

use std::{f32::consts::TAU, io, path::Path};

const RATE: u32 = 44_100;

/// The file name and the notes (Hz, seconds) of each sound; a 0 Hz note is a rest.
const SOUNDS: &[(&str, &[(f32, f32)])] = &[
    ("chime.wav", &[(880.0, 0.25), (1320.0, 0.45)]),
    ("ding.wav", &[(1046.5, 0.5)]),
    (
        "fanfare.wav",
        &[(523.3, 0.15), (659.3, 0.15), (784.0, 0.15), (1046.5, 0.5)],
    ),
    (
        "loop.wav",
        &[
            (261.6, 0.5),
            (329.6, 0.5),
            (392.0, 0.5),
            (329.6, 0.5),
            (261.6, 0.5),
            (0.0, 0.5),
        ],
    ),
];

/// A sine note with a short fade in and out so it never clicks.
fn tone(notes: &[(f32, f32)]) -> Vec<i16> {
    let mut samples = Vec::new();
    for &(hz, secs) in notes {
        let n = (RATE as f32 * secs) as usize;
        let fade = (RATE as usize / 100).min(n / 2).max(1);
        for i in 0..n {
            let edge = i.min(n - 1 - i);
            let gain = (edge as f32 / fade as f32).min(1.0);
            let wave = if hz == 0.0 {
                0.0
            } else {
                (TAU * hz * i as f32 / RATE as f32).sin()
            };
            samples.push((wave * gain * 0.4 * f32::from(i16::MAX)) as i16);
        }
    }
    samples
}

/// The bytes of a mono 16-bit PCM WAV file.
pub fn wav(samples: &[i16]) -> Vec<u8> {
    let data = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend(b"RIFF");
    out.extend((36 + data).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes()); // PCM
    out.extend(1u16.to_le_bytes()); // mono
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 2).to_le_bytes()); // bytes per second
    out.extend(2u16.to_le_bytes()); // bytes per sample frame
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(data.to_le_bytes());
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    out
}

/// Writes every sound into `dir` (created if missing) and returns the file names.
pub fn write_all(dir: &Path) -> io::Result<Vec<&'static str>> {
    std::fs::create_dir_all(dir)?;
    for (name, notes) in SOUNDS {
        std::fs::write(dir.join(name), wav(&tone(notes)))?;
    }
    Ok(SOUNDS.iter().map(|(name, _)| *name).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u32_at(b: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
    }

    #[test]
    fn every_sound_is_a_valid_wav_with_audible_samples() {
        let dir = std::env::temp_dir().join(format!("fake-sounds-{}", std::process::id()));
        let names = write_all(&dir.join("made-here")).unwrap();
        assert!(names.len() >= 3);
        for name in names {
            let b = std::fs::read(dir.join("made-here").join(name)).unwrap();
            assert_eq!(&b[0..4], b"RIFF", "{name}");
            assert_eq!(&b[8..16], b"WAVEfmt ", "{name}");
            assert_eq!(u32_at(&b, 4) as usize, b.len() - 8, "RIFF size of {name}");
            assert_eq!(u32_at(&b, 16), 16);
            assert_eq!(u32_at(&b, 24), RATE);
            assert_eq!(&b[36..40], b"data");
            assert_eq!(u32_at(&b, 40) as usize, b.len() - 44, "data size of {name}");
            let peak = b[44..]
                .chunks(2)
                .map(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs())
                .max()
                .unwrap();
            assert!(peak > 1000, "{name} is silent");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
