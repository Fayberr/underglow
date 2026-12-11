#!/usr/bin/env python3
"""Patch notes on the website. patchnotes.json (newest first) is the source; the page gets plain HTML, no script needed.

  scripts/patchnotes.py add <version> <notes-file>   puts a release on top (replaces one with the same version)
  scripts/patchnotes.py render                       writes the list into index.html between the patchnotes markers
"""
import datetime
import html
import json
import re
import sys
from pathlib import Path

SITE = Path(__file__).resolve().parent.parent
DATA = SITE / "patchnotes.json"
PAGE = SITE / "index.html"
SHOWN = 4  # newest versions shown open, the rest fold away
MONTHS = "January February March April May June July August September October November December".split()


def load():
    return json.loads(DATA.read_text()) if DATA.exists() else []


def save(entries):
    DATA.write_text(json.dumps(entries, indent=2, ensure_ascii=False) + "\n")


def nice_date(iso):
    d = datetime.date.fromisoformat(iso)
    return f"{d.day} {MONTHS[d.month - 1]} {d.year}"


def entry_html(e, pad):
    lines = [l.strip() for l in e["notes"].splitlines() if l.strip()]
    body = "\n".join(f"{pad}    <p>{html.escape(l, quote=False)}</p>" for l in lines)
    v = html.escape(e["version"])
    return (
        f'{pad}<li>\n'
        f'{pad}  <div class="pn-head"><h3>{v}</h3><time datetime="{e["date"]}">{nice_date(e["date"])}</time></div>\n'
        f'{pad}  <div class="pn-body">\n{body}\n{pad}  </div>\n'
        f'{pad}</li>'
    )


def render():
    entries = load()
    pad = "        "
    new, old = entries[:SHOWN], entries[SHOWN:]
    parts = [f'{pad}<ol class="patchnotes">', *(entry_html(e, pad + "  ") for e in new), f"{pad}</ol>"]
    if old:
        parts += [
            f'{pad}<details class="pn-older">',
            f"{pad}  <summary>Older versions ({len(old)})</summary>",
            f'{pad}  <ol class="patchnotes">',
            *(entry_html(e, pad + "    ") for e in old),
            f"{pad}  </ol>",
            f"{pad}</details>",
        ]
    block = "\n".join(parts)
    page = PAGE.read_text()
    page, n = re.subn(
        r"(<!-- patchnotes:start -->).*?(\n[ \t]*<!-- patchnotes:end -->)",
        lambda m: m.group(1) + "\n" + block + m.group(2),
        page,
        flags=re.S,
    )
    if n != 1:
        sys.exit("patchnotes: markers not found in index.html")
    PAGE.write_text(page)


def add(version, notes_file):
    notes = Path(notes_file).read_text().strip()
    entries = [e for e in load() if e["version"] != version]
    entries.insert(0, {"version": version, "date": datetime.date.today().isoformat(), "notes": notes})
    save(entries)


if __name__ == "__main__":
    if sys.argv[1:2] == ["add"] and len(sys.argv) == 4:
        add(sys.argv[2], sys.argv[3])
        render()
    elif sys.argv[1:] == ["render"]:
        render()
    else:
        sys.exit(__doc__)
