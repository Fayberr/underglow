#!/usr/bin/env python3
"""A single Rocket League play interrupted by the Underglow sky selection."""

import argparse
from functools import lru_cache
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import wave

import numpy as np
from PIL import Image, ImageDraw, ImageFont

from game_audio import RATE, band, decode_game, feature, seconds
from render import FORMATS, FPS, REPO, RESAMPLE, ramp, render, rounded_mask


INK = (11, 6, 14)
MILK = (249, 242, 249)
PINK = (255, 157, 202)
FONT_DIR = REPO / "node_modules/@fontsource-variable/archivo/files"
GAME_START = 17.42
FREEZE = 90
INSERT = 120
GAME_FRAMES = 219
END = GAME_FRAMES + INSERT
FRAMES = END + 92


def decode_frames(path, size, start, count):
    width, height = size
    command = [
        "ffmpeg", "-v", "error", "-ss", str(start), "-threads", "2", "-i", str(path),
        "-an", "-vf", f"fps={FPS}", "-frames:v", str(count),
        "-threads", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1",
    ]
    content = subprocess.check_output(command)
    stride = width * height * 3
    if len(content) != count * stride:
        raise ValueError(f"{path.name} did not yield {count} frames at {width}×{height}")
    return tuple(Image.frombytes("RGB", size, content[i : i + stride])
                 for i in range(0, len(content), stride))


class Edit:
    def __init__(self, size, gameplay, editor, font_dir):
        self.size = size
        self.w, self.h = size
        self.vertical = self.h > self.w
        self.gameplay = gameplay
        self.editor = editor
        self.font_dir = font_dir
        with Image.open(REPO / "assets/underglow-logo-1024.png") as original:
            logo = original.convert("RGBA")
            self.logo = logo.crop(logo.getbbox()).resize((122, 122), RESAMPLE)
        self.paused = self.game(FREEZE - 1)
        self.after_goal = self.game(GAME_FRAMES - 1)
        self.ink = Image.new("RGB", size, INK)
        y = np.linspace(0, 1, self.h)
        x = np.linspace(0, 1, self.w)
        top = 0.79 * (1 - np.clip(y / 0.51, 0, 1)) ** 1.32
        side = 0.24 * (1 - x)**2 if not self.vertical else np.zeros(self.w)
        self.shade = Image.fromarray(np.uint8(np.minimum(1, top[:, None] + side[None, :]) * 255))

    @lru_cache(maxsize=32)
    def lettering(self, value, size, weight, condensed):
        font = ImageFont.truetype(self.font_dir / "archivo-latin-wdth-normal.woff2", size)
        font.set_variation_by_axes([weight, condensed])
        _, _, right, bottom = font.getbbox(value, anchor="lt")
        mask = Image.new("L", (right + 6, bottom + 7))
        ImageDraw.Draw(mask).text((0, 0), value, 255, font=font, anchor="lt")
        return mask

    def text(self, canvas, x, y, value, size, weight=820, color=MILK,
             *, center=False, alpha=1, condensed=100):
        if alpha <= 0:
            return
        mask = self.lettering(value, size, weight, condensed)
        if alpha < 1:
            mask = mask.point(lambda p: round(p * alpha))
        if center:
            x -= mask.width / 2
        x, y = round(x), round(y + (1 - alpha) * 13)
        canvas.paste(color, (x, y, x + mask.width, y + mask.height), mask)

    def game(self, number):
        frame = self.gameplay[number]
        if self.vertical:
            height = 645
            width = height * self.w / self.h
            x, y = 651, 373
        else:
            width, height = 1192, 670.5
            x, y = 644, 356
        bounds = (x - width / 2, y - height / 2, x + width / 2, y + height / 2)
        return frame.resize(self.size, Image.Resampling.BICUBIC, box=bounds)

    def opening(self, frame):
        canvas = self.game(frame)
        fade = 1 - ramp(frame, 72, 15)
        canvas.paste(INK, (0, 0, *self.size), self.shade.point(lambda v: round(v * fade)))
        if self.vertical:
            x, y, size = 78, 260, 100
        else:
            x, y, size = 108, 146, 111
        self.text(canvas, x, y, "I put a nebula over", size, condensed=79,
                  alpha=ramp(frame, 2, 11) * fade)
        self.text(canvas, x, y + size * 0.87, "Rocket League.", size, color=PINK,
                  condensed=79, alpha=ramp(frame, 7, 11) * fade)
        return canvas

    def sky_editor(self, frame):
        # The same gameplay frame remains behind the entire insert.
        enter = ramp(frame, 0, 12)
        leave = 1 - ramp(frame, 105, 14)
        visibility = enter * leave
        canvas = Image.blend(self.paused, self.ink, 0.78 * visibility)
        raw = self.editor[frame]
        if self.vertical:
            x, y, w, h = 63, 580, 897, 725
            title_x, title_y, size = 77, 302, 119
            # Move the camera across the actual captured app from its preset
            # buttons to its preview panel after the click.
            shift = ramp(frame, 27, 24)
            source_w = 710
            source_h = source_w * h / w
            source_x = 17 + shift * 291
            source_y = 32
        else:
            x, y, w, h = 736, 164, 1092, 704
            title_x, title_y, size = 107, 384, 135
            source_w = 1004
            source_h = source_w * h / w
            source_x = 15
            source_y = 12
        if visibility > 0:
            w = round(w * (0.95 + 0.05 * visibility))
            h = round(h * (0.95 + 0.05 * visibility))
            y = round(y + 42 * (1 - visibility))
            view = raw.resize((w - 4, h - 4), RESAMPLE,
                              box=(source_x, source_y, source_x + source_w, source_y + source_h))
            panel = Image.new("RGB", (w, h), (111, 63, 92))
            panel.paste(view, (2, 2), rounded_mask(view.size, 16))
            mask = rounded_mask(panel.size, 18)
            if visibility < 1:
                mask = mask.point(lambda v: round(v * visibility))
            canvas.paste(panel, (x, y), mask)
        self.text(canvas, title_x + 4, title_y - 66, "UNDERGLOW  /  SKIES", 37, 640, PINK,
                  alpha=ramp(frame, 1, 10) * leave)
        self.text(canvas, title_x, title_y, "Crimson", size, condensed=89,
                  alpha=ramp(frame, 4, 12) * leave)
        self.text(canvas, title_x, title_y + size * 0.83, "Nebula.", size, condensed=89,
                  alpha=ramp(frame, 7, 12) * leave)
        confirm_y = 526 if self.vertical else 653
        self.text(canvas, title_x + 4, confirm_y, "Added to setup", 34, 620, PINK,
                  alpha=ramp(frame, 83, 9) * leave)
        return canvas

    def end_card(self, index):
        alpha = ramp(index, 0, 22)
        canvas = Image.blend(self.after_goal, self.ink, alpha * 0.93)
        x = self.w / 2 - (35 if self.vertical else 0)
        y = 573 if self.vertical else 246
        if alpha:
            badge = self.logo.getchannel("A").point(lambda value: round(value * alpha))
            canvas.paste(self.logo, (round(x - 61), y), badge)
        self.text(canvas, x, y + 168, "Underglow", 127 if self.vertical else 153,
                  center=True, alpha=ramp(index, 3, 18))
        self.text(canvas, x, y + 306, "Free on Windows", 42, 600, PINK,
                  center=True, alpha=ramp(index, 11, 17))
        self.text(canvas, x, y + 389, "underglow.fayber.dev", 48, 670,
                  center=True, alpha=ramp(index, 14, 17))
        return canvas

    def frame(self, number):
        if number < FREEZE:
            return self.opening(number)
        if number < FREEZE + INSERT:
            return self.sky_editor(number - FREEZE)
        if number < END:
            return self.game(number - INSERT)
        return self.end_card(number - END)


def smooth_step(t):
    return t * t * (3 - 2 * t)


def editor_clip(source, start, select, commit, duration):
    """Condense idle pointer travel while retaining the two real clicks and their results."""
    count = round(duration * FPS)
    originals = decode_frames(source, (1032, 670), start, count)
    keys = [(0, 0), (26, round((select - start) * FPS)), (56, round((select - start) * FPS) + 35),
            (79, round((commit - start) * FPS)), (119, count - 1)]
    target, origin = zip(*keys)
    indices = np.rint(np.interp(np.arange(INSERT), target, origin)).astype(int)
    return tuple(originals[index] for index in indices)


def make_sound(path, game):
    audio = decode_game(game)
    mix = np.zeros((round(FRAMES * RATE / FPS), 2))

    def put(at, samples, gain):
        start = round(at * RATE)
        length = min(len(samples), len(mix) - start)
        mix[start : start + length] += samples[:length] * gain

    for source_frame, frame_count, position in ((0, FREEZE, 0), (FREEZE, GAME_FRAMES - FREEZE, FREEZE + INSERT)):
        start = round(RATE * (GAME_START + source_frame / FPS))
        window = audio[start : start + round(frame_count * RATE / FPS)]
        t = seconds(len(window) / RATE)
        fades = (np.minimum(1, t / 0.048) * np.minimum(1, (t[-1] - t) / 0.13))[:, None]
        put(position / FPS, window * fades, 1.91)

    # The pause in the play uses a pitched-down layer from the boost sound.
    pause = FREEZE / FPS
    t = seconds(4.2)
    stretch = feature(audio, GAME_START + 1.70, 4.2, 0.30)
    envelope = np.sin(np.pi * np.clip(t / 4.2, 0, 1)) ** 1.6
    room = band(stretch, 42, 810) * envelope
    put(pause - 0.10, np.column_stack((room, np.roll(room, 109))), 1.85)

    rng = np.random.default_rng(328)
    t = seconds(0.13)
    click = band(rng.normal(0, 1, len(t)), 1250, 6800)
    click = (click * 0.33 + np.sin(2 * np.pi * 320 * t) * 0.45) * np.exp(-49 * t)
    click *= np.minimum(1, t * 1700)
    for frame in (26, 79):
        put(pause + frame / FPS, np.column_stack((click * 0.8, click)), 0.97)

    t = seconds(0.52)
    pulse = np.sin(2 * np.pi * (36 * t + 3.1 * (1 - np.exp(-18 * t))))
    pulse *= smooth_step(np.clip(t * 25, 0, 1)) * np.exp(-9 * t)
    put(pause - 0.035, np.column_stack((pulse, pulse)), 0.16)
    put((FREEZE + INSERT) / FPS - 0.10, np.column_stack((pulse, pulse)), 0.21)

    tail_length = (FRAMES - END) / FPS
    t = seconds(tail_length)
    tail = band(feature(audio, 23.63, tail_length, 0.37), 80, 1960)
    tail *= np.minimum(1, t / 0.08) * np.exp(-0.67 * t)
    tail *= smooth_step(np.clip((tail_length - t) / 0.54, 0, 1))
    put(END / FPS, np.column_stack((tail, np.roll(tail, 71))), 1.83)

    mix = np.tanh(mix * 1.24) * 0.86
    with wave.open(str(path), "wb") as file:
        file.setnchannels(2)
        file.setsampwidth(2)
        file.setframerate(RATE)
        file.writeframes(np.rint(mix * 32767).astype("<i2").tobytes())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", required=True, type=Path)
    parser.add_argument("--font-dir", type=Path, default=FONT_DIR)
    parser.add_argument("--out", type=Path, default=REPO / "release/promo")
    parser.add_argument("--format", choices=FORMATS, action="append")
    parser.add_argument("--previews", action="store_true")
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    source = args.source / "nebula.mp4"
    gameplay = decode_frames(source, (1288, 720), GAME_START, GAME_FRAMES)
    editor = editor_clip(args.source / "sky-editor.mp4", 1.62, 2.37, 4.23, 3.40)
    with TemporaryDirectory(prefix="underglow-nebula-") as directory:
        audio = Path(directory) / "mix.wav"
        if not args.previews:
            make_sound(audio, source)
        for platform in args.format or FORMATS:
            edit = Edit(FORMATS[platform], gameplay, editor, args.font_dir)
            if args.previews:
                for frame in (37, 109, 124, 145, 172, 202, 230, 296, 321, 392):
                    image = edit.frame(frame)
                    image.thumbnail((780, 780))
                    image.save(args.out / f"{platform}-{frame}.jpg", quality=94)
                continue
            ratio = "9x16" if platform == "tiktok" else "16x9"
            out = args.out / f"Underglow-v3-{platform}-{ratio}.mp4"
            print(f"Rendering {out}", flush=True)
            render(edit, out, audio, duration=FRAMES / FPS)


if __name__ == "__main__":
    main()
