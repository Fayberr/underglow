"""Build the recut's mechanical rhythm from the recordings' isolated game tracks."""

from pathlib import Path
import subprocess
import wave

import numpy as np


RATE = 48_000


def decode_game(path):
    data = subprocess.check_output([
        "ffmpeg", "-v", "error", "-i", str(path), "-map", "0:a:1", "-ac", "2",
        "-ar", str(RATE), "-f", "f32le", "pipe:1",
    ])
    return np.frombuffer(data, dtype="<f4").reshape(-1, 2)


def seconds(duration):
    return np.arange(round(RATE * duration)) / RATE


def band(signal, low, high):
    bins = np.fft.rfftfreq(len(signal), 1 / RATE)
    weight = (1 - np.exp(-(bins / low) ** 2)) * np.exp(-(bins / high) ** 2)
    return np.fft.irfft(np.fft.rfft(signal) * weight, n=len(signal))


def feature(audio, start, duration, speed=1):
    indices = (start + seconds(duration) * speed) * RATE
    return np.interp(indices, np.arange(len(audio)), audio.mean(axis=1))


def make_mix(path: Path, source: Path, takes, cuts, fps, frames):
    duration = frames / fps
    mix = np.zeros((round(duration * RATE), 2))
    audio = {take.file: decode_game(source / f"{take.file}.mp4") for take in takes}
    rng = np.random.default_rng(4118)

    def put(at, sound, gain=1, pan=0):
        pos = round(at * RATE)
        count = min(len(sound), len(mix) - pos)
        if count <= 0:
            return
        signal = sound[:count]
        if signal.ndim == 1:
            signal = signal[:, None] * np.sqrt([(1 - pan) / 2, (1 + pan) / 2])
        mix[pos : pos + count] += signal * gain

    for take in takes:
        start = round(take.start * RATE)
        window = audio[take.file][start : start + round(take.length * RATE / fps)].copy()
        t = seconds(len(window) / RATE)
        envelope = np.minimum(1, t / 0.042) * np.minimum(1, (t[-1] - t) / 0.10)
        put(take.timeline_start / fps, window * envelope[:, None], gain=1.86)

    t = seconds(0.35)
    metal = band(feature(audio["aurora"], 23.45, 0.35, 1.22), 220, 7700)
    metal = np.tanh(metal * 7) * np.exp(-15 * t) * np.minimum(1, t * 360)
    t = seconds(0.40)
    rotor = band(feature(audio["wall"], 21.82, 0.40, 0.47), 52, 2000)
    rotor = np.tanh(rotor * 6.8) * np.sin(np.pi * t / 0.40) ** 1.25

    def strike(at, amplitude, bright=True):
        t = seconds(0.255)
        sub = np.sin(2 * np.pi * (47 * t + 5.7 * (1 - np.exp(-25 * t))))
        sub *= np.minimum(1, t * 1300) * np.exp(-16 * t)
        grit = band(rng.normal(0, 0.55, len(t)), 1500, 6900)
        grit *= np.exp(-50 * t) * np.minimum(1, t * 2500)
        put(at, sub + (grit * 0.45 if bright else 0), amplitude)
        if bright:
            put(at + 0.012, metal, amplitude * 0.55, 0.18)

    strike(0.04, 0.45, False)
    put(0.05, rotor, 0.43, -0.22)
    strike(0.68, 0.37)
    strike(1.38, 0.33, False)
    strike(2.40, 0.34)
    for index, frame in enumerate(cuts[:-1]):
        at = frame / fps
        put(at - 0.21, rotor, 0.31, (-1) ** index * 0.42)
        strike(at, 0.66 if index in (0, 2, 4) else 0.51)
    for index, at in enumerate((3.45, 3.64, 3.83, 5.86, 6.60, 7.12, 9.84, 10.37)):
        put(at, metal, 0.55, (-1) ** index * 0.35)
    for at in (4.22, 4.65, 7.88, 8.52, 10.66, 12.02, 12.62, 13.25):
        strike(at, 0.32, False)

    keep = (seconds(duration) >= 10.85) & (seconds(duration) < 11.06)
    mix[keep] *= 0.14
    strike(14.55, 0.49)
    end = cuts[-1] / fps
    strike(end, 0.70, False)

    t = seconds(2.7)
    rumble = band(feature(audio["aurora"], 23.30, 2.7, 0.35), 32, 980)
    decay = np.minimum(t * 36, 1) * np.exp(-1.88 * t)
    put(end + 0.018, np.tanh(rumble * 7) * decay, 0.39, -0.07)
    put(end + 0.15, metal, 0.43)

    t = seconds(duration)
    mix *= (np.minimum(1, t / 0.018) * np.minimum(1, (duration - t) / 0.35))[:, None]
    mix = np.tanh(mix * 1.52) * 0.79
    with wave.open(str(path), "wb") as file:
        file.setnchannels(2)
        file.setsampwidth(2)
        file.setframerate(RATE)
        file.writeframes(np.rint(mix * 32767).astype("<i2").tobytes())
