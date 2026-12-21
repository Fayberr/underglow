"""Shared timeline for the Underglow TikTok promo.

Everything the video does is a pure function of the time `t` in seconds, so the
capture step, the compositor and the sound design all read the same cues.
Tempo is 120 BPM: one beat is 0.5 s and one bar is 2 s.
"""

import colorsys
import math

W, H = 1080, 1920
FPS = 60
DUR = 15.0
FRAMES = int(round(DUR * FPS))
BPM = 120
BEAT = 60.0 / BPM

# Scene boundaries, all on beats.
T_HOOK = 0.0
T_PRE = 1.72  # the layout starts to open up just before the drop
T_CYCLE = 2.0
T_SWEEP = 4.0
T_WORDS = 6.0
T_RESTORE = 8.5
T_END = 11.0

# Boost meter presets that ship in the app's editor, with the brightest colour of each
# (used for the glow around the video). Names match the chips in the UI exactly.
ACCENTS = {
    "Cyber Mint": (70, 240, 190),
    "Solar Gold": (255, 178, 52),
    "Crimson Pulse": (255, 62, 96),
    "Glacier Frost": (96, 204, 252),
    "Violet Synth": (176, 108, 252),
}

CYCLE = [(2.0, "Solar Gold"), (2.5, "Crimson Pulse"), (3.0, "Glacier Frost"), (3.5, "Violet Synth")]

# The words in the kinetic burst. Each one names a real section of the app's navigation rail.
WORDS = [
    ("CARS", "Items"), ("WHEELS", "Items"), ("DECALS", "Decals"), ("BALL", "Ball"),
    ("BOOST", "Boost"), ("SKIES", "Skies"), ("SOUNDS", "Sounds"), ("MAPS", "Maps"),
    ("PLUGINS", "Plugins"), ("PRESETS", "Presets"),
]
WORD_STEP = 0.25

# The last words before the end card.
RESTORE_LINES = [(8.5, "ONE CLICK"), (9.0, "PUTS EVERY"), (9.5, "ORIGINAL FILE"), (10.0, "BACK.")]
RESTORE_CLICK = 10.0

SWEEP_END = 5.6
SWEEP_FROM, SWEEP_TO = 270.0, 690.0  # degrees, ends on a hot pink at 330


def clamp01(x):
    return 0.0 if x < 0 else 1.0 if x > 1 else x


def ease_out(u):
    u = clamp01(u)
    return 1 - (1 - u) ** 3


def ease_in_out(u):
    u = clamp01(u)
    return 3 * u * u - 2 * u * u * u


def spring(u):
    """0 to 1 with a small overshoot."""
    u = clamp01(u)
    if u >= 1:
        return 1.0
    return 1 - math.exp(-7.5 * u) * math.cos(11 * u)


def hsv_rgb(h, s, v):
    r, g, b = colorsys.hsv_to_rgb((h % 360) / 360.0, s, v)
    return int(round(r * 255)), int(round(g * 255)), int(round(b * 255))


def hue_colors(h):
    """The five colours the editor holds, for one hue. Order: fill start, fill end, full boost, ring, background."""
    return [
        hsv_rgb(h, 0.85, 0.93), hsv_rgb(h + 28, 0.38, 1.0), hsv_rgb(h + 28, 0.38, 1.0),
        hsv_rgb(h, 0.72, 0.52), hsv_rgb(h, 0.6, 0.07),
    ]


def hex_of(rgb):
    return "#%02x%02x%02x" % tuple(rgb)


def boost_state(t):
    """Which preset, which colour sweep step and which boost amount the gauge shows."""
    v = 100
    preset = "Cyber Mint"
    hue = None
    if t < T_CYCLE:
        if 0.2 <= t < 1.0:
            v = int(round(100 * (1 - ease_in_out((t - 0.2) / 0.8))))
        return {"preset": preset, "hue": None, "v": v}
    if t < T_SWEEP:
        t0 = 2.0
        for st, name in CYCLE:
            if t >= st:
                preset, t0 = name, st
        v = int(round(100 - 38 * ease_out((t - t0) / 0.5)))
        return {"preset": preset, "hue": None, "v": v}
    preset = "Violet Synth"
    if t < T_WORDS:
        tq = math.floor(t * 30) / 30.0  # colours step at 30 Hz, it reads as smooth
        u = clamp01((tq - T_SWEEP) / (SWEEP_END - T_SWEEP))
        hue = int(round((SWEEP_FROM + (SWEEP_TO - SWEEP_FROM) * ease_in_out(u)) % 360))
        breathe = 0.5 + 0.5 * math.sin((t - T_SWEEP) * 2 * math.pi / BEAT)
        v = int(round(88 + 12 * breathe)) if t < SWEEP_END else 100
        return {"preset": preset, "hue": hue, "v": v}
    return {"preset": preset, "hue": 330, "v": 100}


def accent_at(t):
    """The colour the light around the video has at time t."""
    if t < T_SWEEP:
        return ACCENTS[boost_state(t)["preset"]]
    if t < T_WORDS:
        return hsv_rgb(boost_state(t)["hue"], 0.62, 1.0)
    if t < T_RESTORE:
        n = min(len(WORDS) - 1, int((t - T_WORDS) / WORD_STEP))
        return list(ACCENTS.values())[n % len(ACCENTS)]
    return (255, 120, 170)


def rail_state(t):
    if t < T_WORDS or t >= T_RESTORE:
        return None
    n = min(len(WORDS) - 1, int((t - T_WORDS) / WORD_STEP))
    return WORDS[n][1]


def dock_state(t):
    if t < T_RESTORE or t >= T_END:
        return None
    if t >= RESTORE_CLICK:
        return "press" if t < RESTORE_CLICK + 0.18 else "hover"
    return "hover" if t >= RESTORE_CLICK - 0.35 else "idle"


def plate_keys(t):
    """The captures a frame at time t needs: (gauge key, editor key, rail key, dock key). None when unused."""
    st = boost_state(t)
    gauge = editor = rail = dock = None
    if t < T_WORDS:
        gauge = f"g|{st['preset']}|{st['hue']}|{st['v']}"
    if T_PRE <= t < T_WORDS:
        editor = f"e|{st['preset']}|{st['hue']}"
    r = rail_state(t)
    if r:
        rail = f"r|{r}"
    d = dock_state(t)
    if d:
        dock = f"d|{d}"
    return gauge, editor, rail, dock


def all_plate_keys():
    seen = set()
    for i in range(FRAMES):
        for k in plate_keys(i / FPS):
            if k:
                seen.add(k)
    return sorted(seen)


# Sound cues, shared with sound.py. (time, kind, argument)
def sound_events():
    ev = []
    ev.append((0.0, "hook_hit", None))
    ev.append((0.2, "drain", 0.8))
    ev.append((1.0, "pickup", 0))
    ev.append((0.0, "riser", 2.0))
    for k, (st, name) in enumerate(CYCLE):
        ev.append((st, "preset", k))
        ev.append((st, "pickup", k + 1))
    ev.append((1.6, "cursor_in", None))
    for k in range(4):
        ev.append((T_SWEEP + k * BEAT, "sweep_hit", k))
    ev.append((T_SWEEP, "sweep", SWEEP_END - T_SWEEP))
    for n, (w, _) in enumerate(WORDS):
        ev.append((T_WORDS + n * WORD_STEP, "word", n))
    for k, (st, _) in enumerate(RESTORE_LINES):
        ev.append((st, "line", k))
    ev.append((RESTORE_CLICK, "restore_click", None))
    ev.append((T_END, "logo_drop", None))
    ev.append((T_END + 0.5, "shimmer", None))
    return sorted(ev, key=lambda e: e[0])
