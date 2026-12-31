//! One native mix block per presentation tick, regardless of render speed.
use super::{Game, Listener, Mixer};
use anyhow::{Result, ensure};
use glam::Vec2;
use std::{
    fs,
    io::{Seek, Write},
    path::Path,
};

const HZ: u32 = 48_000;

pub(crate) fn record(
    g: &mut Game,
    play: impl FnOnce(&mut Game, &mut dyn FnMut(&Game) -> Result<()>) -> Result<()>,
) -> Result<()> {
    let Some(path) = std::env::var_os("VOWS_TAKE_SFX") else {
        return play(g, &mut |_| Ok(()));
    };
    write(g, Path::new(&path), play)
}

pub(super) fn write(
    g: &mut Game,
    path: &Path,
    play: impl FnOnce(&mut Game, &mut dyn FnMut(&Game) -> Result<()>) -> Result<()>,
) -> Result<()> {
    ensure!(
        path.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("wav"))
            && !path.try_exists()?,
        "Use a new .wav file for VOWS_TAKE_SFX: {}",
        path.display()
    );
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mut wav = tempfile::NamedTempFile::new_in(dir)?;
    wav.write_all(&[0; 44])?;
    let mut bytes = 0_u32;

    let mut ear = Listener::default();
    ear.hear(g); // Prime the room before the first segment can press V.
    let mut mixer = Mixer::new(HZ);
    mixer.master = 1.; // A take starts in play, without a device startup fade.
    play(g, &mut |game| {
        let mut mix = ear.hear(game);
        mix.piano = Vec2::ZERO;
        mix.score = Default::default();
        mixer.update(mix);
        let mut stereo = [0_i16; 2 * HZ as usize / 60];
        mixer.render(&mut stereo, 2, true);
        let little = stereo.map(i16::to_le);
        let block = bytemuck::cast_slice(&little);
        wav.write_all(block)?;
        bytes += block.len() as u32;
        Ok(())
    })?;

    // PCM, two little-endian 16-bit channels. Publish only a complete take.
    wav.rewind()?;
    wav.write_all(b"RIFF")?;
    wav.write_all(&(36 + bytes).to_le_bytes())?;
    wav.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x02\0")?;
    wav.write_all(&HZ.to_le_bytes())?;
    wav.write_all(&(4 * HZ).to_le_bytes())?;
    wav.write_all(b"\x04\0\x10\0data")?;
    wav.write_all(&bytes.to_le_bytes())?;
    wav.persist_noclobber(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_take_excludes_the_piano_and_starts_effects_on_their_tick() -> Result<()> {
        let mut g = Game::new(1737324)?;
        g.start();
        g.rule("equip('pistol');w.gravity=0", 0)?;
        assert!((0..600).any(|_| {
            g.tick();
            Listener::default().hear(&g).piano != Vec2::ZERO
        }));
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("fx.wav");
        write(&mut g, &file, |g, sample| {
            sample(g)?;
            g.use_equipment();
            sample(g)
        })?;
        let wav = fs::read(&file)?;
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(&wav[24..28], &HZ.to_le_bytes());
        assert_eq!(&wav[40..44], &6400_u32.to_le_bytes());
        assert_eq!(wav.len(), 6444);
        let peak = |bytes: &[u8]| {
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|v| i16::from_le_bytes(*v).unsigned_abs())
                .max()
                .unwrap()
        };
        let before = peak(&wav[44..3244]);
        let report = peak(&wav[3244..]);
        assert!(
            before > 0 && before < 3400 && report > 10000,
            "room={before}, report={report}"
        );
        assert!(write(&mut g, &file, |_, _| Ok(())).is_err());
        assert_eq!(fs::read(file)?, wav);
        let aborted = dir.path().join("aborted.wav");
        assert!(
            write(&mut g, &aborted, |g, sample| {
                sample(g)?;
                anyhow::bail!("failed frame")
            })
            .is_err()
        );
        assert!(!aborted.exists());
        Ok(())
    }
}
