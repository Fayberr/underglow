"""Synthesize the original score and edit accents for the Underglow promo."""

from pathlib import Path
import wave

import numpy as np


SAMPLE_RATE = 48_000
BEAT = 60 / 128
SHOT_BEATS = 8
SHOTS = 6
DURATION = BEAT * SHOT_BEATS * SHOTS


def time_axis(seconds):
    return np.arange(round(seconds * SAMPLE_RATE), dtype=np.float64) / SAMPLE_RATE


def frequency(note):
    return 440 * 2 ** ((note - 69) / 12)


def sine(cycles):
    return np.sin(2 * np.pi * cycles)


def write_score(path: Path):
    mix = np.zeros((round(DURATION * SAMPLE_RATE), 2))
    random = np.random.default_rng(42)

    def add(when, signal, gain, pan=0):
        start = round(when * SAMPLE_RATE)
        length = min(len(signal), len(mix) - start)
        if length > 0:
            mix[start : start + length] += signal[:length, None] * gain * np.sqrt(
                [(1 - pan) / 2, (1 + pan) / 2]
            )

    def noise(t):
        values = random.normal(0, 0.36, t.size)
        return values - np.roll(values, 1) * 0.8

    t = time_axis(0.35)
    kick = np.tanh(1.7 * sine(49 * t + 5.2 * (1 - np.exp(-28 * t)))) * np.exp(-12 * t)
    kick *= np.minimum(1, t * 850)
    t = time_axis(0.18)
    clap = (noise(t) * 0.65 + sine(189 * t) * 0.35) * (
        0.67 * np.exp(-31 * t)
        + 0.48 * np.exp(-115 * abs(t - 0.011))
        + 0.32 * np.exp(-97 * abs(t - 0.024))
    )
    t = time_axis(0.115)
    hat = np.tanh(noise(t) * 1.3) * np.exp(-44 * t)

    roots = (30, 26, 33, 28)
    chords = ((66, 69, 73, 76), (66, 69, 74, 76), (64, 69, 73, 76), (64, 68, 71, 76))
    for beat in range(44):
        when = beat * BEAT
        bar = beat // 4
        if beat > 2 or beat in (0, 2):
            add(when, kick, 0.55 if beat % 8 == 0 else 0.45)
        if beat >= 4 and beat % 2:
            add(when, clap, 0.20, -0.10)
        if 3 <= beat < 41:
            add(when + BEAT * 0.5, hat, 0.105, (beat % 2 - 0.5) * 0.82)
            if beat % 4 == 3:
                add(when + BEAT * 0.78, hat, 0.055, 0.36)

        if 2 <= beat < 41:
            t = time_axis(0.29)
            pitch = frequency(roots[bar % 4] + (12 if beat % 8 == 7 else 0))
            bass = sine(pitch * t) + 0.4 * sine(pitch * t * 2) + 0.17 * sine(pitch * t * 3)
            bass *= np.minimum(1, t * 115) * np.exp(-8 * t) * np.minimum(1, (0.29 - t) * 34)
            add(when + BEAT * (0.27 if beat % 2 == 0 else 0.42), bass, 0.28)

        if beat % 4 == 0:
            t = time_axis(BEAT * 4.7)
            envelope = np.minimum(1, t * 4) * np.exp(-0.49 * t) * np.minimum(1, (t[-1] - t) * 4)
            duck = 0.42 + 0.58 * (1 - np.exp(-15 * np.remainder(t, BEAT)))
            for index, note in enumerate(chords[bar % 4]):
                pitch = frequency(note - 12)
                pad = sine(pitch * t + 0.09 * sine(0.38 * t + index)) + 0.17 * sine(pitch * 2 * t)
                add(when, pad * envelope * duck, 0.046, (index - 1.5) * 0.39)

        if 1 <= beat < 42:
            t = time_axis(0.22)
            for step in (0, 1):
                pick = (beat * 2 + step) % 8
                if pick in (1, 4):
                    continue
                note = chords[bar % 4][(0, 2, 1, 3, 0, 1, 2, 3)[pick]]
                pitch = frequency(note)
                pluck = sine(pitch * t + 0.65 * sine(2 * pitch * t) * np.exp(-23 * t))
                pluck *= np.minimum(1, t * 380) * np.exp(-16 * t) * np.minimum(1, (0.22 - t) * 70)
                onset = when + step * BEAT * 0.52
                pan = -0.34 if step == 0 else 0.32
                add(onset, pluck, 0.108, pan)
                add(onset + BEAT * 0.75, pluck, 0.038, -pan)

    for shot in range(SHOTS):
        when = shot * SHOT_BEATS * BEAT
        t = time_axis(0.47)
        impact = sine(46 * t + 3.5 * (1 - np.exp(-21 * t))) * np.exp(-7 * t)
        impact = (impact * 0.8 + noise(t) * np.exp(-34 * t) * 0.18) * np.minimum(1, t * 470)
        add(when, impact, 0.35 if shot in (0, SHOTS - 1) else 0.24)
        if shot:
            t = time_axis(0.35)
            sweep = (0.31 * noise(t) + 0.20 * sine(116 * t + 1230 * t ** 3))
            sweep *= np.sin(np.pi * t / 0.35) ** 2 * (t / 0.35)
            add(when - 0.28, sweep, 0.33, 0.24 * (-1) ** shot)

    t = time_axis(1.9)
    for index, note in enumerate((54, 61, 66, 69, 73)):
        pitch = frequency(note)
        bell = sine(pitch * t + 0.37 * sine(2.4 * pitch * t)) + 0.24 * sine(pitch * 2 * t)
        bell *= np.exp(-3.3 * t) * np.minimum(1, t * 240)
        add(42 * BEAT + 0.041 * index, bell, 0.09, (index - 2) / 4)

    t = time_axis(DURATION)
    mix = np.tanh(1.45 * mix) * 0.94
    mix *= (np.minimum(1, t * 160) * np.minimum(1, (DURATION - t) / 0.45))[:, None]
    with wave.open(str(path), "wb") as file:
        file.setnchannels(2)
        file.setsampwidth(2)
        file.setframerate(SAMPLE_RATE)
        file.writeframes(np.rint(mix * 32767).astype("<i2").tobytes())
