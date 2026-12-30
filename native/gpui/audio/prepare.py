"""Package original Sound recordings as mono 24 kHz s16le. Offline build only.
Usage: python3 audio/prepare.py <source-dir> [audition.wav]
The game only needs the resulting little-endian samples, never a codec or ffmpeg.
"""
from array import array
from math import cos, pi, sin
from pathlib import Path
import subprocess
import sys
import wave

RATE = 24000
DEST = Path(__file__).parent
source = Path(sys.argv[1])
preview = bytearray()


def bake(stem, clips):
    samples = array('h', subprocess.check_output([
        'ffmpeg', '-v', 'error', '-i', str(source / (stem + '.wav')), '-ac', '1',
        '-af', 'highpass=f=42,aresample=24000', '-f', 's16le', '-'
    ]))
    if sys.byteorder != 'little':
        samples.byteswap()
    for name, start, end in clips:
        data = samples[round(start * RATE):round(end * RATE)]
        if name in ('water','lounge'):
            # Wrap the two ends into each other without a periodic dip.
            n = round(0.47 * RATE)
            for j in range(n):
                t = j / n * pi * 0.5
                data[j] = round(data[-n + j] * cos(t) + data[j] * sin(t))
            data = data[:-n]
        else:
            a = 30 if name.startswith('step') else 160
            b = 2000 if name != 'piano' else RATE
            for j in range(a):
                data[j] = round(data[j] * j / a)
            for j in range(b):
                data[-1-j] = round(data[-1-j] * j / b)
        gain = 0.80 * 32767 / max(map(abs, data))
        mixed = array('h', (round(v * gain) for v in data))
        if sys.byteorder != 'little':
            mixed.byteswap()
        print(f'{name:12s} {len(mixed)/RATE:.2f} s   {len(mixed)*2:8d} bytes')
        (DEST / (name + '.pcm')).write_bytes(mixed.tobytes())
        preview.extend(mixed.tobytes())
        preview.extend(bytes(RATE // 4))


# Original reception and reaction stems are independently replaceable.
for name, begin, end in [('lounge',0.08,13.25), ('catch',.14,3.57), ('scatter',.035,2.34), ('fright',0.,4.25), ('flee',.65,3.62), ('clatter',.036,2.42)]:
    if (source / (name + '.wav')).exists():
        bake(name, [(name,begin,end)])
if not (source / 'foley.wav').exists():
    sys.exit(0)

bake('foley', [
    ('step1', 0, 0.79), ('step2', 0.875, 1.69), ('step3', 1.93, 2.78),
    ('step4', 2.925, 3.78), ('shutter', 4.094, 5.58), ('bell', 7.46, 9.9),
    ('water', 11.63, 19.31), ('rail', 19.39, 24.7)
])
bake('waltz', [('piano', 0, 43.2)])
if len(sys.argv) > 2:
    with wave.open(sys.argv[2], 'wb') as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(preview)
