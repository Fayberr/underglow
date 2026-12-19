# Underglow social promo

## Crimson Nebula cut

One aerial sets up the custom sky, pauses for the selection in Underglow and resumes from the next gameplay frame through the goal. The arena sound follows the same play across the pause.

```sh
npm ci
python3 -B tools/promo/nebula.py --source release/promo/source-v3
```

The renderer needs Python with NumPy and Pillow, and FFmpeg with libx264 and AAC. The source folder contains `nebula.mp4` (Fabian's Medal capture) and `sky-editor.mp4` (the 1032 × 670 browser capture of the Underglow Sky panel with Underglow's Crimson Nebula preset art). Both stay in the local, gitignored release directory.

The command writes `Underglow-v3-tiktok-9x16.mp4` and `Underglow-v3-x-16x9.mp4` in `release/promo/`. Use `--previews --out <directory>` to inspect the cut at key frames.

## Footage-led recut

The 18.2-second recut opens with a Rocket League aerial and ends on an aurora goal. It shows item swaps, boost meter previews, ball looks and custom skies, then gives the Windows download URL.

The timing and vertical and horizontal compositions are in `recut.py`. The match audio uses the recordings' isolated game tracks. `game_audio.py` adds a rhythm from cut engine and impact sounds and synthesized percussion.

Install the repository's npm dependencies for its Archivo font. The renderer also needs Python 3.10 or later with NumPy and Pillow, and FFmpeg with libx264 and AAC.

```sh
npm ci
python3 -B tools/promo/recut.py --source release/promo/source-v2
```

The source directory holds five working files. The three gameplay clips are the original 1288 × 720 Medal captures `nebula.mp4`, `wall.mp4` and `aurora.mp4`. `boost.mp4` and `boost-sweep.mp4` are 1600 × 1000 recordings of the Underglow boost editor. The captures stay in the local, gitignored release directory. The item and ball graphics use the checked-in product screenshots in `site/src/img`.

| Output in `release/promo/` | Dimensions |
| --- | --- |
| `Underglow-v2-tiktok-9x16.mp4` | 1080 × 1920 |
| `Underglow-v2-x-16x9.mp4` | 1920 × 1080 |

Use `--format tiktok` or `--format x` to render one edit. Use `--previews --out <directory>` to export review frames.

## First cut

`python3 -B tools/promo/render.py` reproduces the 22.5-second illustrated cut with its original synth score in `soundtrack.py`. It writes `Underglow-tiktok-9x16.mp4` and `Underglow-x-16x9.mp4`.
