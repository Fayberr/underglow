#!/usr/bin/env python3
"""Render the two social edits from the Underglow artwork, screenshots and score."""

import argparse
from dataclasses import dataclass
from functools import lru_cache
import math
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

import numpy as np
from PIL import Image, ImageDraw, ImageFont, ImageOps

from soundtrack import DURATION, SHOT_BEATS, BEAT, SHOTS, write_score


HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
FPS = 30
SHOT_TIME = SHOT_BEATS * BEAT
FORMATS = {"tiktok": (1080, 1920), "x": (1920, 1080)}
WHITE = (247, 244, 255)
GREY = (199, 193, 214)
VIOLET = (190, 152, 255)
RESAMPLE = Image.Resampling.LANCZOS


@dataclass(frozen=True)
class Feature:
    screen: str
    title: tuple[str, str]
    description: str
    accent: tuple[int, int, int]
    detail: tuple[float, float, float, float]


FEATURES = (
    Feature("items", ("Swap your", "wheels."), "Choose a new look for your loadout.",
            (192, 154, 255), (0.084, 0.244, 0.69, 0.49)),
    Feature("boost", ("Redesign", "your boost."), "Pick the colors and preview the meter.",
            (113, 236, 213), (0.735, 0.106, 0.983, 0.49)),
    Feature("ball", ("Restyle", "the ball."), "Pick a look or import your own image.",
            (255, 201, 111), (0.733, 0.083, 0.969, 0.349)),
    Feature("presets", ("Save it.", "Share it."), "Pass your entire setup to a friend.",
            (231, 153, 249), (0.084, 0.19, 0.686, 0.465)),
)
assert len(FEATURES) + 2 == SHOTS


def clamp(value):
    return min(1.0, max(0.0, value))


def ramp(time, lead, length):
    p = clamp((time - lead) / length)
    return 1 - (1 - p) ** 3


def rgba(color, alpha):
    return (*color, round(alpha * 255))


def product_crop(image, box):
    return image.crop(tuple(round(v * d) for v, d in zip(box, (*image.size, *image.size))))


@lru_cache(maxsize=24)
def rounded_mask(size, radius):
    mask = Image.new("L", size)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, size[0] - 1, size[1] - 1), radius, 255)
    return mask


def soft_panel(canvas, photo, rect, accent, progress, detail=False):
    x, y, width, height = (round(value) for value in rect)
    if progress <= 0:
        return
    radius = 23 if detail else 25
    shadow_layer = Image.new("RGBA", (width + 20, height + 24))
    bounds = (10, 12, width + 9, height + 11)
    ImageDraw.Draw(shadow_layer).rounded_rectangle(bounds, radius, fill=(0, 0, 0, 170))
    canvas.paste(shadow_layer, (x - 3, y + 3), shadow_layer)

    photo = ImageOps.fit(photo, (width - 4, height - 4), method=RESAMPLE)
    panel = Image.new("RGBA", (width, height), (14, 11, 23, 255))
    panel.paste(photo, (2, 2), rounded_mask(photo.size, radius - 2))
    draw = ImageDraw.Draw(panel, "RGBA")
    draw.rounded_rectangle((0, 0, width - 1, height - 1), radius,
                           outline=rgba(accent, 0.62 if detail else 0.42), width=2)
    draw.line((radius + 4, 1, width * (0.52 if detail else 0.39), 1),
              fill=rgba(accent, 0.87), width=2)
    mask = rounded_mask(panel.size, radius)
    if progress < 1:
        mask = mask.point(lambda opacity: round(opacity * progress))
    canvas.paste(panel, (x, y), mask)


class Edit:
    def __init__(self, size, font_path):
        self.size = size
        self.width, self.height = size
        self.portrait = self.height > self.width
        self.font_path = font_path
        self.screens = {}
        self.details = {}
        for feature in FEATURES:
            file = REPO / f"site/src/img/{feature.screen}-2560.webp"
            with Image.open(file) as photo:
                self.screens[feature.screen] = photo.convert("RGB")
                self.details[feature.screen] = product_crop(photo, feature.detail).convert("RGB")
        with Image.open(REPO / "assets/underglow-logo-1024.png") as icon:
            icon = icon.convert("RGBA")
            self.logo = icon.crop(icon.getbbox())
        with Image.open(HERE / "hero.jpg") as hero:
            self.hero = hero.convert("RGB")
        self.backdrops = {
            accent: self.backdrop(accent)
            for accent in {VIOLET, *(feature.accent for feature in FEATURES)}
        }

    @lru_cache(maxsize=64)
    def font(self, size, weight):
        font = ImageFont.truetype(str(self.font_path), size)
        font.set_variation_by_axes([weight])
        return font

    @lru_cache(maxsize=100)
    def lettering(self, value, size, weight, color, tracking):
        font = self.font(size, weight)
        width = math.ceil(font.getlength(value) + max(0, len(value) - 1) * tracking)
        bbox = font.getbbox(value, anchor="lt")
        layer = Image.new("RGBA", (width + 5, bbox[3] + 8))
        draw = ImageDraw.Draw(layer)
        if tracking:
            cursor = 0.0
            for glyph in value:
                draw.text((cursor, 0), glyph, font=font, fill=color, anchor="lt")
                cursor += font.getlength(glyph) + tracking
        else:
            draw.text((0, 0), value, font=font, fill=color, anchor="lt")
        return layer

    def text(self, canvas, x, y, value, size, weight=500, color=WHITE,
             progress=1.0, center=False, tracking=0):
        if progress <= 0:
            return
        layer = self.lettering(value, size, weight, color, tracking)
        mask = layer.getchannel("A")
        if progress < 1:
            mask = mask.point(lambda opacity: round(opacity * progress))
        if center:
            x -= layer.width / 2
        canvas.paste(layer, (round(x), round(y + (1 - progress) * 28)), mask)

    def icon(self, canvas, x, y, size, progress):
        if progress <= 0:
            return
        logo = self.logo.resize((size, size), RESAMPLE)
        alpha = logo.getchannel("A")
        if progress < 1:
            alpha = alpha.point(lambda opacity: round(opacity * progress))
        canvas.paste(logo, (round(x), round(y)), alpha)

    def wordmark(self, canvas, x, y, progress):
        self.icon(canvas, x, y - 10, 49, progress)
        self.text(canvas, x + 64, y, "Underglow", 36, 750, progress=progress)

    def backdrop(self, accent):
        # Build the lighting and grain small before scaling it up to the frame size.
        width, height = self.width // 3, self.height // 3
        y, x = np.mgrid[0:height, 0:width].astype(np.float32)
        x /= width
        y /= height
        center_x = 0.50 if self.portrait else 0.76
        glow = np.exp(-((x - center_x) / 0.405) ** 2 - ((y - 0.59) / 0.34) ** 2)
        rim = np.exp(-((x - 0.94) / 0.51) ** 2 - ((y - 1.18) / 0.48) ** 2)
        noise = np.random.default_rng(132).normal(0, 0.95, (height, width))
        background = np.array([7.0, 6.0, 13.0]) + noise[..., None]
        background += glow[..., None] * np.array(accent) * 0.14
        background += rim[..., None] * np.array([13.0, 14.0, 38.0])
        return Image.fromarray(np.uint8(np.clip(background, 0, 255))).resize(self.size, RESAMPLE)

    def floor_lines(self, canvas, accent, time):
        draw = ImageDraw.Draw(canvas, "RGBA")
        center = (self.width * (0.50 if self.portrait else 0.73), self.height * 0.58)
        drift = min(25, time * 6)
        for radius, opacity in ((277, 12), (405, 20), (551, 29), (712, 17), (848, 9)):
            radius += drift
            x, y = center
            height = radius * (0.85 if self.portrait else 0.57)
            draw.ellipse((x - radius, y - height, x + radius, y + height),
                         outline=(*accent, opacity), width=1)

    @lru_cache(maxsize=1)
    def hero_feather(self):
        y, x = np.mgrid[0:self.height, 0:self.width].astype(np.float32)
        x /= self.width
        y /= self.height
        if self.portrait:
            luma = np.minimum(np.clip((y - 0.19) / 0.21, 0, 1),
                              np.clip((1.0 - y) / 0.16, 0, 1))
            luma *= 0.97
        else:
            luma = np.clip((x - 0.26) / 0.36, 0, 1)
            luma *= np.minimum(np.clip(y / 0.12, 0, 1), np.clip((1 - y) / 0.13, 0, 1))
        return Image.fromarray(np.uint8(luma * 255))

    def opening(self, time):
        canvas = self.backdrops[VIOLET].copy()
        size = (1480 + 29 * time) if self.portrait else (1305 + 32 * time)
        center_x, center_y = ((530, 946) if self.portrait else (1330, 499))
        hero = self.hero.resize((round(size), round(size)), RESAMPLE)
        photo = Image.new("RGB", self.size, (9, 6, 14))
        photo.paste(hero, (round(center_x - size / 2 - time * 5), round(center_y - size / 2)))
        canvas.paste(photo, (0, 0), self.hero_feather())
        x, y = ((82, 370) if self.portrait else (121, 352))
        self.wordmark(canvas, x + 3, y - 110, ramp(time, -0.07, 0.30))
        self.text(canvas, x, y, "Your car.", 144, 890, progress=ramp(time, -0.10, 0.38))
        self.text(canvas, x, y + 129, "Your look.", 144, 890, VIOLET, ramp(time, 0.13, 0.43))
        self.text(canvas, x + 6, y + 284, "Make Rocket League your own.", 44, 555, GREY,
                  ramp(time, 0.57, 0.45))
        return canvas

    def feature(self, feature, time):
        canvas = self.backdrops[feature.accent].copy()
        self.floor_lines(canvas, feature.accent, time)
        progress = ramp(time, -0.04, 0.60)
        detail_progress = ramp(time, 0.25, 0.62)
        drift = min(time, 3.75)
        if self.portrait:
            x, y = 82, 345
            rect = (72 - drift * 5, 741 + 62 * (1 - progress) - drift * 8,
                    895 + drift * 8, 531 + drift * 5)
            detail_width, detail_height = ((658, 268) if feature.screen in ("items", "presets")
                                           else (402, 375))
            detail_left = 876 - detail_width
            detail_top = 1140
            if feature.screen == "presets":
                detail_top += 14
            description_size = 39
            title_size = 117
            distance = 105
        else:
            x, y = 120, 372
            rect = (800 + 68 * (1 - progress) - drift * 8, 225 - drift * 3,
                    1019 + drift * 6, 615 + drift * 4)
            detail_width, detail_height = ((626, 245) if feature.screen in ("items", "presets")
                                           else (387, 350))
            detail_left = 1844 - detail_width
            detail_top = 682 if feature.screen in ("items", "presets") else 605
            description_size = 34
            title_size = 107
            distance = 98
        detail_rect = (detail_left + 44 * (1 - detail_progress) - drift * 4,
                       detail_top + 62 * (1 - detail_progress) - drift * 12,
                       detail_width + drift * 6, detail_height + drift * 4)
        soft_panel(canvas, self.screens[feature.screen], rect, feature.accent, progress)
        soft_panel(canvas, self.details[feature.screen], detail_rect, feature.accent,
                   detail_progress, detail=True)
        self.wordmark(canvas, x + 3, y - 96, ramp(time, -0.12, 0.36))
        self.text(canvas, x, y, feature.title[0], title_size, 875,
                  progress=ramp(time, -0.07, 0.42))
        self.text(canvas, x, y + distance, feature.title[1], title_size, 875,
                  feature.accent, ramp(time, 0.09, 0.44))
        self.text(canvas, x + 4, y + distance * 2 + 28, feature.description,
                  description_size, 530, GREY, ramp(time, 0.36, 0.42))
        return canvas

    def end_card(self, time):
        canvas = self.backdrops[VIOLET].copy()
        self.floor_lines(canvas, VIOLET, time)
        x = self.width / 2 - (43 if self.portrait else 0)
        y = 605 if self.portrait else 238
        size = 145 if self.portrait else 142
        progress = ramp(time, -0.06, 0.69)
        self.icon(canvas, x - size / 2, y + 40 * (1 - progress), size, progress)
        self.text(canvas, x, y + 183, "Underglow", 124 if self.portrait else 151, 880,
                  progress=ramp(time, 0.08, 0.63), center=True)
        self.text(canvas, x, y + (315 if self.portrait else 340), "Download free for Windows", 43, 560,
                  GREY, ramp(time, 0.22, 0.48), center=True)
        progress = ramp(time, 0.40, 0.58)
        if progress:
            label = "underglow.fayber.dev"
            top = y + (407 if self.portrait else 430)
            width = 628 if self.portrait else 604
            draw = ImageDraw.Draw(canvas, "RGBA")
            draw.rounded_rectangle((x - width / 2, top, x + width / 2, top + 92), radius=46,
                                   fill=rgba((17, 12, 29), progress * 0.90),
                                   outline=rgba(VIOLET, progress * 0.78), width=2)
            self.text(canvas, x, top + 25, label, 46, 660, VIOLET, progress, center=True)
        return canvas

    def frame(self, number):
        timeline = number / FPS
        shot = min(SHOTS - 1, int(timeline / SHOT_TIME))
        time = timeline - shot * SHOT_TIME
        if shot == 0:
            image = self.opening(time)
        elif shot == SHOTS - 1:
            image = self.end_card(time)
        else:
            image = self.feature(FEATURES[shot - 1], time)

        if shot and time < 0.15:
            intensity = round(44 * (1 - time / 0.15) ** 2)
            ImageDraw.Draw(image, "RGBA").rectangle((0, 0, *self.size),
                                                   fill=(*VIOLET, intensity))
        return image


def render(edit, output, score, duration=DURATION):
    width, height = edit.size
    command = [
        "ffmpeg", "-hide_banner", "-loglevel", "error", "-y",
        "-f", "rawvideo", "-pixel_format", "rgb24", "-video_size", f"{width}x{height}",
        "-framerate", str(FPS), "-i", "pipe:0", "-i", str(score),
        "-vf", "scale=out_color_matrix=bt709,format=yuv420p",
        "-c:v", "libx264", "-threads", "3", "-preset", "fast", "-crf", "17",
        "-maxrate", "7800k", "-bufsize", "12000k", "-profile:v", "high", "-level:v", "4.1",
        "-color_primaries", "bt709", "-color_trc", "bt709", "-colorspace", "bt709",
        "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart", str(output),
    ]
    staging = output.with_name(f".{output.stem}.rendering.mp4")
    command[-1] = str(staging)
    with subprocess.Popen(command, stdin=subprocess.PIPE) as encoder:
        try:
            with encoder.stdin as stream:
                for number in range(round(duration * FPS)):
                    stream.write(edit.frame(number).tobytes())
        except BrokenPipeError:
            pass
        if encoder.wait():
            staging.unlink(missing_ok=True)
            raise subprocess.CalledProcessError(encoder.returncode, command)
    staging.replace(output)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=REPO / "release/promo")
    parser.add_argument("--format", choices=FORMATS, action="append")
    parser.add_argument("--stills", action="store_true", help="Export review frames instead of MP4s.")
    parser.add_argument("--font", type=Path, default=REPO / (
        "node_modules/@fontsource-variable/archivo/files/archivo-latin-wght-normal.woff2"
    ))
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="underglow-promo-") as directory:
        score = Path(directory) / "score.wav"
        if not args.stills:
            write_score(score)
        for name in args.format or FORMATS:
            edit = Edit(FORMATS[name], args.font)
            if args.stills:
                for shot in range(SHOTS):
                    frame = edit.frame(round((shot * SHOT_TIME + 1.28) * FPS))
                    frame.thumbnail((800, 800))
                    frame.save(args.out / f"{name}-{shot + 1}.jpg", quality=91)
                continue
            ratio = "9x16" if name == "tiktok" else "16x9"
            output = args.out / f"Underglow-{name}-{ratio}.mp4"
            print(f"Rendering {output}", flush=True)
            render(edit, output, score)


if __name__ == "__main__":
    main()
