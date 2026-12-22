#!/usr/bin/env python3
"""Synthesises `assets/audio/cc0/sfx_firework_far.wav`: one firework heard from across the
tracks — a soft, low thump, its echo off the station, and the sparks' crackle dying away.

Made from noise and a sine in code (no recording, nothing downloaded), deterministic (a fixed
seed), Python's standard library only. The raw file is then softened and normalised with ffmpeg
like the other CC0 sounds (see assets/audio/CREDITS.md):

    python3 tools/make_firework_sfx.py /tmp/fw_raw.wav
    ffmpeg -i /tmp/fw_raw.wav -af "highpass=f=35,lowpass=f=6500,volume=-1.1dB,alimiter=limit=0.84:level=false" \
        -ar 44100 -ac 1 -c:a pcm_s16le assets/audio/cc0/sfx_firework_far.wav

(-1.1 dB: ffmpeg's ebur128 then reads -24 LUFS integrated, -2.3 dBFS peak.)
"""

import math
import random
import struct
import sys
import wave

RATE = 44100
SECS = 1.9


def one_pole_lowpass(xs, cutoff):
    a = math.exp(-2.0 * math.pi * cutoff / RATE)
    y, out = 0.0, []
    for x in xs:
        y = (1.0 - a) * x + a * y
        out.append(y)
    return out


def main(path):
    rng = random.Random(3112)  # the New Year's night train
    n = int(SECS * RATE)
    out = [0.0] * n

    # the thump: low noise and a falling sine, a quick swell and a soft decay
    noise = one_pole_lowpass([rng.uniform(-1.0, 1.0) for _ in range(n)], 260.0)
    noise = one_pole_lowpass(noise, 260.0)
    for i in range(n):
        t = i / RATE
        swell = min(1.0, t / 0.004)
        env = swell * math.exp(-t / 0.11)
        freq = 58.0 - 18.0 * min(1.0, t / 0.25)
        sine = math.sin(2.0 * math.pi * freq * t) * swell * math.exp(-t / 0.16)
        out[i] += 3.2 * noise[i] * env + 0.55 * sine

    # its echo off the station building, duller and later
    echo_at = int(0.21 * RATE)
    dull = one_pole_lowpass(out[:], 180.0)
    for i in range(echo_at, n):
        out[i] += 0.28 * dull[i - echo_at]

    # the crackle: short clicks of bright noise, many at first, fewer as the sparks die
    t = 0.13
    while t < SECS - 0.1:
        k = (t - 0.13) / 1.4
        rate = 90.0 * (1.0 - k) ** 2 + 6.0
        t += rng.expovariate(rate)
        start = int(t * RATE)
        length = int(rng.uniform(0.0012, 0.0045) * RATE)
        amp = rng.uniform(0.25, 1.0) * 0.22 * math.exp(-(t - 0.13) / 0.55)
        prev = 0.0
        for j in range(length):
            if start + j >= n:
                break
            x = rng.uniform(-1.0, 1.0)
            hp = x - prev  # a crude high-pass: the crackle is bright
            prev = x
            out[start + j] += amp * hp * (1.0 - j / max(1, length))

    # fade the last 0.2 s to silence, scale to a safe peak
    fade = int(0.2 * RATE)
    for j in range(fade):
        out[n - fade + j] *= 1.0 - j / fade
    peak = max(abs(x) for x in out) or 1.0
    with wave.open(path, "wb") as f:
        f.setnchannels(1)
        f.setsampwidth(2)
        f.setframerate(RATE)
        f.writeframes(b"".join(struct.pack("<h", int(32000 * x / peak)) for x in out))


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "fw_raw.wav")
