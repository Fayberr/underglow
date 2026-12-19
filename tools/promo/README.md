# Underglow social promo

The 22.5-second English edit shows wheel swaps, boost meter colors, ball looks and shareable presets. It ends on the Windows download at underglow.fayber.dev.

Both edits use the Underglow icon and the product screenshots in `site/src/img`. The opening car is an original illustration. The electronic score and transitions are synthesized in `soundtrack.py`.

## Render

Install the repository's npm dependencies for its Archivo font. The renderer also needs Python 3.10 or later with NumPy and Pillow, and FFmpeg with libx264 and AAC.

```sh
npm ci
python3 -B tools/promo/render.py
```

The two 30 fps MP4s are written to `release/promo/`.

| File | Dimensions |
| --- | --- |
| `Underglow-tiktok-9x16.mp4` | 1080 × 1920 |
| `Underglow-x-16x9.mp4` | 1920 × 1080 |

Use `--format tiktok` or `--format x` to render one edit. Use `--stills --out <directory>` to export a frame from each scene for review.
