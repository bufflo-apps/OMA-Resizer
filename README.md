# OMA-Resizer

Batch image resize / convert (OneMoreApp). FastStone Photo Resizer-style core features, Rust + Tauri.

## Features (v1)
- Add files/folders by drag & drop or path input, include sub-folders toggle
- Resize: longest side / width / height / percent / keep size, allow-upscale option
- Format JPG/PNG/WebP (or keep), JPEG quality
- Watermark text (letters/digits, bottom-right)
- File name prefix / suffix / numbering `_001`
- Save folder (empty = same folder), **never overwrites originals by default**
- Preview table: original size → result size, output name, thumbnails
- Convert button with progress popup + cancel, done/failed summary
- 10 themes, English default / Korean saved

## Build
```sh
./build-appimage.sh --install-deps --install
```

Bottom of the window shows `omaresizer-v4 · v0.4.0` (v3 and below: do not build).

## v2 (2026-12-23) — progress / status

- Common progress/status card (pastel caramel): adding files/folders (collect scan) and thumbnail loading show current item + real count/% or indeterminate; convert keeps its progress popup (real done/total/%/current, indeterminate when total is 0) and now also ends with a done/failed/cancelled notice instead of hiding silently; empty/demo convert explains why instead of doing nothing.
- Bottom of the window shows `omaresizer-v4 · v0.4.0` (v3 and below: do not build).

## v4 (2026-12-28) — common rules

- **Parallel convert**: workers auto = CPU count (or set 1–32), clamped so the
  largest images fit the memory cap. Output names are assigned before workers
  start, so parallel outputs never collide — even with overwrite on, and a
  source file itself is never overwritten. Outputs are written via a temp
  file + rename (no half-written files).
- **Thumbnail cache**: `~/.cache/omaresizer/thumbs` (keyed by path+mtime+size),
  PNG thumbnails, 256 MB cap with oldest-first pruning, 4-way parallel loading,
  in-page cache capped at 200.
- **EXIF orientation**: read from JPEG/PNG/WebP/TIFF headers (no decode) and
  applied to the list size, thumbnails and output. Other metadata is not
  copied to outputs.
- **Transparency**: kept end-to-end for PNG/WebP/AVIF/TIFF/GIF. JPG/BMP flatten
  onto a chosen background color (default white). Watermark blends with alpha,
  so transparent areas stay transparent.
- **Formats**: output JPG/PNG/WebP/**AVIF**/**TIFF**/BMP/GIF or keep original;
  input JPG/PNG/GIF/WebP/BMP/TIFF. AVIF is save-only (no pure-Rust AVIF
  decoder; opening AVIF would need the system dav1d library). Animated
  GIF/WebP converts to a still image. WebP encoding is lossless-only.
- **Target file size (KB)**: JPG binary-searches quality, AVIF tries a quality
  ladder; if still too big the picture shrinks step by step. Lossless formats
  shrink only. If the target cannot be reached, the smallest result is saved
  with a warning in the summary.
- **Crop**: center-crop ratio 1:1 / 4:3 / 3:2 / 16:9 / 9:16 / custom, plus an
  exact W×H mode (center crop, then exact size).
- **Watermark**: 9 positions, opacity %, size %, white/black text.
- **Presets**: 7 built-ins (Web 1920 JPG, Web 1280 WebP, SNS 1080×1080,
  Story 1080×1920, Thumbnail 800, Small AVIF 1600, Mail under 500KB) plus
  user presets saved in local storage.
- **CSP**: strict policy in `tauri.conf.json` and a meta tag — self only,
  data:/blob: images for thumbnails, Tauri IPC, no inline script/style,
  no remote loads.
- **Memory cap**: default 1024 MB (0 = off). Images whose decoded working set
  (~8 bytes/px) exceeds the cap fail with a clear message instead of OOM;
  decoder allocation is limited too, and the worker count shrinks to fit.

Bottom of the window shows `omaresizer-v4 · v0.4.0`.
**v3 and below: do not build.**
