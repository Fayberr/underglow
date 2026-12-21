#!/usr/bin/env python3
"""Render every boost meter the video shows with the app's own engine.

Underglow draws its boost meter from the game's HUD pieces (`render_boost_meter_preview`). This writes the list of
looks the video needs and runs the small `boost-render` tool, which calls that same function.

    cargo build --release --manifest-path tools/tiktok/boost-render/Cargo.toml
    python3 tools/tiktok/meter.py --cooked <TAGame/CookedPCConsole copy> --out release/tiktok
"""

import argparse
import json
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import timeline as tl  # noqa: E402


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cooked", default=str(HERE.parents[1] / "release/tiktok/cooked"), help="folder with the game's GFX_Hud_SF.upk (and .bak)")
    ap.add_argument("--out", default=str(HERE.parents[1] / "release/tiktok"))
    ap.add_argument("--size", default="1024")
    a = ap.parse_args()
    out = Path(a.out)
    spec = []
    for key in tl.all_plate_keys():
        if not key.startswith("g|"):
            continue
        _, preset, hue, v = key.split("|")
        look = tl.look_for(preset, None if hue == "None" else int(hue))
        spec.append({"id": tl.plate_id(key), "look": look, "amount": int(v)})
    (out / "meter").mkdir(parents=True, exist_ok=True)
    (out / "meter-spec.json").write_text(json.dumps(spec))
    exe = HERE / "boost-render/target/release/boost-render"
    # The engine keeps a small backup vault next to where it runs; run it inside the (ignored) work folder.
    subprocess.check_call([str(exe), str(Path(a.cooked).resolve()), str((out / "meter-spec.json").resolve()), str((out / "meter").resolve()), a.size], cwd=out)


if __name__ == "__main__":
    main()
