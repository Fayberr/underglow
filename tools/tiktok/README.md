# Underglow TikTok promo

A 15 second, 1080 × 1920, 60 fps vertical video made only from the Underglow app itself, type, light and a synthesized soundtrack. It uses no gameplay footage and none of the earlier promo material.

What it shows, in order:

1. The boost meter drains and refills, with the line "Your boost meter in any color".
2. Four presets from the editor, applied one per beat by clicking the real preset chips.
3. The meter sweeping through every hue by setting the editor's five colors.
4. Ten words, each one a section of the app's navigation rail, which highlights in step.
5. The real bottom bar and one click on Restore originals.
6. The end card with the logo and the download address.

Everything on screen that looks like the app is a clip of the running app, taken at three times the pixel density. The boost meter is the real one: the app's own Rust engine (`render_boost_meter_preview`) draws it from the game's HUD pieces, and the capture puts that picture into the app's meter card exactly as the Tauri app does, with the app's number on top. The browser preview alone would only show its drawn stand-in, which is not the game's meter. The preview's other placeholder art (cars, decals, sky and ball previews) is not used.

## Build

```sh
npm ci
npm run dev -- --port 5199 &
# a copy of the game's HUD file, read from the game folder (TAGame/CookedPCConsole), kept out of git:
mkdir -p release/tiktok/cooked      # put GFX_Hud_SF.upk (and GFX_Hud_SF.upk.bak if Underglow patched it) here
python3 tools/tiktok/build.py
```

Steps can be run on their own: `--steps meter`, `capture`, `compose`, `sound`, `mux`.

- `timeline.py` holds every cue (scene times, presets, hue sweep, words, sound events). Picture, capture and sound all read it, so a change in one place moves all three.
- `boost-render/` and `meter.py` render every boost meter state with the app's engine (Rust, builds with `cargo`; needs the game's HUD file). Game pictures stay in the ignored `release/` folder.
- `capture.py` drives the app with Playwright and saves about 275 clips of the gauge, the editor, the rail and the bottom bar, keyed by state. A clip is only accepted once two shots in a row are identical.
- `compose.py` builds each frame as a function of time. Preview single frames with `--stills 2.3,7.1`.
- `sound.py` synthesizes the soundtrack from sine waves, noise and filters: 120 BPM, F minor pentatonic, every hit on a timeline cue.
- `build.py` runs the steps and normalizes the loudness for TikTok.

Needs Python 3.10 or later with NumPy, Pillow and Playwright (it uses the Chromium from the Playwright cache), a Rust toolchain, and FFmpeg with libx264 and AAC. The type is Archivo from `@fontsource-variable/archivo`, the same font the app uses.
