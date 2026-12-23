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

Bottom of the window shows `omaresizer-v3 · v0.3.0`.

## v2 (2026-12-23) — progress / status

- Common progress/status card (pastel caramel): adding files/folders (collect scan) and thumbnail loading show current item + real count/% or indeterminate; convert keeps its progress popup (real done/total/%/current, indeterminate when total is 0) and now also ends with a done/failed/cancelled notice instead of hiding silently; empty/demo convert explains why instead of doing nothing.
- Bottom of the window shows `omaresizer-v3 · v0.3.0`.
