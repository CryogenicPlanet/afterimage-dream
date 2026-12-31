#!/usr/bin/env python3
"""Master studio audio takes into compact, clickless 24 kHz mono s16le .pcm stems.
Offline asset build tool only. The runtime embeds the resulting .pcm files via include_bytes!.
Usage: python3 audio/master_stems.py <source-dir> [--preview <dir>]
"""
from array import array
import math
from pathlib import Path
import subprocess
import sys
import wave

RATE = 24000
DEST = Path(__file__).parent


def decode_mono_24k(src: Path, af: str) -> list[float]:
    raw = subprocess.check_output([
        "ffmpeg", "-v", "error", "-i", str(src),
        "-ac", "1", "-af", af, "-f", "f32le", "-",
    ])
    floats = array("f")
    floats.frombytes(raw)
    if sys.byteorder != "little":
        floats.byteswap()
    return list(floats)


def make_loop(samples: list[float], start_s: float, dur_s: float, xfade_s: float) -> list[float]:
    """Slice [start_s, start_s + dur_s] and equal-power crossfade the tail into the head.
    Uses audio *after* start_s + dur_s (post-roll) blended into the loop start,
    or if unavailable, wraps the tail into the head so loop duration stays exact.
    """
    s0 = round(start_s * RATE)
    n = round(dur_s * RATE)
    xf = min(round(xfade_s * RATE), n // 3)
    if s0 + n + xf <= len(samples):
        core = samples[s0 : s0 + n]
        post = samples[s0 + n : s0 + n + xf]
        for j in range(xf):
            a = (j / xf) * (math.pi * 0.5)
            core[j] = post[j] * math.cos(a) + core[j] * math.sin(a)
        return core
    # Fallback: wrap end into start (trimming xf from length)
    seg = samples[s0 : min(len(samples), s0 + n + xf)]
    m = len(seg) - xf
    out = seg[:m]
    for j in range(xf):
        a = (j / xf) * (math.pi * 0.5)
        out[j] = seg[m + j] * math.cos(a) + out[j] * math.sin(a)
    return out


def make_oneshot(samples: list[float], start_s: float, end_s: float, fade_in_s: float, fade_out_s: float) -> list[float]:
    s0 = round(start_s * RATE)
    s1 = min(len(samples), round(end_s * RATE))
    out = samples[s0:s1]
    fi = min(round(fade_in_s * RATE), len(out) // 4)
    fo = min(round(fade_out_s * RATE), len(out) // 2)
    for j in range(fi):
        out[j] *= math.sin((j / fi) * math.pi * 0.5)
    for j in range(fo):
        out[-1 - j] *= math.sin((j / fo) * math.pi * 0.5)
    return out


def finalize_and_write(name: str, data: list[float], target_peak: float, looping: bool, preview_dir: Path | None) -> int:
    # Remove any residual DC offset.
    mean = sum(data) / max(1, len(data))
    data = [x - mean for x in data]

    if looping and len(data) > 32:
        # Micro-blend across boundary (16 samples) so wrap sample delta is ~0.
        diff = (data[0] - data[-1]) * 0.5
        for k in range(16):
            w = 1.0 - k / 16.0
            data[k] -= diff * w
            data[-1 - k] += diff * w

    peak = max((abs(x) for x in data), default=1e-9)
    gain = target_peak / max(peak, 1e-9)
    pcm = array("h", (max(-32767, min(32767, round(x * gain * 32767.0))) for x in data))

    rms = math.sqrt(sum((x / 32768.0) ** 2 for x in pcm) / max(1, len(pcm)))
    pk = max((abs(x) for x in pcm), default=0) / 32768.0
    seam = abs(pcm[0] - pcm[-1]) / 32768.0 if looping else 0.0
    print(
        f"{name:14s} {len(pcm)/RATE:6.2f}s  {len(pcm)*2:8d} B  "
        f"peak={20*math.log10(pk+1e-12):+5.1f} dB  rms={20*math.log10(rms+1e-12):+5.1f} dB  seam={seam:.5f}"
    )

    out_arr = array("h", pcm)
    if sys.byteorder != "little":
        out_arr.byteswap()
    raw_bytes = out_arr.tobytes()
    (DEST / f"{name}.pcm").write_bytes(raw_bytes)

    if preview_dir is not None:
        preview_dir.mkdir(parents=True, exist_ok=True)
        with wave.open(str(preview_dir / f"{name}.wav"), "wb") as w:
            w.setnchannels(1)
            w.setsampwidth(2)
            w.setframerate(RATE)
            w.writeframes(raw_bytes)
    return len(raw_bytes)


def main() -> None:
    if len(sys.argv) < 2:
        sys.exit("Usage: python3 audio/master_stems.py <source-dir> [--preview <dir>]")
    src_dir = Path(sys.argv[1])
    preview_dir = Path(sys.argv[3]) if len(sys.argv) >= 4 and sys.argv[2] == "--preview" else None

    total = 0

    # 1. Parisian Chanson & Ballroom Waltz (32.00s exact 16-bar loop @ 90 BPM)
    # Gentle compression evens the quiet muted-horn A-section and lush string B-section
    # so both read warmly in the reception and when slowed down in dreams.
    chanson_raw = decode_mono_24k(
        src_dir / "chanson.mp3",
        "highpass=f=32,acompressor=threshold=-22dB:ratio=2.2:attack=40:release=320:makeup=2dB,aresample=24000",
    )
    chanson = make_loop(chanson_raw, start_s=0.35, dur_s=32.00, xfade_s=1.80)
    total += finalize_and_write("chanson", chanson, 0.794, True, preview_dir)

    # 2. Time-Dilated Inception Dream Score (23.00s seamless cathedral brass & cello loop)
    dream_raw = decode_mono_24k(
        src_dir / "dream_brass.mp3",
        "highpass=f=28,aresample=24000",
    )
    dream = make_loop(dream_raw, start_s=1.90, dur_s=23.00, xfade_s=2.40)
    total += finalize_and_write("dream_brass", dream, 0.794, True, preview_dir)

    # 3. Dynamic Subconscious Tension (16.00s exact 8-bar loop @ 120 BPM)
    tension_raw = decode_mono_24k(
        src_dir / "tension.mp3",
        "highpass=f=30,aresample=24000",
    )
    tension = make_loop(tension_raw, start_s=0.20, dur_s=16.00, xfade_s=0.35)
    total += finalize_and_write("tension", tension, 0.794, True, preview_dir)

    # 4. Outdoor Parisian Night Breeze (10.00s seamless loop, gentle high-shelf tame for warm night air)
    outdoors_raw = decode_mono_24k(
        src_dir / "outdoors.mp3",
        "highpass=f=42,lowpass=f=6800,aresample=24000",
    )
    outdoors = make_loop(outdoors_raw, start_s=0.40, dur_s=10.00, xfade_s=1.20)
    total += finalize_and_write("outdoors", outdoors, 0.74, True, preview_dir)

    # 5. Deep Subconscious Room Drone (10.00s seamless loop)
    sub_raw = decode_mono_24k(
        src_dir / "subconscious.mp3",
        "highpass=f=30,aresample=24000",
    )
    sub = make_loop(sub_raw, start_s=0.30, dur_s=10.00, xfade_s=1.30)
    total += finalize_and_write("subconscious", sub, 0.76, True, preview_dir)

    # 6-8. Tactile Inception Foley One-Shots
    drop_raw = decode_mono_24k(src_dir / "dream_drop.mp3", "highpass=f=26,aresample=24000")
    total += finalize_and_write("dream_drop", make_oneshot(drop_raw, 0.0, 2.35, 0.008, 0.25), 0.794, False, preview_dir)

    wake_raw = decode_mono_24k(src_dir / "dream_wake.mp3", "highpass=f=30,aresample=24000")
    total += finalize_and_write("dream_wake", make_oneshot(wake_raw, 0.0, 2.00, 0.008, 0.22), 0.794, False, preview_dir)

    safe_raw = decode_mono_24k(src_dir / "safe_breach.mp3", "highpass=f=35,aresample=24000")
    total += finalize_and_write("safe_breach", make_oneshot(safe_raw, 0.0, 2.35, 0.004, 0.20), 0.794, False, preview_dir)

    print(f"Total new PCM assets: {total / (1024 * 1024):.2f} MiB ({total} bytes)")


if __name__ == "__main__":
    main()
