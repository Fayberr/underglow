#!/usr/bin/env python3
"""Capture the pieces of the real Underglow app that the promo shows.

The app runs from `npm run dev` on its built-in sample data. Every capture is a
clip of the live interface at three times the pixel density, taken after the
state is set, so it stays sharp when the compositor enlarges it. Captures are
keyed by state, so identical states are taken once.

    npm run dev -- --port 5199 &
    python3 tools/tiktok/capture.py --url http://127.0.0.1:5199 --out release/tiktok
"""

import argparse
import asyncio
import hashlib
import json
import multiprocessing as mp
import os
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import timeline as tl  # noqa: E402

BROWSER_ARGS = ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist", "--no-sandbox"]
SCALE = 3
FORCE = os.environ.get("TIKTOK_FORCE") == "1"
VIEW = {"width": 1600, "height": 1000}

# Clip rectangles in the app's own pixels (1600 x 1000 window).
GAUGE = {"x": 1251, "y": 62, "width": 327, "height": 327}
EDITOR = {"x": 100, "y": 195, "width": 880, "height": 420}
RAIL = {"x": 10, "y": 50, "width": 76, "height": 942}
DOCK = {"x": 487, "y": 926, "width": 626, "height": 60}
NO_MOTION = ("*,*::before,*::after{transition:none!important;animation:none!important;caret-color:transparent!important}"
             "::view-transition-group(*),::view-transition-old(*),::view-transition-new(*){animation:none!important}")


def find_chrome():
    root = Path.home() / ".cache/ms-playwright"
    found = sorted(root.glob("chromium-*/chrome-linux*/chrome"))
    if not found:
        raise SystemExit("No Playwright Chromium found. Run: npx playwright install chromium")
    return str(found[-1])


def fname(key):
    return tl.plate_id(key) + ".png"


async def settle(page):
    await page.evaluate("() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")


async def set_value(page, selector, nth, value):
    await page.evaluate(
        """([sel, nth, value]) => {
          const el = document.querySelectorAll(sel)[nth];
          const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
          set.call(el, value);
          el.dispatchEvent(new Event('input', { bubbles: true }));
          el.dispatchEvent(new Event('change', { bubbles: true }));
        }""",
        [selector, nth, str(value)],
    )


async def open_app(pw, url):
    browser = await pw.chromium.launch(executable_path=find_chrome(), args=BROWSER_ARGS)
    ctx = await browser.new_context(viewport=VIEW, device_scale_factor=SCALE)
    page = await ctx.new_page()
    await page.goto(url)
    await page.add_style_tag(content=NO_MOTION)
    await page.wait_for_selector("nav[aria-label=Sections]")
    await page.wait_for_timeout(700)
    return browser, page


async def goto_section(page, name):
    await page.locator("nav[aria-label=Sections] button", has_text=name).first.click()
    await page.mouse.move(800, 760)
    await page.wait_for_timeout(900)
    await settle(page)


async def shot(page, out, clip):
    """Take the clip until two consecutive shots are identical, so a half-redrawn tile never gets through."""
    prev = None
    data = b""
    for _ in range(6):
        data = await page.screenshot(clip=clip, type="png")
        if data == prev:
            break
        prev = data
        await page.wait_for_timeout(140)
    out.write_bytes(data)


async def fresh_page(page):
    """Reload the app. The first clip shot after a load is exact; later shots of some pages pick up a stale shifted tile."""
    await page.reload()
    await page.add_style_tag(content=NO_MOTION)
    await page.wait_for_selector("nav[aria-label=Sections]")
    await page.mouse.move(800, 760)
    await page.wait_for_timeout(700)


async def shot_once(page, out, clip):
    await settle(page)
    out.write_bytes(await page.screenshot(clip=clip, type="png"))


METER_JS = """([id, amount]) => {
  const stage = document.querySelector('.stage');
  let box = stage.querySelector('.game-meter');
  if (!box) {
    box = document.createElement('div');
    box.className = 'game-meter';
    box.setAttribute('role', 'img');
    box.innerHTML = '<img alt="" draggable="false"><span class="game-meter-num num"></span>';
    stage.appendChild(box);
  }
  const img = box.querySelector('img');
  img.src = '/__meter/' + id + '.png';
  box.querySelector('span').textContent = String(amount);
  return img.decode();
}"""


async def apply_look(page, preset, hue):
    """Put the editor into exactly the state the app holds: the real preset values, or the sweep colours."""
    look = tl.look_for(preset, hue)
    await page.locator(".chip", has_text=preset).first.click()
    await page.mouse.move(800, 760)
    await settle(page)
    colors = [look["start_rgb"], look["end_rgb"], look["top_rgb"], look["ring_rgb"], look["disc_rgb"]]
    for n, rgb in enumerate(colors):
        await set_value(page, "input[type=color]", n, tl.hex_of(rgb))
    await set_value(page, "input[type=range]", 0, round(look["disc_opacity"] * 100))
    await page.evaluate(
        """(want) => {
          const boxes = [...document.querySelectorAll('input[type=checkbox]')].slice(0, 3);
          want.forEach((w, i) => { if (boxes[i].checked !== w) boxes[i].click(); });
        }""",
        [look["stripes"], look["shadow"], look["snow"]],
    )
    await settle(page)


async def boost_jobs(page, out, index, jobs):
    meters = out.parent / "meter"

    async def serve(route):
        name = route.request.url.split("/__meter/")[1].split("?")[0]
        await route.fulfill(path=str(meters / name), content_type="image/png")

    await page.route("**/__meter/*.png", serve)
    await page.add_style_tag(content=".stage svg.boost-stage{display:none!important}")
    await goto_section(page, "Boost")
    await page.mouse.move(800, 760)
    current = None
    for preset, hue, v_list, want_editor in jobs:
        if current != (preset, hue):
            await apply_look(page, preset, hue)
            current = (preset, hue)
        if want_editor:
            key = f"e|{preset}|{hue}"
            f = out / fname(key)
            if FORCE or not f.exists():
                await shot(page, f, EDITOR)
            index[key] = f.name
        for v in v_list:
            key = f"g|{preset}|{hue}|{v}"
            f = out / fname(key)
            if FORCE or not f.exists():
                await page.evaluate(METER_JS, [tl.plate_id(key), v])
                await settle(page)
                await shot(page, f, GAUGE)
            index[key] = f.name


async def rail_jobs(page, out, index, names):
    for name in names:
        key = f"r|{name}"
        f = out / fname(key)
        if FORCE or not f.exists():
            await fresh_page(page)
            if name != "Items":  # the app opens on Items
                await page.locator("nav[aria-label=Sections] button", has_text=name).first.click()
                await page.mouse.move(800, 760)
                await page.wait_for_timeout(700)
            await shot_once(page, f, RAIL)
        index[key] = f.name


async def dock_jobs(page, out, index, states):
    for state in states:
        key = f"d|{state}"
        f = out / fname(key)
        if FORCE or not f.exists():
            await fresh_page(page)
            restore = page.get_by_role("button", name="Restore originals")
            box = await restore.bounding_box()
            cx, cy = box["x"] + box["width"] / 2, box["y"] + box["height"] / 2
            if state in ("hover", "press"):
                await page.mouse.move(cx, cy)
            if state == "press":
                await page.mouse.down()
            await page.wait_for_timeout(150)
            await shot_once(page, f, DOCK)
            if state == "press":
                await page.mouse.move(800, 760)  # release away from the button so nothing is triggered
                await page.mouse.up()
        index[key] = f.name


async def measure(page):
    """Rectangles of the things the cursor visits, in the app's pixels."""
    await goto_section(page, "Boost")
    return await page.evaluate(
        """() => {
          const r = (e) => { const b = e.getBoundingClientRect(); return [b.x, b.y, b.width, b.height]; };
          const out = { chips: {}, swatches: [], rail: {}, dock: {} };
          document.querySelectorAll('.chip').forEach((e) => out.chips[e.innerText.trim()] = r(e));
          document.querySelectorAll('input[type=color]').forEach((e) => out.swatches.push(r(e)));
          document.querySelectorAll('nav[aria-label=Sections] button').forEach((e) => out.rail[e.innerText.trim().split('\\n')[0]] = r(e));
          document.querySelectorAll('.dock button').forEach((e) => out.dock[e.innerText.trim()] = r(e));
          return out;
        }"""
    )


async def worker(url, out, jobs, with_layout):
    from playwright.async_api import async_playwright

    index = {}
    layout = None
    async with async_playwright() as pw:
        browser, page = await open_app(pw, url)
        if with_layout:
            layout = await measure(page)
        if jobs["boost"]:
            await boost_jobs(page, out, index, jobs["boost"])
        if jobs["rail"]:
            await rail_jobs(page, out, index, jobs["rail"])
        if jobs["dock"]:
            await dock_jobs(page, out, index, jobs["dock"])
        await browser.close()
    return index, layout


def run_worker(args):
    url, out, jobs, with_layout, n = args
    index, layout = asyncio.run(worker(url, Path(out), jobs, with_layout))
    Path(out, f"index-{n}.json").write_text(json.dumps(index))
    if layout:
        Path(out, "layout.json").write_text(json.dumps(layout))
    return n


def plan(keys, workers):
    groups = {}
    rails, docks = [], []
    for k in keys:
        parts = k.split("|")
        if parts[0] in ("g", "e"):
            preset, hue = parts[1], (None if parts[2] == "None" else int(parts[2]))
            g = groups.setdefault((preset, hue), {"v": [], "e": False})
            if parts[0] == "g":
                g["v"].append(int(parts[3]))
            else:
                g["e"] = True
        elif parts[0] == "r":
            rails.append(parts[1])
        elif parts[0] == "d":
            docks.append(parts[1])
    items = sorted(groups.items(), key=lambda kv: (kv[0][0], kv[0][1] if kv[0][1] is not None else -1))
    buckets = [{"boost": [], "rail": [], "dock": []} for _ in range(workers)]
    loads = [0] * workers
    for (preset, hue), g in items:
        n = loads.index(min(loads))
        buckets[n]["boost"].append((preset, hue, sorted(set(g["v"])), g["e"]))
        loads[n] += len(g["v"]) + (2 if g["e"] else 0) + 1
    n = loads.index(min(loads))
    buckets[n]["rail"], buckets[n]["dock"] = sorted(set(rails)), sorted(set(docks))
    return buckets


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--url", default="http://127.0.0.1:5199")
    ap.add_argument("--out", default="release/tiktok")
    ap.add_argument("--workers", type=int, default=3)
    ap.add_argument("--only", help="capture only keys that start with this text (testing)")
    ap.add_argument("--force", action="store_true", help="retake rail captures even if they exist")
    a = ap.parse_args()
    if a.force:
        os.environ["TIKTOK_FORCE"] = "1"
    out = Path(a.out) / "plates"
    out.mkdir(parents=True, exist_ok=True)
    keys = tl.all_plate_keys()
    if a.only:
        keys = [k for k in keys if k.startswith(a.only)]
    buckets = plan(keys, a.workers)
    total = len(keys)
    print(f"{total} captures needed, {a.workers} workers", flush=True)
    jobs = [(a.url, str(out), b, i == 0, i) for i, b in enumerate(buckets)]
    with mp.get_context("spawn").Pool(a.workers) as pool:
        for n in pool.imap_unordered(run_worker, jobs):
            print(f"worker {n} done", flush=True)
    index = {}
    for f in out.glob("index-*.json"):
        index.update(json.loads(f.read_text()))
        f.unlink()
    old = out / "index.json"
    if old.exists():
        index = {**json.loads(old.read_text()), **index}
    old.write_text(json.dumps(index, indent=0))
    missing = [k for k in keys if k not in index]
    print(f"indexed {len(index)}, missing {len(missing)}")
    if missing:
        print(missing[:10])
        sys.exit(1)


if __name__ == "__main__":
    main()
