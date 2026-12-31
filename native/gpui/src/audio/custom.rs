//! Optional user-supplied personal kick/chanson track loader.
//!
//! Drop a personal `.wav` (PCM 8/16/24/32-bit or IEEE float 32-bit, mono or stereo,
//! any sample rate) or raw 24 kHz mono s16le `.pcm` file at:
//!   - macOS: `~/Library/Application Support/After the Vows GPUI/music/kick.wav` (or `kick.pcm`)
//!   - Linux/other: `$XDG_DATA_HOME/After the Vows/music/kick.wav` (or `~/.local/share/...`)
//!   - Windows: `%LOCALAPPDATA%\After the Vows GPUI\music\kick.wav` (or `kick.pcm`)
//!
//! Or point `VOWS_KICK_TRACK=/path/to/track.wav` at any local audio file.
//!
//! When absent or unreadable, the mixer falls back seamlessly to the bundled original chanson.
use super::RATE;
use anyhow::{Context, Result, bail, ensure};
use std::{
    f32::consts::FRAC_PI_2,
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
const TARGET_RATE: usize = RATE as usize;
const TARGET_PEAK: f32 = 0.794; // -2.0 dBFS headroom

static KICK_TRACK: OnceLock<Option<&'static [u8]>> = OnceLock::new();

/// Return the optional user-supplied kick/chanson PCM bytes (24 kHz mono s16le),
/// loaded once per process. Returns `None` if no valid custom track is configured.
pub(super) fn kick_track() -> Option<&'static [u8]> {
    *KICK_TRACK.get_or_init(|| {
        for path in candidate_paths() {
            if !path.is_file() {
                continue;
            }
            match load_file(&path) {
                Ok(pcm) if !pcm.is_empty() => {
                    let leaked: &'static [u8] = Box::leak(pcm.into_boxed_slice());
                    return Some(leaked);
                }
                Ok(_) => {}
                Err(err) => {
                    eprintln!("Custom kick track ignored ({}): {err:#}", path.display());
                }
            }
        }
        None
    })
}

#[derive(Clone, Copy)]
enum Platform {
    Macos,
    Windows,
    Other,
}

impl Platform {
    const CURRENT: Self = if cfg!(target_os = "macos") {
        Self::Macos
    } else if cfg!(target_os = "windows") {
        Self::Windows
    } else {
        Self::Other
    };
}

fn candidate_paths_from(
    override_track: Option<std::ffi::OsString>,
    music_dir: Option<PathBuf>,
) -> Vec<PathBuf> {
    if let Some(env) = override_track.filter(|v| !v.is_empty()) {
        return vec![PathBuf::from(env)];
    }
    let mut paths = Vec::new();
    if let Some(dir) = music_dir {
        paths.push(dir.join("kick.wav"));
        paths.push(dir.join("kick.pcm"));
    }
    paths
}

fn candidate_paths() -> Vec<PathBuf> {
    // Keep unit tests deterministic even if the developer has a personal file installed.
    candidate_paths_from(
        std::env::var_os("VOWS_KICK_TRACK"),
        (!cfg!(test)).then(default_music_dir).flatten(),
    )
}

fn resolve_music_dir(
    platform: Platform,
    get: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    let var = |key| get(key).filter(|v| !v.is_empty());
    match platform {
        Platform::Macos => var("HOME").map(|home| {
            PathBuf::from(home).join("Library/Application Support/After the Vows GPUI/music")
        }),
        Platform::Windows => {
            for key in ["LOCALAPPDATA", "APPDATA"] {
                if let Some(base) = var(key) {
                    return Some(
                        PathBuf::from(base)
                            .join("After the Vows GPUI")
                            .join("music"),
                    );
                }
            }
            var("USERPROFILE").map(|profile| {
                PathBuf::from(profile)
                    .join("AppData")
                    .join("Local")
                    .join("After the Vows GPUI")
                    .join("music")
            })
        }
        Platform::Other => {
            if let Some(xdg) = var("XDG_DATA_HOME") {
                return Some(PathBuf::from(xdg).join("After the Vows/music"));
            }
            var("HOME").map(|home| PathBuf::from(home).join(".local/share/After the Vows/music"))
        }
    }
}

pub(super) fn default_music_dir() -> Option<PathBuf> {
    resolve_music_dir(Platform::CURRENT, |key| std::env::var_os(key))
}

/// Load a `.wav` or `.pcm` file and convert it to normalized, seamlessly loopable
/// 24 kHz mono little-endian signed 16-bit PCM.
pub(super) fn load_file(path: &Path) -> Result<Vec<u8>> {
    let meta = fs::metadata(path).with_context(|| format!("stat {}", path.display()))?;
    ensure!(meta.len() > 0, "empty audio file");
    ensure!(
        meta.len() <= MAX_FILE_BYTES,
        "audio file exceeds {} MiB limit",
        MAX_FILE_BYTES / (1024 * 1024)
    );
    let raw = fs::read(path).with_context(|| format!("read {}", path.display()))?;
    let is_wav = raw.len() >= 12 && &raw[0..4] == b"RIFF" && &raw[8..12] == b"WAVE";
    if is_wav {
        decode_wav(&raw)
    } else if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pcm"))
    {
        ensure!(
            raw.len() >= 4 && raw.len().is_multiple_of(2),
            "invalid raw s16le .pcm byte length"
        );
        Ok(raw)
    } else {
        bail!("unsupported format (expected .wav or 24 kHz mono s16le .pcm)")
    }
}

fn decode_wav(data: &[u8]) -> Result<Vec<u8>> {
    ensure!(
        data.len() >= 44 && &data[0..4] == b"RIFF" && &data[8..12] == b"WAVE",
        "not a valid RIFF/WAVE header"
    );

    let mut format: Option<u16> = None;
    let mut channels: u16 = 0;
    let mut sample_rate: u32 = 0;
    let mut bits_per_sample: u16 = 0;
    let mut pcm_bytes: Option<&[u8]> = None;

    let mut pos = 12;
    while pos + 8 <= data.len() {
        let id = &data[pos..pos + 4];
        let size = u32::from_le_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let start = pos + 8;
        let end = start.saturating_add(size).min(data.len());
        match id {
            b"fmt " => {
                ensure!(end - start >= 16, "truncated fmt chunk");
                let mut fmt = u16::from_le_bytes(data[start..start + 2].try_into().unwrap());
                channels = u16::from_le_bytes(data[start + 2..start + 4].try_into().unwrap());
                sample_rate = u32::from_le_bytes(data[start + 4..start + 8].try_into().unwrap());
                bits_per_sample =
                    u16::from_le_bytes(data[start + 14..start + 16].try_into().unwrap());
                if fmt == 0xFFFE && end - start >= 40 {
                    // WAVE_FORMAT_EXTENSIBLE: subformat code sits at byte 24..26 of fmt body.
                    fmt = u16::from_le_bytes(data[start + 24..start + 26].try_into().unwrap());
                }
                format = Some(fmt);
            }
            b"data" => {
                pcm_bytes = Some(&data[start..end]);
            }
            _ => {}
        }
        // RIFF chunks are word-aligned.
        pos = start.saturating_add(size + (size & 1));
    }

    let fmt = format.context("missing fmt chunk")?;
    let body = pcm_bytes.context("missing data chunk")?;
    ensure!(
        (1..=8).contains(&channels),
        "unsupported channel count {channels}"
    );
    ensure!(
        (8_000..=192_000).contains(&sample_rate),
        "unsupported sample rate {sample_rate} Hz"
    );

    let bytes_per_sample = (bits_per_sample / 8) as usize;
    ensure!(bytes_per_sample > 0, "invalid bits per sample");
    let frame_stride = bytes_per_sample * channels as usize;
    let frame_count = body.len() / frame_stride;
    ensure!(frame_count >= 32, "WAV audio too short");

    let mut mono = Vec::with_capacity(frame_count);
    let inv_ch = 1.0 / channels as f32;
    for frame in body.chunks_exact(frame_stride) {
        let mut acc = 0.0_f32;
        for ch in 0..channels as usize {
            let off = ch * bytes_per_sample;
            let sample = match (fmt, bits_per_sample) {
                (1, 8) => (frame[off] as f32 - 128.0) / 128.0,
                (1, 16) => i16::from_le_bytes([frame[off], frame[off + 1]]) as f32 / 32768.0,
                (1, 24) => {
                    let b0 = frame[off] as i32;
                    let b1 = (frame[off + 1] as i32) << 8;
                    let b2 = (frame[off + 2] as i8 as i32) << 16;
                    (b0 | b1 | b2) as f32 / 8_388_608.0
                }
                (1, 32) => {
                    i32::from_le_bytes(frame[off..off + 4].try_into().unwrap()) as f32
                        / 2_147_483_648.0
                }
                (3, 32) => {
                    let v = f32::from_le_bytes(frame[off..off + 4].try_into().unwrap());
                    if v.is_finite() {
                        v.clamp(-1.0, 1.0)
                    } else {
                        0.0
                    }
                }
                _ => bail!("unsupported WAV format={fmt} bits={bits_per_sample}"),
            };
            acc += sample;
        }
        mono.push(acc * inv_ch);
    }

    let resampled = resample_to_24k(&mono, sample_rate);
    Ok(finalize_loop_pcm(resampled))
}

fn resample_to_24k(src: &[f32], src_rate: u32) -> Vec<f32> {
    if src_rate as usize == TARGET_RATE {
        return src.to_vec();
    }
    let ratio = src_rate as f64 / TARGET_RATE as f64;
    let out_len = ((src.len() as f64 / ratio).floor() as usize).max(1);
    let mut out = Vec::with_capacity(out_len);

    if ratio > 1.05 {
        // Gentle anti-aliasing windowed average when downsampling from 44.1/48/96 kHz.
        let radius = ratio.ceil() as usize;
        for i in 0..out_len {
            let center = i as f64 * ratio;
            let lo = (center.floor() as isize - radius as isize).max(0) as usize;
            let hi = ((center.ceil() as usize) + radius).min(src.len() - 1);
            let mut sum = 0.0_f64;
            let mut wsum = 0.0_f64;
            for (idx, &val) in src[lo..=hi].iter().enumerate() {
                let d = ((lo + idx) as f64 - center).abs() / ratio;
                if d < 1.0 {
                    let w = 0.5 + 0.5 * (std::f64::consts::PI * d).cos();
                    sum += val as f64 * w;
                    wsum += w;
                }
            }
            out.push(if wsum > 0.0 { (sum / wsum) as f32 } else { 0.0 });
        }
    } else {
        for i in 0..out_len {
            let pos = i as f64 * ratio;
            let idx = (pos as usize).min(src.len() - 1);
            let next = (idx + 1).min(src.len() - 1);
            let t = (pos - idx as f64) as f32;
            out.push(src[idx] * (1.0 - t) + src[next] * t);
        }
    }
    out
}

fn finalize_loop_pcm(mut samples: Vec<f32>) -> Vec<u8> {
    if samples.is_empty() {
        return Vec::new();
    }
    // Remove DC offset.
    let mean = samples.iter().copied().sum::<f32>() / samples.len() as f32;
    for s in &mut samples {
        *s -= mean;
    }
    // Equal-power loop wrap (0.35s when long enough) so dropped tracks never click on wrap.
    let xfade = (TARGET_RATE * 35 / 100).min(samples.len() / 6);
    if xfade >= 64 {
        let keep = samples.len() - xfade;
        for j in 0..xfade {
            let a = (j as f32 / xfade as f32) * FRAC_PI_2;
            samples[j] = samples[keep + j] * a.cos() + samples[j] * a.sin();
        }
        samples.truncate(keep);
    }
    let peak = samples
        .iter()
        .fold(0.0_f32, |m, &x| m.max(x.abs()))
        .max(1e-6);
    let gain = TARGET_PEAK / peak;
    let mut pcm = Vec::with_capacity(samples.len() * 2);
    for s in samples {
        let v = (s * gain).clamp(-0.99, 0.99);
        pcm.extend_from_slice(&((v * 32767.0).round() as i16).to_le_bytes());
    }
    pcm
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn make_wav(sample_rate: u32, channels: u16, pcm_samples: &[i16]) -> Vec<u8> {
        let data_bytes = (pcm_samples.len() * 2) as u32;
        let mut out = Vec::with_capacity(44 + data_bytes as usize);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16_u32.to_le_bytes());
        out.extend_from_slice(&1_u16.to_le_bytes()); // PCM
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&sample_rate.to_le_bytes());
        out.extend_from_slice(&(sample_rate * channels as u32 * 2).to_le_bytes());
        out.extend_from_slice(&(channels * 2).to_le_bytes());
        out.extend_from_slice(&16_u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_bytes.to_le_bytes());
        for &s in pcm_samples {
            out.extend_from_slice(&s.to_le_bytes());
        }
        out
    }

    #[test]
    fn loads_and_resamples_stereo_48khz_wav_to_normalized_24khz_mono_pcm() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("kick.wav");
        // 1.5s stereo 48 kHz sine wave at 440 Hz, quiet amplitude (0.25)
        let frames = 72_000;
        let mut interleaved = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let v = ((TAU * 440.0 * i as f32 / 48_000.0).sin() * 0.25 * 32767.0) as i16;
            interleaved.push(v);
            interleaved.push(v);
        }
        fs::write(&path, make_wav(48_000, 2, &interleaved))?;

        let pcm = load_file(&path)?;
        // 1.5s at 24 kHz (36000) minus loop wrap (36000 / 6 = 6000) = 30000 samples.
        let samples = pcm.len() / 2;
        assert!(
            (29_500..=30_500).contains(&samples),
            "unexpected resampled length {samples}"
        );
        let peak = pcm
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes(*b).abs() as f32 / 32768.0)
            .fold(0.0_f32, f32::max);
        assert!(
            (0.75..=0.82).contains(&peak),
            "expected -2dB normalized peak, got {peak}"
        );
        Ok(())
    }

    #[test]
    fn loads_raw_pcm_and_rejects_corrupt_files() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let pcm_path = dir.path().join("kick.pcm");
        let raw = vec![0_u8; 4800];
        fs::write(&pcm_path, &raw)?;
        assert_eq!(load_file(&pcm_path)?.len(), 4800);

        let bad_path = dir.path().join("kick.wav");
        fs::write(&bad_path, b"not a wav file")?;
        assert!(load_file(&bad_path).is_err());
        Ok(())
    }

    #[test]
    fn music_paths_resolve_per_platform_and_respect_override() {
        fn lookup<'a>(
            pairs: &'a [(&'a str, &'a str)],
        ) -> impl Fn(&str) -> Option<std::ffi::OsString> + 'a {
            move |key: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, v)| std::ffi::OsString::from(v))
            }
        }

        assert_eq!(
            candidate_paths_from(
                Some(std::ffi::OsString::from(r"D:\audio\custom.wav")),
                resolve_music_dir(
                    Platform::Windows,
                    lookup(&[("LOCALAPPDATA", r"C:\Users\Alice\AppData\Local")]),
                ),
            ),
            vec![PathBuf::from(r"D:\audio\custom.wav")]
        );
        assert_eq!(
            candidate_paths_from(
                Some(std::ffi::OsString::new()),
                resolve_music_dir(Platform::Macos, lookup(&[("HOME", "/Users/alice")])),
            ),
            vec![
                PathBuf::from(
                    "/Users/alice/Library/Application Support/After the Vows GPUI/music/kick.wav",
                ),
                PathBuf::from(
                    "/Users/alice/Library/Application Support/After the Vows GPUI/music/kick.pcm",
                ),
            ]
        );
        assert_eq!(
            resolve_music_dir(
                Platform::Other,
                lookup(&[("XDG_DATA_HOME", "/srv/share"), ("HOME", "/home/alice")]),
            ),
            Some(PathBuf::from("/srv/share/After the Vows/music"))
        );
        assert_eq!(
            resolve_music_dir(
                Platform::Other,
                lookup(&[("XDG_DATA_HOME", ""), ("HOME", "/home/alice")]),
            ),
            Some(PathBuf::from(
                "/home/alice/.local/share/After the Vows/music"
            ))
        );
        assert_eq!(
            candidate_paths_from(
                None,
                resolve_music_dir(
                    Platform::Windows,
                    lookup(&[("LOCALAPPDATA", r"C:\Users\Alice\AppData\Local")]),
                ),
            ),
            vec![
                PathBuf::from(r"C:\Users\Alice\AppData\Local")
                    .join("After the Vows GPUI")
                    .join("music")
                    .join("kick.wav"),
                PathBuf::from(r"C:\Users\Alice\AppData\Local")
                    .join("After the Vows GPUI")
                    .join("music")
                    .join("kick.pcm"),
            ]
        );
        assert_eq!(
            resolve_music_dir(
                Platform::Windows,
                lookup(&[("LOCALAPPDATA", ""), ("USERPROFILE", r"C:\Users\Alice")]),
            ),
            Some(
                PathBuf::from(r"C:\Users\Alice")
                    .join("AppData")
                    .join("Local")
                    .join("After the Vows GPUI")
                    .join("music")
            )
        );
    }
}
