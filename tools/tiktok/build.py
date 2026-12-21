#!/usr/bin/env python3
"""Build the Underglow TikTok promo end to end.

    npm ci
    npm run dev -- --port 5199 &                       # the app, on its sample data
    python3 tools/tiktok/build.py --steps capture,compose,sound,mux

Needs Python 3.10+ with NumPy, Pillow and Playwright (browsers come from the
Playwright cache), and FFmpeg with libx264 and AAC.
"""

import argparse
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]


def run(cmd):
    print("+", " ".join(str(c) for c in cmd), flush=True)
    subprocess.check_call([str(c) for c in cmd])


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--steps", default="meter,capture,compose,sound,mux")
    ap.add_argument("--url", default="http://127.0.0.1:5199")
    ap.add_argument("--work", default=str(ROOT / "release/tiktok"))
    ap.add_argument("--final", default=str(ROOT / "release/tiktok/Underglow-tiktok-1080x1920.mp4"))
    ap.add_argument("--workers", default="4")
    a = ap.parse_args()
    work = Path(a.work)
    steps = a.steps.split(",")
    if "meter" in steps:
        run(["cargo", "build", "--release", "--manifest-path", HERE / "boost-render/Cargo.toml"])
        run([sys.executable, HERE / "meter.py", "--out", work])
    if "capture" in steps:
        run([sys.executable, HERE / "capture.py", "--url", a.url, "--out", work, "--workers", "3"])
    if "compose" in steps:
        run([sys.executable, HERE / "compose.py", "--root", work, "--workers", a.workers])
    if "sound" in steps:
        run([sys.executable, HERE / "sound.py", "--out", work / "sound.wav"])
    if "mux" in steps:
        # TikTok plays loud: normalise to about -14 LUFS with headroom for the encoder.
        run([
            "ffmpeg", "-v", "error", "-y", "-i", work / "video.mp4", "-i", work / "sound.wav",
            "-af", "loudnorm=I=-14:TP=-1.5:LRA=9", "-c:v", "copy", "-c:a", "aac", "-b:a", "192k", "-ar", "48000",
            "-movflags", "+faststart", "-shortest", a.final,
        ])
        print("wrote", a.final)


if __name__ == "__main__":
    main()
