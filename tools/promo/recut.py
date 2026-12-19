#!/usr/bin/env python3
"""Cut the footage-led Underglow trailer for TikTok and X."""

import argparse
from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

import numpy as np
from PIL import Image, ImageDraw, ImageFont, ImageOps

from game_audio import make_mix
from render import FORMATS, FPS, REPO, RESAMPLE, clamp, ramp, render, rounded_mask


INK = (11, 12, 14)
MILK = (244, 250, 241)
LIME = (203, 255, 75)
FONT = "node_modules/@fontsource-variable/archivo/files"
FRAMES = 546


@dataclass(frozen=True)
class Take:
    file: str
    start: float
    timeline_start: int
    timeline_end: int

    @property
    def length(self):
        return self.timeline_end - self.timeline_start


GAMEPLAY = (
    Take("nebula", 18.55, 0, 98),
    Take("wall", 20.60, 220, 280),
    Take("aurora", 20.02, 334, 448),
)
BOOST_TAKES = (("boost-sweep", 1.27), ("boost-sweep", 2.10), ("boost", 13.01))
CUTS = (98, 154, 220, 280, 334, 448)


def load_take(path, start, count):
    width, height = (1600, 1000) if path.stem.startswith("boost") else (1288, 720)
    args = [
        "ffmpeg", "-v", "error", "-ss", str(start), "-threads", "2", "-i", str(path),
        "-an", "-vf", f"fps={FPS},scale={width}:{height}", "-frames:v", str(count),
        "-threads", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1",
    ]
    content = subprocess.check_output(args)
    frame_size = width * height * 3
    if len(content) != count * frame_size:
        raise ValueError(f"{path.name} did not yield {count} video frames from {start:.2f}s")
    return [Image.frombytes("RGB", (width, height), content[pos : pos + frame_size])
            for pos in range(0, len(content), frame_size)]


def crop(source, rect):
    left, top, right, bottom = rect
    return source.crop((round(left * source.width), round(top * source.height),
                        round(right * source.width), round(bottom * source.height)))


class Trailer:
    def __init__(self, size, source_dir, font_dir):
        self.size = size
        self.w, self.h = size
        self.portrait = self.h > self.w
        self.font_dir = font_dir
        self.game = [load_take(source_dir / f"{take.file}.mp4", take.start, take.length)
                     for take in GAMEPLAY]
        self.boost = [load_take(source_dir / f"{name}.mp4", start, 22)
                      for name, start in BOOST_TAKES]
        items = Image.open(REPO / "site/src/img/items-2560.webp").convert("RGB")
        ball = Image.open(REPO / "site/src/img/ball-2560.webp").convert("RGB")
        self.wheels = [crop(items, (x, 0.254, x + 0.117, 0.49)) for x in (0.084, 0.324, 0.445)]
        self.items = crop(items, (0.074, 0.039, 0.700, 0.745))
        self.ball = crop(ball, (0.734, 0.105, 0.973, 0.350))
        self.ball_ui = crop(ball, (0.068, 0.042, 0.702, 0.650))
        with Image.open(REPO / "assets/underglow-logo-1024.png") as logo:
            self.logo = logo.convert("RGBA")
            self.logo = self.logo.crop(self.logo.getbbox())
        self.gradient = self.make_shade()
        self.still = self.gameplay(2, len(self.game[2]) - 18)

    def make_shade(self):
        y = np.linspace(0, 1, self.h)
        x = np.linspace(0, 1, self.w)
        top = 0.73 * (1 - np.clip(y / 0.53, 0, 1)) ** 1.8
        bottom = 0.42 * np.clip((y - 0.58) / 0.42, 0, 1)
        left = 0.35 * (1 - x)**2 if not self.portrait else np.zeros(self.w)
        opacity = np.minimum(0.90, top[:, None] + bottom[:, None] + left[None, :])
        return Image.fromarray((opacity * 255).astype(np.uint8))

    @lru_cache(maxsize=60)
    def type_mask(self, label, size, italic, weight, width):
        style = "italic" if italic else "normal"
        font = ImageFont.truetype(self.font_dir / f"archivo-latin-wdth-{style}.woff2", size)
        font.set_variation_by_axes([weight, width])
        box = font.getbbox(label, anchor="lt")
        layer = Image.new("L", (box[2] - min(0, box[0]) + 3, box[3] + 4))
        ImageDraw.Draw(layer).text((-min(0, box[0]), 0), label, font=font, fill=255, anchor="lt")
        return layer

    def text(self, canvas, x, y, label, size, color=MILK, *, italic=False, width=100,
             weight=880, opacity=1, center=False):
        if opacity <= 0:
            return
        mask = self.type_mask(label, size, italic, weight, width)
        if center:
            x -= mask.width / 2
        if opacity < 1:
            mask = mask.point(lambda p: round(opacity * p))
        x, y = round(x), round(y + (1 - opacity) * 28)
        canvas.paste(color, (x, y, x + mask.width, y + mask.height), mask)

    def title(self, canvas, labels, frame, position, size, accent=LIME, width=76):
        x, y = position
        for line, label in enumerate(labels):
            progress = ramp(frame, 2 + line * 5, 12)
            self.text(canvas, x - 68 * (1 - progress), y + round(line * size * 0.78),
                      label, size, accent if line else MILK, italic=True, width=width,
                      opacity=progress)

    def tag(self, canvas, x, y, label):
        draw = ImageDraw.Draw(canvas)
        draw.rectangle((x, y + 2, x + 7, y + 27), fill=LIME)
        self.text(canvas, x + 22, y, label, 33, color=MILK, width=113, weight=630)

    def gameplay(self, index, frame):
        raw = self.game[index][frame]
        if self.portrait:
            # Ball camera keeps the ball close to the middle. Reframe inside that view
            # to lose the names and side HUD while leaving room for the airborne car.
            horizontal = (0.506, 0.505, 0.518)[index]
            vertical = (0.48, 0.52, 0.56)[index]
            aspect = self.w / self.h
            height = 638
            width = height * aspect
            x, y = raw.width * horizontal, raw.height * vertical
        else:
            width, height = 1216, 684
            x, y = 644, 360
        y = max(height / 2, min(raw.height - height / 2, y))
        box = (x - width / 2, y - height / 2, x + width / 2, y + height / 2)
        return raw.resize(self.size, Image.Resampling.BICUBIC, box=box)

    def opening(self, frame):
        canvas = self.gameplay(0, frame)
        if frame >= 11:
            opacity = min(1.0, (frame - 11) / 7)
            canvas.paste(INK, (0, 0, *self.size),
                         self.gradient.point(lambda value: round(value * opacity)))
            if self.portrait:
                self.tag(canvas, 86, 220, "UNDERGLOW")
                self.title(canvas, ("ROCKET LEAGUE.", "YOUR LOOK."), frame - 11,
                           (82, 301), 107, width=68)
            else:
                self.tag(canvas, 104, 151, "UNDERGLOW")
                self.title(canvas, ("ROCKET LEAGUE.", "YOUR LOOK."), frame - 11,
                           (97, 227), 122, width=68)
        return canvas

    def feature_background(self, local, color):
        canvas = Image.new("RGB", self.size, INK)
        draw = ImageDraw.Draw(canvas, "RGBA")
        start = self.w * (0.06 if self.portrait else 0.31) + local * 2.4
        upper = self.h * (0.36 if self.portrait else 0.17)
        lower = self.h * (0.72 if self.portrait else 0.90)
        draw.polygon(((start + 240, upper), (self.w, upper - 70), (self.w, lower + 140),
                      (start - 210, lower)), fill=(*color, 33))
        for band in range(7):
            x = start + band * 46
            draw.line((x + 245, upper, x - 185, lower), fill=(*color, 56), width=2)
        return canvas

    def tile(self, canvas, source, x, y, w, h, angle=0, border=(73, 82, 75)):
        w, h = round(w), round(h)
        photo = ImageOps.fit(source, (w - 4, h - 4), method=RESAMPLE)
        layer = Image.new("RGBA", (w, h))
        draw = ImageDraw.Draw(layer)
        draw.rounded_rectangle((0, 0, w - 1, h - 1), radius=16, fill=border)
        layer.paste(photo, (2, 2), rounded_mask(photo.size, 14))
        layer = layer.rotate(angle, resample=Image.Resampling.BICUBIC, expand=True)
        px = round(x - layer.width / 2)
        py = round(y - layer.height / 2)
        canvas.paste(layer, (px, py), layer)

    def item_shot(self, frame):
        canvas = self.feature_background(frame, LIME)
        if self.portrait:
            title, x, y, w, h, gap = (86, 380), 493, 1020, 270, 345, 231
            preview = (530, 818, 917, 460)
        else:
            title, x, y, w, h, gap = (105, 367), 1324, 600, 287, 378, 250
            preview = (1336, 393, 936, 573)
        self.tile(canvas, self.items, *preview, angle=3)
        for index, wheel in enumerate(self.wheels):
            progress = ramp(frame, index * 3, 10)
            shift = (1 - progress) * self.w * 0.43
            self.tile(canvas, wheel, x + (index - 1) * gap + shift, y + index * 22,
                      w, h, (1 - index) * 8 + (1 - progress) * 9, border=LIME)
        self.title(canvas, ("SWAP YOUR", "ITEMS."), frame, title, 123 if self.portrait else 136)
        return canvas

    def boost_shot(self, frame):
        index, at = divmod(frame, 22)
        source = self.boost[index][at]
        accent = ((218, 147, 255), (255, 110, 137), (138, 225, 255))[index]
        canvas = self.feature_background(frame, accent)
        main = crop(source, (0.760, 0.114, 0.991, 0.408))
        settings = crop(source, (0.071, 0.026, 0.689, 0.454))
        punch = 1 - ramp(at, 0, 10)
        if self.portrait:
            title = (83, 325)
            self.tile(canvas, settings, 480, 1220, 758, 353, angle=4)
            self.tile(canvas, main, 502, 890 - 16 * punch, 551 + 22 * punch, 454, border=accent)
        else:
            title = (118, 333)
            self.tile(canvas, settings, 1355, 657, 953, 445, angle=4)
            self.tile(canvas, main, 1305, 462 - 16 * punch, 580 + 27 * punch, 496, border=accent)
        self.title(canvas, ("TUNE YOUR", "BOOST."), frame, title, 139, accent)
        return canvas

    def ball_shot(self, frame):
        gold = (255, 208, 112)
        canvas = self.feature_background(frame, gold)
        progress = ramp(frame, 0, 13)
        if self.portrait:
            title, x, y, size = (83, 300), 509, 950, 663
            preview = (512, 1229, 764, 388)
        else:
            title, x, y, size = (115, 347), 1390, 498, 573
            preview = (1297, 697, 911, 352)
        self.tile(canvas, self.ball_ui, *preview, angle=-5)
        self.tile(canvas, self.ball, x + 130 * (1 - progress), y - frame * 0.75,
                  size + frame * 1.2, size * 0.86, angle=2, border=gold)
        self.title(canvas, ("RESTYLE", "THE BALL."), frame, title, 138, gold)
        return canvas

    def sky_shot(self, frame):
        canvas = self.gameplay(2, frame)
        if frame > 60:
            return canvas
        shade = 0.58 * (1 - ramp(frame, 51, 10))
        canvas.paste(INK, (0, 0, *self.size), self.gradient.point(lambda value: round(value * shade)))
        title = (83, 282) if self.portrait else (103, 169)
        self.text(canvas, *title, "CUSTOM SKIES.", 108, italic=True, width=70,
                  opacity=ramp(frame, 2, 12) * (1 - ramp(frame, 51, 10)))
        return canvas

    def finish(self, frame):
        darkness = 0.72 + ramp(frame, 0, 24) * 0.19
        canvas = Image.blend(self.still, Image.new("RGB", self.size, INK), darkness)
        x = self.w // 2 - (36 if self.portrait else 0)
        y = 537 if self.portrait else 203
        progress = ramp(frame, 0, 14)
        logo_size = round(143 + 63 * (1 - progress))
        badge = self.logo.resize((logo_size, logo_size), RESAMPLE)
        canvas.paste(badge, (x - logo_size // 2, y + 17), badge)
        self.text(canvas, x, y + 198, "Underglow", 151 if not self.portrait else 128,
                  opacity=ramp(frame, 2, 16), center=True, weight=875)
        self.text(canvas, x, y + 341, "FREE ON WINDOWS", 37, LIME, weight=680,
                  opacity=ramp(frame, 8, 17), center=True, width=109)
        self.text(canvas, x, y + 427, "underglow.fayber.dev", 50, color=MILK,
                  opacity=ramp(frame, 10, 16), center=True, weight=670)
        return canvas

    def frame(self, frame):
        start_item, start_boost, start_wall, start_ball, start_aurora, end = CUTS
        if frame < start_item:
            return self.opening(frame)
        if frame < start_boost:
            canvas = self.item_shot(frame - start_item)
        elif frame < start_wall:
            canvas = self.boost_shot(frame - start_boost)
        elif frame < start_ball:
            canvas = self.gameplay(1, frame - start_wall)
        elif frame < start_aurora:
            canvas = self.ball_shot(frame - start_ball)
        elif frame < end:
            canvas = self.sky_shot(frame - start_aurora)
        else:
            canvas = self.finish(frame - end)
        distance = min(abs(frame - point) for point in CUTS)
        if distance < 3 and frame != end:
            alpha = (3 - distance) * 14
            ImageDraw.Draw(canvas, "RGBA").rectangle((0, 0, *self.size), fill=(*MILK, alpha))
        return canvas


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", required=True, type=Path)
    parser.add_argument("--font-dir", type=Path, default=REPO / FONT)
    parser.add_argument("--out", type=Path, default=REPO / "release/promo")
    parser.add_argument("--format", choices=FORMATS, action="append")
    parser.add_argument("--previews", action="store_true")
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="underglow-trailer-") as workdir:
        score = Path(workdir) / "mix.wav"
        if not args.previews:
            make_mix(score, args.source, GAMEPLAY, CUTS, FPS, FRAMES)
        for name in args.format or FORMATS:
            trailer = Trailer(FORMATS[name], args.source, args.font_dir)
            if args.previews:
                for index in (20, 52, 116, 173, 194, 214, 249, 304, 371, 427, 512):
                    frame = trailer.frame(index)
                    frame.thumbnail((800, 800))
                    frame.save(args.out / f"{name}-{index}.jpg", quality=94)
                continue
            ratio = "9x16" if name == "tiktok" else "16x9"
            out = args.out / f"Underglow-v2-{name}-{ratio}.mp4"
            print(f"Rendering {out}", flush=True)
            render(trailer, out, score, duration=FRAMES / FPS)


if __name__ == "__main__":
    main()
