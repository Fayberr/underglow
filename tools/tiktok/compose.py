#!/usr/bin/env python3
"""Compose the Underglow TikTok promo, 1080 x 1920 at 60 fps, from the app captures.

Every frame is a pure function of time, so frames render in parallel and any
frame can be previewed on its own:

    python3 tools/tiktok/compose.py --stills 0.5,2.6,7.3 --out release/tiktok/stills
    python3 tools/tiktok/compose.py --out release/tiktok       # writes video.mp4 (no sound yet)
"""

import argparse
from functools import lru_cache
import json
import math
import multiprocessing as mp
from pathlib import Path
import subprocess
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont, ImageOps

sys.path.insert(0, str(Path(__file__).resolve().parent))
import timeline as tl  # noqa: E402
from timeline import BEAT, DUR, FPS, FRAMES, H, W  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FONT_FILE = ROOT / "node_modules/@fontsource-variable/archivo/files/archivo-latin-wdth-normal.woff2"
LOGO_FILE = ROOT / "assets/underglow-logo-1024.png"
WHITE = (244, 244, 248)
INK = (5, 5, 8)

# Geometry of the captured pieces on the 1080 x 1920 canvas.
GAUGE_CSS = 327
EDITOR_CSS = (100, 195, 880, 420)  # x, y, w, h in the app's pixels
COLORS_CSS = (100, 314, 440, 240)
DOCK_CSS = (487, 926, 626, 60)
RAIL_CSS = (10, 50, 76, 942)
SCALE = 3  # capture density


def lerp(a, b, u):
    return a + (b - a) * u


def lerp_rect(a, b, u):
    return tuple(lerp(x, y, u) for x, y in zip(a, b))


def mix(c1, c2, u):
    return tuple(lerp(a, b, u) for a, b in zip(c1, c2))


# ----------------------------------------------------------------------------------------------
# Type
# ----------------------------------------------------------------------------------------------

@lru_cache(maxsize=None)
def font(size, wght, wdth):
    f = ImageFont.truetype(str(FONT_FILE), size)
    f.set_variation_by_axes([wght, wdth])
    return f


@lru_cache(maxsize=1024)
def text_mask(txt, size, wght=800, wdth=100, track=0):
    """The text as a white-on-black mask, tightly cropped plus padding, so its middle is the glyphs' middle."""
    f = font(size, wght, wdth)
    pad = int(size * 0.5) + 12
    big = Image.new("L", (int(f.getlength(txt)) + len(txt) * track + 4 * pad, int(size * 2.2) + 2 * pad), 0)
    d = ImageDraw.Draw(big)
    if track:
        x = pad
        for ch in txt:
            d.text((x, pad), ch, font=f, fill=255)
            x += f.getlength(ch) + track
    else:
        d.text((pad, pad), txt, font=f, fill=255)
    l, t, r, b = big.getbbox()
    return big.crop((l - pad, t - pad, r + pad, b + pad))


@lru_cache(maxsize=1024)
def fit_size(txt, max_w, wght, wdth, max_size):
    probe = text_mask(txt, 200, wght, wdth)
    bb = probe.getbbox()
    glyph_w = (bb[2] - bb[0]) if bb else 200
    return max(12, min(max_size, int(200 * max_w / glyph_w)))


def lut(alpha):
    a = max(0.0, min(1.0, alpha))
    return [int(i * a) for i in range(256)]


def ic(color):
    return tuple(int(round(c)) for c in color) if isinstance(color, tuple) else color


def paste_mask(img, mask, cx, cy, color, alpha=1.0, scale=1.0):
    if alpha <= 0.003:
        return
    color = ic(color)
    if scale != 1.0:
        mask = mask.resize((max(1, int(mask.width * scale)), max(1, int(mask.height * scale))), Image.BICUBIC)
    if alpha < 1.0:
        mask = mask.point(lut(alpha))
    img.paste(color, (int(round(cx - mask.width / 2)), int(round(cy - mask.height / 2))), mask)


def paste_glow(img, mask, cx, cy, color, radius, strength=0.8, scale=1.0):
    if strength <= 0.003:
        return
    color = ic(color)
    if scale != 1.0:
        mask = mask.resize((max(1, int(mask.width * scale)), max(1, int(mask.height * scale))), Image.BICUBIC)
    pad = int(radius * scale * 3)
    mask = ImageOps.expand(mask, border=pad, fill=0)
    blurred = mask.filter(ImageFilter.GaussianBlur(radius * scale)).point(lut(strength))
    img.paste(color, (int(round(cx - mask.width / 2)), int(round(cy - mask.height / 2))), blurred)


@lru_cache(maxsize=64)
def rainbow(w, h, hue0):
    """A horizontal rainbow for gradient type; hue0 shifts it."""
    xs = (np.linspace(0, 1, w, dtype=np.float32) * 140 + hue0) % 360
    rgb = np.zeros((h, w, 3), np.uint8)
    for i, hh in enumerate(xs):
        rgb[:, i] = tl.hsv_rgb(float(hh), 0.62, 1.0)
    return Image.fromarray(rgb)


@lru_cache(maxsize=64)
def rr_mask(w, h, r):
    m = Image.new("L", (w * 4, h * 4), 0)
    ImageDraw.Draw(m).rounded_rectangle((0, 0, w * 4 - 1, h * 4 - 1), r * 4, fill=255)
    return m.resize((w, h), Image.LANCZOS)


# ----------------------------------------------------------------------------------------------
# App captures
# ----------------------------------------------------------------------------------------------

class Plates:
    def __init__(self, root):
        self.dir = Path(root) / "plates"
        self.index = json.loads((self.dir / "index.json").read_text())
        self.layout = json.loads((self.dir / "layout.json").read_text())
        self._raw = {}

    def raw(self, key):
        if key not in self._raw:
            if len(self._raw) > 40:
                self._raw.pop(next(iter(self._raw)))
            self._raw[key] = Image.open(self.dir / self.index[key]).convert("RGB")
        return self._raw[key]

    @lru_cache(maxsize=160)
    def gauge(self, key, size):
        im = self.raw(key).resize((size, size), Image.LANCZOS).convert("RGBA")
        im.putalpha(rr_mask(size, size, int(size * 52 / 981)))
        return im

    @lru_cache(maxsize=48)
    def view(self, key, rect, out_w):
        x, y, w, h = rect
        ex, ey = EDITOR_CSS[0], EDITOR_CSS[1]
        box = tuple(int(round(v * SCALE)) for v in (x - ex, y - ey, x - ex + w, y - ey + h))
        out_h = int(round(out_w * h / w))
        im = self.raw(key).crop(box).resize((out_w, out_h), Image.LANCZOS).convert("RGBA")
        im.putalpha(rr_mask(out_w, out_h, int(out_w * 0.022)))
        return im

    @lru_cache(maxsize=48)
    def strip(self, key, out_w, radius_css):
        im = self.raw(key)
        out_h = int(round(out_w * im.height / im.width))
        im = im.resize((out_w, out_h), Image.LANCZOS).convert("RGBA")
        im.putalpha(rr_mask(out_w, out_h, int(radius_css * out_w / (im.width / SCALE))))
        return im

    def rect(self, group, name):
        v = self.layout[group][name]
        return v


# ----------------------------------------------------------------------------------------------
# Background: ground light, halos and boost streaks
# ----------------------------------------------------------------------------------------------

SW, SH = W // 4, H // 4
_gy, _gx = np.mgrid[0:SH, 0:SW].astype(np.float32)
_gx *= 4
_gy *= 4
_rng = np.random.default_rng(11)
STREAKS = [
    (float(_rng.uniform(20, W - 20)), float(_rng.uniform(900, 2300)), float(_rng.uniform(160, 520)),
     float(_rng.uniform(2.0, 5.5)), float(_rng.uniform(0, 5000)), float(_rng.uniform(0.35, 1.0)))
    for _ in range(22)
]
_vy = np.linspace(0, 1, H, dtype=np.float32)[:, None]
BASE = (np.array([8, 8, 12], np.float32)[None, None, :] * (1 - _vy[..., None]) + np.array([4, 4, 7], np.float32)[None, None, :] * _vy[..., None]) / 255.0
_yy, _xx = np.mgrid[0:H, 0:W].astype(np.float32)
VIGNETTE = (1.0 - 0.34 * np.clip(((_xx - W / 2) / (W * 0.72)) ** 2 + ((_yy - H / 2) / (H * 0.72)) ** 2, 0, 1.4))[..., None].astype(np.float32)
NOISE = (np.random.default_rng(5).normal(0, 1.1, (H, W, 1)) / 255.0).astype(np.float32)
del _yy, _xx


def glow_small(buf, cx, cy, rx, ry, color, amount):
    if amount <= 0.001:
        return
    d = ((_gx - cx) / rx) ** 2 + ((_gy - cy) / ry) ** 2
    f = np.exp(-d * 1.9) * amount
    for c in range(3):
        buf[..., c] += f * (color[c] / 255.0)


def up_float(buf, w, h):
    out = np.empty((h, w, 3), np.float32)
    for c in range(3):
        out[..., c] = np.asarray(Image.fromarray(np.ascontiguousarray(buf[..., c]), mode="F").resize((w, h), Image.BICUBIC))
    return out


def streak_layer(t, color, amount, speed_mul):
    if amount <= 0.003:
        return None
    hw, hh = W // 2, H // 2
    buf = np.zeros((hh, hw, 3), np.float32)
    col = np.array(color, np.float32) / 255.0
    for x, speed, length, width, phase, depth in STREAKS:
        total = H + 2 * length
        head = H + length - ((t * speed * speed_mul + phase) % total)  # moves up the screen
        y0, y1 = int(max(0, head) / 2), int(min(H, head + length) / 2)
        if y1 <= y0:
            continue
        ys = np.arange(y0, y1, dtype=np.float32) * 2
        ramp = np.clip(1 - (ys - head) / length, 0, 1) ** 1.6  # bright at the head, fading behind
        x0, x1 = int((x - width) / 2), int((x + width) / 2) + 1
        buf[y0:y1, max(0, x0):min(hw, x1), :] += (ramp[:, None, None] * col[None, None, :] * (amount * depth))
    return up_float(buf, W, H)


def pulse(t, start=tl.T_CYCLE):
    """Decays from 1 to 0 over each beat after the drop."""
    if t < start:
        return 0.0
    ph = ((t - start) % BEAT) / BEAT
    return math.exp(-ph * 5.0)


def accent_smooth(t):
    now = tl.accent_at(t)
    # Colours change on the beat; blend over a few frames so they read as light and not as a sticker.
    prev = tl.accent_at(max(0.0, t - 0.09))
    return mix(prev, now, 0.7 if prev != now else 1.0)


def background(t, accent, halo, streak_amount, ground=1.0):
    p = pulse(t) if t >= tl.T_CYCLE else 0.0
    small = np.zeros((SH, SW, 3), np.float32)
    glow_small(small, W / 2, H * 0.80, 760, 430, accent, ground * (0.34 + 0.30 * p))
    if halo:
        hx, hy, hr = halo
        glow_small(small, hx, hy, hr, hr, accent, 0.19 + 0.12 * p)
    glow_small(small, W / 2, -60, 900, 380, accent, 0.07)
    arr = BASE + up_float(small, W, H)
    st = streak_layer(t, accent, streak_amount, 1.0 + 0.8 * p)
    if st is not None:
        arr = arr + st
    return arr


# ----------------------------------------------------------------------------------------------
# Cursor
# ----------------------------------------------------------------------------------------------

@lru_cache(maxsize=1)
def cursor_sprite():
    s = 4
    size = 96 * s
    pts = [(10, 6), (10, 78), (30, 60), (44, 88), (58, 82), (44, 54), (72, 54)]
    pts = [(x * s, y * s) for x, y in pts]
    shadow = Image.new("L", (size, size), 0)
    ImageDraw.Draw(shadow).polygon([(x + 5 * s, y + 7 * s) for x, y in pts], fill=140)
    shadow = shadow.filter(ImageFilter.GaussianBlur(5 * s))
    body = Image.new("L", (size, size), 0)
    ImageDraw.Draw(body).polygon(pts, fill=255)
    outline = body.filter(ImageFilter.MaxFilter(2 * s + 1))
    base = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    base.paste((0, 0, 0), (0, 0), shadow)
    base.paste((12, 12, 16), (0, 0), outline)
    base.paste((250, 250, 252), (0, 0), body)
    return base.resize((size // s, size // s), Image.LANCZOS)


def cursor_pos(wps, t):
    """Positions between waypoints (t, x, y) with eased moves and a little arc."""
    if t <= wps[0][0]:
        return wps[0][1], wps[0][2]
    for (t0, x0, y0), (t1, x1, y1) in zip(wps, wps[1:]):
        if t0 <= t <= t1:
            u = tl.ease_in_out((t - t0) / (t1 - t0))
            arc = math.sin(math.pi * u) * 0.06
            dx, dy = x1 - x0, y1 - y0
            return x0 + dx * u - dy * arc, y0 + dy * u + dx * arc
    return wps[-1][1], wps[-1][2]


def draw_cursor(img, t, wps, clicks, color):
    color = ic(color)
    x, y = cursor_pos(wps, t)
    dip = 1.0
    for tc in clicks:
        if tc - 0.06 <= t <= tc + 0.14:
            dip = 0.84 if abs(t - tc) < 0.05 else 0.92
        age = t - tc
        if 0 <= age < 0.38:
            u = age / 0.38
            r = 14 + 96 * tl.ease_out(u)
            layer = Image.new("RGBA", img.size, (0, 0, 0, 0))
            ImageDraw.Draw(layer).ellipse((x - r, y - r, x + r, y + r), outline=color + (int(210 * (1 - u)),), width=max(2, int(7 * (1 - u))))
            img.paste(layer, (0, 0), layer)
    spr = cursor_sprite()
    if dip != 1.0:
        spr = spr.resize((int(spr.width * dip), int(spr.height * dip)), Image.LANCZOS)
    img.paste(spr, (int(x - 10 * dip), int(y - 6 * dip)), spr)


# ----------------------------------------------------------------------------------------------
# Scenes
# ----------------------------------------------------------------------------------------------

class Promo:
    def __init__(self, root):
        self.plates = Plates(root)
        logo = Image.open(LOGO_FILE).convert("RGBA")
        self.logo = logo.crop(logo.getbbox())
        L = self.plates.layout
        # Editor plate placement for the first scenes.
        self.ed_w = 940
        self.ed_x = (W - self.ed_w) // 2
        self.ed_y = 1235
        k = self.ed_w / EDITOR_CSS[2]
        self.chip_targets = {}
        for name, (x, y, w, h) in L["chips"].items():
            self.chip_targets[name] = (self.ed_x + (x + w / 2 - EDITOR_CSS[0]) * k, self.ed_y + (y + h / 2 - EDITOR_CSS[1]) * k)
        self.dock_w = 980
        self.dock_x = (W - self.dock_w) // 2
        self.dock_y = 1170
        kd = self.dock_w / DOCK_CSS[2]
        bx, by, bw, bh = L["dock"]["Restore originals"]
        self.restore_target = (self.dock_x + (bx + bw * 0.5 - DOCK_CSS[0]) * kd, self.dock_y + (by + bh * 0.5 - DOCK_CSS[1]) * kd)
        chip_clicks = [self.chip_targets[n] for _, n in tl.CYCLE]
        wps = [(1.30, 1190, 1640)]
        for (st, _), (cx, cy) in zip(tl.CYCLE, chip_clicks):
            wps.append((st - 0.02, cx, cy))
            wps.append((st + 0.16, cx, cy))
        wps.append((3.92, 700, 1540))
        wps.append((4.30, 1220, 1700))
        self.cursor_a = [(a, b, c) for a, b, c in wps]
        rx, ry = self.restore_target
        self.cursor_b = [(8.55, 1230, 1520), (9.95, rx, ry), (10.35, rx, ry), (10.9, 1230, 1380)]

    # -- helpers --------------------------------------------------------------------------------

    def flashes(self, t):
        """Short exposure flashes on the big beats."""
        total = 0.0
        for te, s in ((1.0, 0.10), (2.0, 0.12), (6.0, 0.10), (10.0, 0.16), (11.0, 0.26)):
            if t >= te:
                total += s * math.exp(-(t - te) / 0.07)
        return total

    def slam(self, t, t0, dur=0.16, big=1.3):
        """Scale and opacity for type that lands on a beat."""
        if t < t0:
            return 0.0, 1.0
        u = (t - t0) / dur
        return 1.0, lerp(big, 1.0, tl.ease_out(u)) if u < 1 else 1.0

    def chroma(self, img, mask, cx, cy, t, t0, scale):
        age = t - t0
        if 0 <= age < 0.09:
            off = int(10 * (1 - age / 0.09))
            paste_mask(img, mask, cx - off, cy, (60, 220, 255), 0.55, scale)
            paste_mask(img, mask, cx + off, cy, (255, 60, 120), 0.55, scale)

    def headline(self, img, lines, t, y0, step, max_w, max_size, wght=900, wdth=92, accent=None, rainbow_last=False, hue=0):
        for i, txt in enumerate(lines):
            size = fit_size(txt, max_w, wght, wdth, max_size)
            m = text_mask(txt, size, wght, wdth)
            cy = y0 + i * step
            if rainbow_last and i == len(lines) - 1:
                bb = m
                paste_glow(img, m, W / 2, cy, accent, 26, 0.5)
                paste_mask(img, m, W / 2, cy, rainbow(m.width, m.height, int(hue)))
            else:
                paste_mask(img, m, W / 2, cy, WHITE)

    # -- scene drawing --------------------------------------------------------------------------

    def gauge_geom(self, t):
        """(size, centre x, centre y, pop scale) of the gauge card over time."""
        if t < tl.T_PRE:
            size, cy = 780, 1215
        else:
            u = tl.spring((t - tl.T_PRE) / 0.55)
            size, cy = lerp(780, 590, u), lerp(1215, 925, u)
        pop = 1.0
        for te in [1.0] + [s for s, _ in tl.CYCLE]:
            if te <= t < te + 0.25:
                pop += 0.045 * math.exp(-(t - te) / 0.06)
        return size * pop, W / 2, cy

    def draw_gauge(self, img, t, accent):
        if t >= tl.T_WORDS - 0.01:
            return None
        key = tl.plate_keys(t)[0]
        size, cx, cy = self.gauge_geom(t)
        s = int(round(size / 2)) * 2
        card = self.plates.gauge(key, s)
        # Light under the card, like underglow on a floor.
        glow = Image.new("L", (s + 200, s + 200), 0)
        ImageDraw.Draw(glow).rounded_rectangle((100, 140, 100 + s, 100 + s), int(s * 0.06), fill=255)
        paste_glow(img, glow, cx, cy + 30, accent, 70, 0.34 + 0.22 * pulse(t))
        img.paste(card, (int(cx - s / 2), int(cy - s / 2)), card)
        return (cx, cy, s)

    def draw_editor(self, img, t):
        if not (tl.T_PRE <= t < tl.T_WORDS):
            return
        key = tl.plate_keys(t)[1]
        rise = tl.ease_out((t - tl.T_PRE) / 0.4)
        if t >= tl.T_WORDS - 0.16:
            rise *= tl.clamp01((tl.T_WORDS - t) / 0.16)
        zoom = tl.ease_in_out((t - tl.T_SWEEP) / 0.4)
        rect = lerp_rect(EDITOR_CSS, COLORS_CSS, zoom)
        # Output width stays 940, the crop tightens: it reads as the camera pushing in on the colours.
        out_w = int(round(lerp(self.ed_w, 760, zoom) / 2)) * 2
        view = self.plates.view(key, tuple(round(v, 1) for v in rect), out_w)
        y = int(self.ed_y + (1 - rise) * 520)
        img.paste(view, ((W - out_w) // 2, y), view)

    def draw_hook_text(self, img, t, accent):
        if t >= tl.T_CYCLE:
            return
        fade = 1.0 if t < tl.T_PRE else tl.clamp01(1 - (t - tl.T_PRE) / 0.14)
        lift = 0 if t < tl.T_PRE else -190 * tl.ease_in_out((t - tl.T_PRE) / 0.28)
        tag = text_mask("ROCKET LEAGUE", 40, 700, 125, track=14)
        paste_mask(img, tag, W / 2, 150 + lift, (190, 190, 200), 0.85 * fade)
        lines = ["YOUR BOOST", "METER IN", "ANY COLOR"]
        for i, txt in enumerate(lines):
            size = fit_size(txt, 930, 900, 92, 156)
            m = text_mask(txt, size, 900, 92)
            cy = 300 + i * 175 + lift
            sc = 1.0 + 0.012 * math.sin(t * 2.2)
            if i == 2:
                paste_glow(img, m, W / 2, cy, accent, 30, 0.55 * fade, sc)
                g = rainbow(m.width, m.height, int(t * 150) % 360)
                if fade < 1.0:
                    mm = m.point(lut(fade))
                else:
                    mm = m
                if sc != 1.0:
                    mm = mm.resize((int(mm.width * sc), int(mm.height * sc)), Image.BICUBIC)
                    g = g.resize(mm.size)
                img.paste(g, (int(W / 2 - mm.width / 2), int(cy - mm.height / 2)), mm)
            else:
                paste_mask(img, m, W / 2, cy, WHITE, fade, sc)

    def draw_cycle_caption(self, img, t, accent):
        if not (tl.T_CYCLE <= t < tl.T_WORDS):
            return
        if t < tl.T_SWEEP:
            name = "Cyber Mint"
            t0 = tl.T_CYCLE
            for st, n in tl.CYCLE:
                if t >= st:
                    name, t0 = n, st
            words = name.upper().split()
            vis, sc = self.slam(t, t0)
            for i, wd in enumerate(words):
                size = fit_size(wd, 900, 900, 96, 196)
                m = text_mask(wd, size, 900, 96)
                cy = 300 + i * 200
                self.chroma(img, m, W / 2, cy, t, t0, sc)
                paste_glow(img, m, W / 2, cy, accent, 36, 0.55 * vis, sc)
                paste_mask(img, m, W / 2, cy, WHITE, vis, sc)
        else:
            st0 = tl.T_SWEEP
            vis, sc = self.slam(t, st0)
            hue = tl.boost_state(t)["hue"] or 0
            col = tl.hsv_rgb(hue, 0.7, 1.0)
            for i, wd in enumerate(["SET EVERY", "COLOR."]):
                size = fit_size(wd, 900, 900, 96, 196)
                m = text_mask(wd, size, 900, 96)
                cy = 300 + i * 200
                self.chroma(img, m, W / 2, cy, t, st0, sc)
                if i == 1:
                    paste_glow(img, m, W / 2, cy, col, 40, 0.7 * vis, sc)
                    g = rainbow(m.width, m.height, int((hue + 200) % 360))
                    mm = m.resize((int(m.width * sc), int(m.height * sc)), Image.BICUBIC) if sc != 1 else m
                    g = g.resize(mm.size) if sc != 1 else g
                    img.paste(g, (int(W / 2 - mm.width / 2), int(cy - mm.height / 2)), mm)
                else:
                    paste_glow(img, m, W / 2, cy, col, 30, 0.35 * vis, sc)
                    paste_mask(img, m, W / 2, cy, WHITE, vis, sc)

    def draw_words(self, img, t, accent):
        if not (tl.T_WORDS <= t < tl.T_RESTORE):
            return
        n = min(len(tl.WORDS) - 1, int((t - tl.T_WORDS) / tl.WORD_STEP))
        t0 = tl.T_WORDS + n * tl.WORD_STEP
        key = tl.plate_keys(t)[2]
        rail = self.plates.strip(key, 112, 22)
        rx, ry = 52, int(H / 2 - rail.height / 2 - 20)
        # Light behind the rail.
        rm = Image.new("L", (rail.width + 160, rail.height + 160), 0)
        ImageDraw.Draw(rm).rounded_rectangle((80, 80, 80 + rail.width, 80 + rail.height), 30, fill=255)
        paste_glow(img, rm, rx + rail.width / 2, ry + rail.height / 2 + 10, accent, 46, 0.42)
        img.paste(rail, (rx, ry), rail)
        # The word ticker: older words rise and fade.
        cx = 585
        for back in range(3, -1, -1):
            j = n - back
            if j < 0:
                continue
            word = tl.WORDS[j][0]
            tj = tl.T_WORDS + j * tl.WORD_STEP
            size = fit_size(word, 700, 900, 112, 236)
            m = text_mask(word, size, 900, 112)
            if back == 0:
                vis, sc = self.slam(t, tj, 0.14, 1.28)
                cy = 980
                self.chroma(img, m, cx, cy, t, tj, sc)
                paste_glow(img, m, cx, cy, accent, 40, 0.8 * vis, sc)
                paste_mask(img, m, cx, cy, WHITE, vis, sc)
            else:
                u = tl.ease_out((t - tl.T_WORDS - (j + back) * tl.WORD_STEP + tl.WORD_STEP) / 0.18)
                cy = 980 - 230 * (back - 1 + u)
                sc = 0.62
                paste_mask(img, m, cx, cy, mix(WHITE, accent, 0.55), 0.46 / back, sc)
        tag = text_mask("CUSTOMIZE", 40, 700, 125, track=16)
        paste_mask(img, tag, cx, 1190, accent, 0.95)
        bar = Image.new("L", (560, 20), 0)
        ImageDraw.Draw(bar).rounded_rectangle((0, 6, 559, 13), 4, fill=255)
        paste_glow(img, bar, cx, 1250, accent, 16, 0.9)
        paste_mask(img, bar, cx, 1250, mix(accent, WHITE, 0.55))

    def draw_restore(self, img, t, accent):
        if not (tl.T_RESTORE <= t < tl.T_END):
            return
        lines = [txt for st, txt in tl.RESTORE_LINES]
        y0 = 360
        steps = [y0, y0 + 150, y0 + 300, y0 + 500]
        sizes = [112, 112, 112, 280]
        for i, (st, txt) in enumerate(tl.RESTORE_LINES):
            if t < st:
                continue
            vis, sc = self.slam(t, st, 0.16, 1.25 if i < 3 else 1.55)
            last = i == 3
            size = fit_size(txt, 900, 900, 96 if not last else 112, sizes[i])
            m = text_mask(txt, size, 900, 96 if not last else 112)
            cy = steps[i]
            self.chroma(img, m, W / 2, cy, t, st, sc)
            col = mix(accent, WHITE, 0.35) if last else WHITE
            if last:
                paste_glow(img, m, W / 2, cy, accent, 50, 0.85 * vis, sc)
            paste_mask(img, m, W / 2, cy, col, vis, sc)
        # The dock from the app.
        rise = tl.ease_out((t - tl.T_RESTORE) / 0.35)
        key = tl.plate_keys(t)[3]
        dock = self.plates.strip(key, self.dock_w, 17)
        y = int(self.dock_y + (1 - rise) * 260)
        dm = Image.new("L", (dock.width + 240, dock.height + 240), 0)
        ImageDraw.Draw(dm).rounded_rectangle((120, 120, 120 + dock.width, 120 + dock.height), 34, fill=255)
        paste_glow(img, dm, W / 2, y + dock.height / 2 + 14, accent, 60, 0.55 + 0.3 * math.exp(-max(0, t - tl.RESTORE_CLICK) / 0.25) * (t >= tl.RESTORE_CLICK))
        img.paste(dock, (self.dock_x, y), dock)
        if rise < 1.0:
            pass

    def draw_end(self, img, t, accent):
        if t < tl.T_END:
            return
        u = t - tl.T_END
        # Logo
        lw = int(460 * lerp(0.55, 1.0, tl.spring(u / 0.55)))
        logo = self.logo.resize((lw, lw), Image.LANCZOS)
        lx, ly = W // 2, 720
        # The logo's own blue, magenta and orange come out from under it, wide and low like car underglow.
        small = np.zeros((SH, SW, 3), np.float32)
        breathe = 0.5 + 0.5 * math.sin(u * 2.4)
        bloom = tl.ease_out(u / 0.7)
        for fx, col in ((0.22, (70, 110, 255)), (0.5, (225, 60, 165)), (0.78, (255, 140, 60))):
            glow_small(small, W * fx, 985, 330, 120, col, bloom * (0.85 + 0.15 * breathe))
        glow_small(small, W / 2, 985, 780, 210, (200, 90, 200), bloom * 0.20)
        add = up_float(small, W, H)
        base = np.asarray(img, dtype=np.float32) / 255.0 + add
        img.paste(Image.fromarray((np.clip(base, 0, 1) * 255).astype(np.uint8)))
        img.paste(logo, (lx - lw // 2, ly - lw // 2), logo)
        # Wordmark
        wm = text_mask("Underglow", fit_size("Underglow", 800, 800, 125, 150), 800, 125)
        a = tl.ease_out((u - 0.35) / 0.4)
        if a > 0:
            reveal = wm.crop((0, 0, wm.width, max(1, int(wm.height * a))))
            paste_mask(img, wm, W / 2, 1125 + (1 - a) * 40, WHITE, a)
        tg = text_mask("Customize Rocket League", 50, 600, 100)
        paste_mask(img, tg, W / 2, 1245, (200, 200, 210), tl.ease_out((u - 0.9) / 0.4))
        # Call to action
        pa = tl.spring((u - 1.4) / 0.4)
        if pa > 0.01:
            pw, ph = int(600 * pa), int(112 * pa)
            if pw > 20 and ph > 10:
                pill = Image.new("RGBA", (pw, ph), (0, 0, 0, 0))
                pill.paste((244, 244, 248, 255), (0, 0), rr_mask(pw, ph, ph // 2))
                img.paste(pill, (W // 2 - pw // 2, 1385 - ph // 2), pill)
                txt = text_mask("Free for Windows", 46, 800, 112)
                paste_mask(img, txt, W / 2, 1385, (12, 12, 16), tl.clamp01((pa - 0.4) / 0.6), pa)
        ua = tl.ease_out((u - 1.9) / 0.4)
        url = text_mask("underglow.fayber.dev", 54, 700, 108)
        paste_mask(img, url, W / 2, 1520, WHITE, ua)

    # -- frame ----------------------------------------------------------------------------------

    def frame(self, i):
        t = i / FPS
        accent = accent_smooth(t)
        # Ground light and halos
        if t < tl.T_WORDS:
            _, cx, cy = self.gauge_geom(t)
            halo = (cx, cy, 520)
        else:
            halo = None
        streak_amt = 0.0 if t < tl.T_CYCLE else (0.42 if t < tl.T_RESTORE else (0.28 if t < tl.T_END else 0.16))
        if t >= tl.T_END:
            accent = (225, 90, 170)
            halo = (W / 2, 700, 540)
        arr = background(t, accent, halo, streak_amt, 1.0 if t < tl.T_END else 0.5)
        img = Image.fromarray((np.clip(arr, 0, 1) * 255).astype(np.uint8))

        self.draw_hook_text(img, t, accent)
        self.draw_gauge(img, t, accent)
        self.draw_editor(img, t)
        self.draw_cycle_caption(img, t, accent)
        self.draw_words(img, t, accent)
        self.draw_restore(img, t, accent)
        self.draw_end(img, t, accent)

        # Cursor
        if 1.3 <= t < 4.4:
            draw_cursor(img, t, self.cursor_a, [s for s, _ in tl.CYCLE], accent)
        if tl.T_RESTORE + 0.05 <= t < 11.0:
            draw_cursor(img, t, self.cursor_b, [tl.RESTORE_CLICK], accent)

        out = np.asarray(img, dtype=np.float32) / 255.0
        out = out * VIGNETTE + NOISE
        fl = self.flashes(t)
        if fl:
            out = out + fl * 0.8
        # Fade in from black on the very first frames and out at the end.
        fade = 1.0 if t < DUR - 0.35 else max(0.0, (DUR - t) / 0.35)
        out = out * fade
        return (np.clip(out, 0, 1) * 255 + 0.5).astype(np.uint8)


# ----------------------------------------------------------------------------------------------
# Rendering
# ----------------------------------------------------------------------------------------------

def encode_cmd(path):
    return [
        "ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W}x{H}", "-r", str(FPS), "-i", "-",
        "-vf", "scale=in_range=full:out_range=tv:out_color_matrix=bt709,format=yuv420p",
        "-c:v", "libx264", "-preset", "medium", "-crf", "16", "-profile:v", "high", "-level", "4.2",
        "-g", str(FPS), "-keyint_min", str(FPS), "-sc_threshold", "0", "-threads", "2",
        "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv",
        str(path),
    ]


def render_chunk(args):
    root, start, end, path = args
    promo = Promo(root)
    proc = subprocess.Popen(encode_cmd(path), stdin=subprocess.PIPE)
    for i in range(start, end):
        proc.stdin.write(promo.frame(i).tobytes())
    proc.stdin.close()
    if proc.wait() != 0:
        raise RuntimeError(f"ffmpeg failed for frames {start}-{end}")
    return start


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default="release/tiktok")
    ap.add_argument("--out", default=None)
    ap.add_argument("--stills", help="comma separated times in seconds")
    ap.add_argument("--workers", type=int, default=4)
    a = ap.parse_args()
    root = Path(a.root)
    if a.stills:
        out = Path(a.out or root / "stills")
        out.mkdir(parents=True, exist_ok=True)
        promo = Promo(root)
        for s in a.stills.split(","):
            t = float(s)
            Image.fromarray(promo.frame(int(round(t * FPS)))).save(out / f"t{t:05.2f}.png")
            print("wrote", out / f"t{t:05.2f}.png", flush=True)
        return
    out = Path(a.out or root)
    chunks = out / "chunks"
    chunks.mkdir(parents=True, exist_ok=True)
    per = FPS * 1  # one second per chunk, so every chunk starts on a keyframe
    jobs = [(str(root), s, min(FRAMES, s + per), chunks / f"c{s // per:02d}.mp4") for s in range(0, FRAMES, per)]
    with mp.get_context("spawn").Pool(a.workers) as pool:
        for s in pool.imap_unordered(render_chunk, jobs):
            print("chunk", s // per, "done", flush=True)
    listing = chunks / "list.txt"
    listing.write_text("".join(f"file '{j[3].name}'\n" for j in jobs))
    subprocess.check_call(["ffmpeg", "-v", "error", "-y", "-f", "concat", "-safe", "0", "-i", str(listing), "-c", "copy", str(out / "video.mp4")])
    print("wrote", out / "video.mp4")


if __name__ == "__main__":
    main()
