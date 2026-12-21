#!/usr/bin/env python3
"""Synthesize the sound for the Underglow TikTok promo, from nothing but maths.

Every hit lands on a cue from timeline.py, the same cues the picture follows.
120 BPM, F minor pentatonic. Writes a 48 kHz stereo WAV.

    python3 tools/tiktok/sound.py --out release/tiktok/sound.wav
"""

import argparse
import math
from pathlib import Path
import sys
import wave

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
import timeline as tl  # noqa: E402

SR = 48000
BEAT = tl.BEAT
TAIL = 3.0
N = int((tl.DUR + TAIL) * SR)

# F minor pentatonic, as semitones above F.
F1 = 43.654


def hz(semi, base=F1):
    return base * 2 ** (semi / 12.0)


rng = np.random.default_rng(2024)


def tt(dur):
    return np.arange(int(dur * SR), dtype=np.float64) / SR


def exp_env(t, tau):
    return np.exp(-t / tau)


def lp(x, fc):
    """One-pole low-pass, as a truncated exponential kernel."""
    a = 1 - math.exp(-2 * math.pi * fc / SR)
    n = int(min(len(x), max(8, 9 / a)))
    k = a * (1 - a) ** np.arange(n)
    if len(x) > 4000:
        size = 1 << int(math.ceil(math.log2(len(x) + n)))
        return np.fft.irfft(np.fft.rfft(x, size) * np.fft.rfft(k, size), size)[: len(x)]
    return np.convolve(x, k)[: len(x)]


def hp(x, fc):
    return x - lp(x, fc)


def noise(dur):
    return rng.standard_normal(int(dur * SR))


class Mix:
    def __init__(self):
        self.dry = np.zeros((2, N))
        self.wet = np.zeros((2, N))  # reverb send
        self.duck = np.ones(N)

    def put(self, t0, sig, gain=1.0, pan=0.0, send=0.0, bus=None):
        i0 = int(round(t0 * SR))
        if i0 >= N or i0 < 0:
            return
        sig = sig[: N - i0]
        l, r = math.cos((pan + 1) * math.pi / 4), math.sin((pan + 1) * math.pi / 4)
        target = self.dry if bus is None else bus
        target[0, i0 : i0 + len(sig)] += sig * gain * l * 1.414
        target[1, i0 : i0 + len(sig)] += sig * gain * r * 1.414
        if send:
            self.wet[0, i0 : i0 + len(sig)] += sig * gain * send * l * 1.414
            self.wet[1, i0 : i0 + len(sig)] += sig * gain * send * r * 1.414


# ----------------------------------------------------------------------------------------------
# Voices
# ----------------------------------------------------------------------------------------------

def kick(level=1.0):
    t = tt(0.42)
    f = 46 + 130 * np.exp(-t / 0.032)
    ph = 2 * np.pi * np.cumsum(f) / SR
    body = np.sin(ph) * exp_env(t, 0.16)
    click = hp(noise(0.02), 1800) * exp_env(tt(0.02), 0.003)
    out = body * 1.0
    out[: len(click)] += click * 0.35
    return np.tanh(out * 1.5) * level


def hat(open_=False, level=1.0):
    d = 0.22 if open_ else 0.05
    t = tt(d)
    return hp(noise(d), 6500) * exp_env(t, 0.09 if open_ else 0.014) * level


def clap(level=1.0):
    out = np.zeros(int(0.32 * SR))
    for off, g in ((0.0, 0.8), (0.011, 0.9), (0.023, 1.0)):
        b = hp(lp(noise(0.12), 3600), 900) * exp_env(tt(0.12), 0.018)
        i = int(off * SR)
        out[i : i + len(b)] += b * g
    tail = hp(lp(noise(0.3), 2800), 900) * exp_env(tt(0.3), 0.07)
    out[: len(tail)] += tail * 0.5
    return out * level


def tom(f0=150, f1=62, dur=0.5, level=1.0):
    t = tt(dur)
    f = f1 + (f0 - f1) * np.exp(-t / 0.06)
    ph = 2 * np.pi * np.cumsum(f) / SR
    snap = hp(noise(dur), 1500) * exp_env(t, 0.012) * 0.35
    return (np.sin(ph) * exp_env(t, 0.17) + snap) * level


def bass(freq, dur=0.22, level=1.0):
    t = tt(dur)
    saw = 2 * ((t * freq) % 1.0) - 1
    body = lp(saw, 520) * 1.4 + np.sin(2 * np.pi * freq * t) * 0.9
    env = np.minimum(1, t / 0.004) * exp_env(t, 0.13)
    return np.tanh(body * env * 1.3) * level


def pluck(freq, dur=1.1, level=1.0, bright=1.0):
    """A glassy, bell-ish pluck: three partials that fade at different speeds."""
    t = tt(dur)
    s = np.sin(2 * np.pi * freq * t) * exp_env(t, 0.34)
    s += 0.45 * np.sin(2 * np.pi * freq * 2.005 * t) * exp_env(t, 0.20) * bright
    s += 0.22 * np.sin(2 * np.pi * freq * 3.01 * t + 0.4) * exp_env(t, 0.09) * bright
    att = np.minimum(1, t / 0.003)
    return s * att * level


def pickup(level=1.0):
    """The boost pad: a quick upward glide that lands on a bright two-note chime."""
    t = tt(0.9)
    f = 700 + 700 * np.minimum(1, t / 0.05)
    ph = 2 * np.pi * np.cumsum(f) / SR
    a = np.sin(ph) * exp_env(t, 0.3)
    top = np.sin(2 * np.pi * 2093 * t) * exp_env(t, 0.22) * 0.55 * np.minimum(1, t / 0.02)
    sparkle = hp(noise(0.9), 7000) * exp_env(t, 0.05) * 0.25
    return (a + top + sparkle) * level


def ui_click(level=1.0):
    t = tt(0.06)
    tick = np.sin(2 * np.pi * 1900 * t) * exp_env(t, 0.006)
    snap = hp(lp(noise(0.06), 6500), 1800) * exp_env(t, 0.004)
    return (tick * 0.7 + snap * 0.8) * level


def riser(dur, level=1.0, lo=180, hi=5200):
    t = tt(dur)
    u = t / dur
    f = lo * (hi / lo) ** (u ** 1.3)
    ph = 2 * np.pi * np.cumsum(f) / SR
    tone = np.sin(ph) * 0.35 + np.sin(ph * 1.5) * 0.12
    n = hp(noise(dur), 1500 + 3500 * 0) * (u ** 2.2)
    return (tone + n * 0.9) * (u ** 1.6) * level


def fall(dur, level=1.0, hi=3400, lo=140):
    t = tt(dur)
    u = t / dur
    f = hi * (lo / hi) ** (u ** 0.8)
    ph = 2 * np.pi * np.cumsum(f) / SR
    n = hp(noise(dur), 800) * (1 - u) ** 1.5
    return (np.sin(ph) * 0.4 * (1 - u) + n * 0.5) * level


def reverse_swell(dur, level=1.0):
    n = hp(lp(noise(dur), 9000), 900)
    t = tt(dur)
    return n * (t / dur) ** 3 * level


def boom(level=1.0, dur=1.6):
    t = tt(dur)
    f = 30 + 70 * np.exp(-t / 0.10)
    ph = 2 * np.pi * np.cumsum(f) / SR
    body = np.sin(ph) * exp_env(t, 0.55)
    crack = hp(noise(dur), 900) * exp_env(t, 0.05) * 0.5
    return np.tanh((body * 1.4 + crack)) * level


def pad(freqs, dur, level=1.0, open_to=2400):
    """Detuned saws, slowly opening, a swell in and a long fade."""
    t = tt(dur)
    out = np.zeros_like(t)
    for f in freqs:
        for det in (-0.07, 0.0, 0.08):
            fr = f * (1 + det * 0.01 * 6)
            out += 2 * ((t * fr) % 1.0) - 1
    out = lp(out / (len(freqs) * 3), open_to)
    env = np.minimum(1, t / 0.7) * np.exp(-t / (dur * 0.55))
    return out * env * level


# ----------------------------------------------------------------------------------------------
# Arrangement
# ----------------------------------------------------------------------------------------------

BASS_A = [0, None, 0, 12, None, 0, 3, 7]
BASS_B = [0, None, 0, 12, None, 0, 5, 3]


def convolve_reverb(x, rt=1.7, damp=0.55):
    n = int(rt * SR)
    t = np.arange(n) / SR
    out = []
    for ch in range(2):
        ir = rng.standard_normal(n) * np.exp(-t * 6.9 / rt)
        ir = lp(ir, 5200) * (1 - damp) + lp(ir, 900) * damp  # darker tail
        ir[: int(0.012 * SR)] *= np.linspace(0, 1, int(0.012 * SR))
        size = 1 << int(math.ceil(math.log2(len(x[ch]) + n)))
        out.append(np.fft.irfft(np.fft.rfft(x[ch], size) * np.fft.rfft(ir, size), size)[: len(x[ch])])
    return np.array(out) * 0.045


def build():
    m = Mix()
    kick_times = []
    D = tl.T_CYCLE
    # ---- Hook: tension, a drained meter and a refill ----------------------------------------
    m.put(0.0, boom(0.55, 1.2), pan=0.0)
    m.put(0.0, hat(level=0.5), pan=0.3)
    for k in range(8):
        m.put(k * 0.25, hat(level=0.20 + 0.03 * k), pan=0.35 if k % 2 else -0.35)
    m.put(0.2, fall(0.8, 0.55), pan=-0.1, send=0.2)
    m.put(1.0, pickup(0.80), pan=0.0, send=0.5)
    m.put(1.0, kick(0.9))
    kick_times.append(1.0)
    m.put(1.0, boom(0.28, 0.8))
    m.put(1.0, riser(1.0, 0.75), pan=0.0, send=0.2)
    for k in range(8):  # snare roll into the drop
        t0 = 1.5 + k * 0.0625
        m.put(t0, clap(0.10 + 0.07 * k), pan=0.0)
    m.put(1.5, kick(0.8))
    kick_times.append(1.5)
    m.put(1.6, ui_click(0.28), pan=0.5)
    # ---- The drop and the preset cycle ------------------------------------------------------
    t = D
    while t < tl.T_END - 0.001:
        # four on the floor from the drop until the breakdown, drums rest through the restore lines
        if not (tl.T_RESTORE <= t < tl.T_END):
            m.put(t, kick(1.0))
            kick_times.append(t)
        t += BEAT
    t = D + 0.25
    while t < tl.T_RESTORE:
        m.put(t, hat(open_=(abs(((t - D) % 1.0) - 0.25) < 0.01 and t >= tl.T_WORDS), level=0.30), pan=0.25)
        t += 0.5
    t = D + 0.5
    while t < tl.T_RESTORE:
        m.put(t, clap(0.55), pan=0.0, send=0.18)
        t += 1.0
    # sixteenth hats while the words fly
    t = tl.T_WORDS
    while t < tl.T_RESTORE:
        m.put(t + 0.125, hat(level=0.17), pan=-0.3)
        t += 0.25
    # bass in eighths
    t, bar = D, 0
    while t < tl.T_RESTORE:
        pat = BASS_A if bar % 2 == 0 else BASS_B
        for k, semi in enumerate(pat):
            if semi is not None:
                m.put(t + k * 0.25, bass(hz(semi + 12), 0.22, 0.62))
        t += 2.0
        bar += 1
    # preset plucks: the melody climbs with the colours
    melody = [7 + 12, 10 + 12, 12 + 12, 15 + 12]  # C, Eb, F, Ab (an octave above the bass)
    for k, (st, _) in enumerate(tl.CYCLE):
        m.put(st, pluck(hz(melody[k] + 12), 1.2, 0.55), pan=(-0.4 if k % 2 else 0.4), send=0.55)
        m.put(st + 0.25, pluck(hz(melody[k] + 12 - 5), 0.8, 0.22), pan=(0.5 if k % 2 else -0.5), send=0.5)
        m.put(st, ui_click(0.55), pan=0.3)
        m.put(st + 0.01, pickup(0.22), pan=0.0, send=0.35)
    # ---- Colour sweep: a climbing arpeggio, 16ths, over the whole hue wheel --------------------
    sweep_len = tl.SWEEP_END - tl.T_SWEEP
    arp = [0, 3, 7, 10, 12, 15, 19, 22]
    steps = int(sweep_len / 0.125)
    for k in range(steps):
        semi = arp[k % 8] + 12 + 12 * min(2, k // 8)
        lvl = 0.16 + 0.24 * (k / steps)
        m.put(tl.T_SWEEP + k * 0.125, pluck(hz(semi + 12), 0.5, lvl, 0.7), pan=math.sin(k * 0.9) * 0.55, send=0.4)
    m.put(tl.T_SWEEP, riser(2.0, 0.65, lo=300, hi=7000), send=0.2)
    m.put(tl.T_SWEEP, ui_click(0.4), pan=0.2)
    # ---- Word burst: rising notes, one per word ------------------------------------------------
    scale = [0, 3, 5, 7, 10, 12, 15, 17, 19, 22]
    for n in range(len(tl.WORDS)):
        t0 = tl.T_WORDS + n * tl.WORD_STEP
        m.put(t0, pluck(hz(scale[n] + 24), 0.7, 0.42), pan=(n % 3 - 1) * 0.35, send=0.35)
        m.put(t0, ui_click(0.34), pan=0.4)
    m.put(tl.T_WORDS, boom(0.55, 1.0))
    m.put(tl.T_WORDS - 0.5, reverse_swell(0.5, 0.5), send=0.3)
    # ---- Breakdown: the four lines and the click ----------------------------------------------
    m.put(tl.T_RESTORE - 0.02, boom(0.5, 0.9))
    for k, (st, _) in enumerate(tl.RESTORE_LINES[:3]):
        m.put(st, tom(150 - 12 * k, 64, 0.5, 0.95), pan=0.0, send=0.25)
        m.put(st, pluck(hz([0, 7, 12][k] + 36), 1.0, 0.18), pan=0.0, send=0.6)
    m.put(tl.RESTORE_LINES[2][0] + 0.25, tom(130, 60, 0.4, 0.5), send=0.2)
    m.put(9.0, reverse_swell(1.0, 0.8), send=0.25)
    m.put(tl.RESTORE_CLICK - 0.5, riser(0.5, 0.45, 600, 6000), send=0.2)
    m.put(tl.RESTORE_CLICK, kick(1.0))
    kick_times.append(tl.RESTORE_CLICK)
    m.put(tl.RESTORE_CLICK, boom(0.95, 1.8))
    m.put(tl.RESTORE_CLICK, ui_click(0.9), pan=0.0)
    m.put(tl.RESTORE_CLICK + 0.04, pickup(0.7), send=0.5)
    m.put(tl.RESTORE_CLICK, clap(0.7), send=0.3)
    for k, semi in enumerate((19, 24, 29)):
        m.put(tl.RESTORE_CLICK + 0.06 + 0.07 * k, pluck(hz(semi + 24), 0.9, 0.32), pan=(k - 1) * 0.4, send=0.6)
    # ---- End card ------------------------------------------------------------------------------
    m.put(tl.T_END - 0.25, riser(0.25, 0.3, 1200, 8000))
    m.put(tl.T_END, boom(1.0, 2.4))
    m.put(tl.T_END, kick(0.9))
    kick_times.append(tl.T_END)
    chord = [hz(s + 24) for s in (0, 7, 10, 15, 19)]  # Fm9
    m.put(tl.T_END, pad(chord, 3.6, 0.55, 2800), send=0.55)
    m.put(tl.T_END, pad([hz(0 + 12), hz(7 + 12)], 3.6, 0.65, 400), send=0.1)
    for k, semi in enumerate((24, 31, 34, 36, 39)):
        m.put(tl.T_END + 0.45 + 0.13 * k, pluck(hz(semi + 24), 1.6, 0.30), pan=(k % 2 * 2 - 1) * 0.45, send=0.7)
    t = tl.T_END + 1.0
    while t < tl.DUR - 0.2:  # a quiet pulse under the call to action
        m.put(t, kick(0.5))
        kick_times.append(t)
        m.put(t + 0.25, hat(level=0.2), pan=0.3)
        t += BEAT
    m.put(tl.T_END + 3.0, pluck(hz(12 + 36), 2.0, 0.2), pan=0.2, send=0.8)
    m.put(tl.T_END + 3.5, pluck(hz(7 + 36), 2.0, 0.18), pan=-0.2, send=0.8)

    # Kicks duck everything else a little (sidechain), so the bass breathes instead of piling up.
    tgrid = np.arange(N) / SR
    duck = np.ones(N)
    for k in kick_times:
        i = int(k * SR)
        d = np.zeros(N)
        seg = tgrid[i : i + int(0.3 * SR)] - k
        d[i : i + len(seg)] = 0.55 * np.exp(-seg / 0.09)
        duck -= d
    duck = np.clip(duck, 0.3, 1.0)
    mixed = m.dry * duck + convolve_reverb(m.wet) * 1.0
    # Master: drop inaudible sub-bass, scale so only the rare peaks reach the soft clip, fade the last second.
    mixed = np.array([hp(mixed[0], 28), hp(mixed[1], 28)])
    mixed = mixed * (0.78 / np.percentile(np.abs(mixed), 99.8))
    out = np.tanh(mixed * 1.05) / np.tanh(1.05)
    n = int(tl.DUR * SR)
    out = out[:, :n]
    fade = np.ones(n)
    f0 = int((tl.DUR - 1.0) * SR)
    fade[f0:] = np.linspace(1, 0, n - f0) ** 1.5
    return out * fade


def write_wav(path, data):
    pcm = (np.clip(data, -1, 1) * 32767).astype("<i2").T.copy()
    with wave.open(str(path), "wb") as w:
        w.setnchannels(2)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes(pcm.tobytes())


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default="release/tiktok/sound.wav")
    a = ap.parse_args()
    data = build()
    peak = float(np.max(np.abs(data)))
    data = data / peak * 0.89
    Path(a.out).parent.mkdir(parents=True, exist_ok=True)
    write_wav(a.out, data)
    print(f"wrote {a.out} ({tl.DUR:.1f} s, peak before norm {peak:.2f})")


if __name__ == "__main__":
    main()
