//! OMA-Resizer core: collect images, plan output names/sizes, batch convert.
//! v4: parallel convert, thumbnail disk cache, EXIF orientation, alpha
//! preservation, AVIF/TIFF/BMP/GIF output, target file size, center crop,
//! watermark position/opacity/size/color, memory cap.
//! Watermark glyph code reused from OMA-View batch convert.
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

pub type R<T> = Result<T, String>;
fn err<T>(m: impl Into<String>) -> R<T> { Err(m.into()) }

pub fn expand_home(p: &str) -> PathBuf {
    if let Some(rest) = p.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") { return PathBuf::from(home).join(rest); }
    }
    if p == "~" { if let Ok(home) = std::env::var("HOME") { return PathBuf::from(home); } }
    PathBuf::from(p)
}

/// Input formats we can actually decode. AVIF *output* is supported, AVIF
/// input is not (the pure-Rust decoder does not exist; it would need the
/// system dav1d library), so .avif files are not collected.
pub const IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "gif", "webp", "bmp", "tif", "tiff"];
pub fn is_image(p: &Path) -> bool {
    p.extension().map(|e| IMAGE_EXTS.contains(&e.to_string_lossy().to_ascii_lowercase().as_str())).unwrap_or(false)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ImageItem {
    pub path: String, pub name: String, pub dir: String, pub size: u64,
    /// Display size: EXIF orientation already applied (5..=8 swap w/h).
    pub width: u32, pub height: u32,
    #[serde(default = "default_orientation")]
    pub orientation: u8,
}
fn default_orientation() -> u8 { 1 }

fn item_of(p: &Path) -> Option<ImageItem> {
    let md = fs::metadata(p).ok()?;
    let (w, h) = image::image_dimensions(p).unwrap_or((0, 0));
    let orientation = exif_orientation(p);
    let (width, height) = if (5..=8).contains(&orientation) { (h, w) } else { (w, h) };
    Some(ImageItem { path: p.to_string_lossy().into_owned(),
        name: p.file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default(),
        dir: p.parent().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default(),
        size: md.len(), width, height, orientation })
}

/// Add files and/or folders. Folders scanned, sub-folders when `recursive`.
/// Duplicates (same path string) are dropped, order kept.
pub fn collect(paths: &[String], recursive: bool) -> Vec<ImageItem> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    let mut queue: Vec<PathBuf> = paths.iter().map(|p| expand_home(p)).collect();
    let mut i = 0;
    while i < queue.len() {
        let p = queue[i].clone(); i += 1;
        if p.is_dir() {
            let mut entries: Vec<PathBuf> = match fs::read_dir(&p) {
                Ok(rd) => rd.flatten().map(|e| e.path()).collect(),
                Err(_) => continue,
            };
            entries.sort();
            for e in entries {
                if e.is_dir() {
                    // never follow symlinked dirs (loop safety)
                    if recursive && !e.symlink_metadata().map(|m| m.file_type().is_symlink()).unwrap_or(false) {
                        queue.push(e);
                    }
                } else if is_image(&e) {
                    let key = e.to_string_lossy().into_owned();
                    if seen.insert(key) { if let Some(it) = item_of(&e) { out.push(it); } }
                }
            }
        } else if p.is_file() && is_image(&p) {
            let key = p.to_string_lossy().into_owned();
            if seen.insert(key) { if let Some(it) = item_of(&p) { out.push(it); } }
        }
    }
    out
}

// ---------------------------------------------------------------- EXIF ----

/// EXIF orientation (1..=8) from JPEG APP1 / PNG eXIf / WebP EXIF / TIFF.
/// Pure header walk with seeks — never decodes the image. 1 = normal/unknown.
pub fn exif_orientation(path: &Path) -> u8 {
    orientation_of_file(path).unwrap_or(1)
}

fn read_at(f: &mut fs::File, off: u64, buf: &mut [u8]) -> Option<()> {
    f.seek(SeekFrom::Start(off)).ok()?;
    f.read_exact(buf).ok()
}

fn orientation_of_file(path: &Path) -> Option<u8> {
    let mut f = fs::File::open(path).ok()?;
    let mut head = [0u8; 16];
    let n = f.read(&mut head).ok()?;
    if n < 4 { return None; }
    // JPEG: FF D8, walk markers looking for APP1 "Exif\0\0"
    if head[0] == 0xFF && head[1] == 0xD8 {
        let mut pos = 2u64;
        for _ in 0..64 {
            let mut m = [0u8; 4];
            read_at(&mut f, pos, &mut m)?;
            if m[0] != 0xFF { return None; }
            let marker = m[1];
            if marker == 0xDA || marker == 0xD9 { return None; } // SOS / EOI
            let len = u16::from_be_bytes([m[2], m[3]]) as u64;
            if len < 2 { return None; }
            if marker == 0xE1 && len > 8 {
                let mut sig = [0u8; 6];
                read_at(&mut f, pos + 4, &mut sig)?;
                if &sig == b"Exif\0\0" {
                    let blob_len = ((len - 8) as usize).min(1 << 20);
                    let mut blob = vec![0u8; blob_len];
                    read_at(&mut f, pos + 10, &mut blob)?;
                    return orientation_from_tiff(&blob);
                }
            }
            pos += 2 + len;
        }
        return None;
    }
    // PNG: 8-byte signature, walk chunks looking for eXIf
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        let mut pos = 8u64;
        for _ in 0..256 {
            let mut hdr = [0u8; 8];
            read_at(&mut f, pos, &mut hdr)?;
            let len = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as u64;
            if &hdr[4..8] == b"eXIf" {
                let mut blob = vec![0u8; (len as usize).min(1 << 20)];
                read_at(&mut f, pos + 8, &mut blob)?;
                return orientation_from_tiff(&blob);
            }
            if &hdr[4..8] == b"IEND" { return None; }
            pos += 8 + len + 4; // header + data + CRC
        }
        return None;
    }
    // WebP: RIFF....WEBP, walk chunks looking for EXIF
    if &head[0..4] == b"RIFF" && n >= 12 && &head[8..12] == b"WEBP" {
        let mut pos = 12u64;
        for _ in 0..256 {
            let mut hdr = [0u8; 8];
            read_at(&mut f, pos, &mut hdr)?;
            let len = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as u64;
            if &hdr[0..4] == b"EXIF" {
                let mut blob = vec![0u8; (len as usize).min(1 << 20)];
                read_at(&mut f, pos + 8, &mut blob)?;
                let blob = if blob.starts_with(b"Exif\0\0") { &blob[6..] } else { &blob[..] };
                return orientation_from_tiff(blob);
            }
            pos += 8 + len + (len & 1);
        }
        return None;
    }
    // TIFF file itself
    if &head[0..4] == b"II*\0" || &head[0..4] == b"MM\0*" {
        let mut blob = vec![0u8; 1 << 20];
        f.seek(SeekFrom::Start(0)).ok()?;
        let got = f.read(&mut blob).ok()?;
        blob.truncate(got);
        return orientation_from_tiff(&blob);
    }
    None
}

/// Parse orientation tag 0x0112 from a TIFF blob (EXIF payload).
pub fn orientation_from_tiff(b: &[u8]) -> Option<u8> {
    if b.len() < 8 { return None; }
    let le = match &b[0..2] { b"II" => true, b"MM" => false, _ => return None };
    let u16at = |o: usize| -> Option<u16> {
        let s = b.get(o..o + 2)?;
        Some(if le { u16::from_le_bytes([s[0], s[1]]) } else { u16::from_be_bytes([s[0], s[1]]) })
    };
    let u32at = |o: usize| -> Option<u32> {
        let s = b.get(o..o + 4)?;
        Some(if le { u32::from_le_bytes([s[0], s[1], s[2], s[3]]) }
             else { u32::from_be_bytes([s[0], s[1], s[2], s[3]]) })
    };
    if u16at(2)? != 42 { return None; }
    let ifd = u32at(4)? as usize;
    let count = u16at(ifd)? as usize;
    for i in 0..count.min(512) {
        let e = ifd + 2 + i * 12;
        if u16at(e)? == 0x0112 {
            let v = u16at(e + 8)?; // SHORT value sits in first 2 bytes
            return if (1..=8).contains(&v) { Some(v as u8) } else { None };
        }
    }
    None
}

/// Apply EXIF orientation so the image displays upright.
pub fn apply_orientation(img: image::DynamicImage, orientation: u8) -> image::DynamicImage {
    match orientation {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),  // transpose
        6 => img.rotate90(),
        7 => img.rotate90().flipv(),  // transverse
        8 => img.rotate270(),
        _ => img,
    }
}

// -------------------------------------------------------------- options ----

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(default)]
pub struct ResizeOpts {
    /// "long" | "width" | "height" | "percent" | "exact" | "none"
    pub mode: String,
    pub value: u32,          // px for long/width/height/exact-width, percent for percent
    pub value2: u32,         // exact-height px (mode == "exact")
    pub allow_upscale: bool,
    pub format: String,      // jpg|png|webp|avif|tiff|bmp|gif|"" keep
    pub quality: u8,         // JPG / AVIF quality (target_kb mode searches instead)
    pub target_kb: u32,      // 0 = off; otherwise aim at or under this many KB
    pub crop_w: u32,         // center-crop ratio, e.g. 1:1 / 16:9; 0 = no crop
    pub crop_h: u32,
    pub bg: String,          // "#rrggbb" background when flattening alpha (JPG/BMP)
    pub watermark: String,
    pub wm_position: String, // tl|tc|tr|ml|mc|mr|bl|bc|br (default br)
    pub wm_opacity: u8,      // 0..=100
    pub wm_size: u32,        // percent of the auto size, 25..=400
    pub wm_color: String,    // "white" (dark plate) | "black" (light plate)
    pub prefix: String,
    pub suffix: String,
    pub number: bool,        // append _001 numbering
    pub number_start: u32,
    pub dest_dir: String,    // "" = same folder as source
    pub overwrite: bool,     // default false
    pub workers: u32,        // 0 = auto (CPU count, memory-capped)
    pub max_memory_mb: u32,  // decoded-image memory cap; 0 = no cap
}
impl Default for ResizeOpts {
    fn default() -> Self { Self {
        mode: "long".into(), value: 1920, value2: 1080, allow_upscale: false,
        format: "jpg".into(), quality: 88, target_kb: 0, crop_w: 0, crop_h: 0,
        bg: "#ffffff".into(), watermark: String::new(), wm_position: "br".into(),
        wm_opacity: 100, wm_size: 100, wm_color: "white".into(),
        prefix: String::new(), suffix: String::new(), number: false, number_start: 1,
        dest_dir: String::new(), overwrite: false, workers: 0, max_memory_mb: 1024 } }
}

/// Largest centered rectangle of ratio rw:rh inside w×h. Pure.
pub fn crop_rect(w: u32, h: u32, rw: u32, rh: u32) -> (u32, u32, u32, u32) {
    if w == 0 || h == 0 || rw == 0 || rh == 0 { return (0, 0, w, h); }
    let (mut cw, mut ch) = (w, (w as u64 * rh as u64 / rw as u64) as u32);
    if ch > h { ch = h; cw = (h as u64 * rw as u64 / rh as u64) as u32; }
    let cw = cw.clamp(1, w);
    let ch = ch.clamp(1, h);
    ((w - cw) / 2, (h - ch) / 2, cw, ch)
}

/// Size after the optional center crop (exact mode crops to its own ratio).
pub fn cropped_size(w: u32, h: u32, opts: &ResizeOpts) -> (u32, u32) {
    if opts.mode == "exact" && opts.value > 0 && opts.value2 > 0 {
        let (_, _, cw, ch) = crop_rect(w, h, opts.value, opts.value2);
        return (cw, ch);
    }
    if opts.crop_w > 0 && opts.crop_h > 0 {
        let (_, _, cw, ch) = crop_rect(w, h, opts.crop_w, opts.crop_h);
        return (cw, ch);
    }
    (w, h)
}

/// Target size for one image (input = oriented size). Pure.
/// Note: target_kb mode may shrink further while encoding.
pub fn target_size(w: u32, h: u32, opts: &ResizeOpts) -> (u32, u32) {
    if w == 0 || h == 0 { return (w, h); }
    if opts.mode == "exact" {
        return if opts.value > 0 && opts.value2 > 0 { (opts.value, opts.value2) } else { (w, h) };
    }
    let (w, h) = cropped_size(w, h, opts);
    if opts.value == 0 { return (w, h); }
    let scale = match opts.mode.as_str() {
        "long" => opts.value as f64 / w.max(h) as f64,
        "width" => opts.value as f64 / w as f64,
        "height" => opts.value as f64 / h as f64,
        "percent" => opts.value as f64 / 100.0,
        _ => 1.0,
    };
    let scale = if !opts.allow_upscale && scale > 1.0 { 1.0 } else { scale };
    if (scale - 1.0).abs() < f64::EPSILON { return (w, h); }
    (((w as f64 * scale).round() as u32).max(1), ((h as f64 * scale).round() as u32).max(1))
}

pub fn out_ext(src: &Path, opts: &ResizeOpts) -> R<String> {
    let fmt = if opts.format.trim().is_empty() {
        src.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_else(|| "jpg".into())
    } else { opts.format.trim().to_ascii_lowercase() };
    Ok(match fmt.as_str() {
        "jpg" | "jpeg" => "jpg".into(), "png" => "png".into(), "webp" => "webp".into(),
        "avif" => "avif".into(), "tif" | "tiff" => "tiff".into(),
        "bmp" => "bmp".into(), "gif" => "gif".into(),
        other => return err(format!("unsupported format: {other}")),
    })
}

/// Planned output file name (no directory). Pure.
pub fn out_name(src: &Path, opts: &ResizeOpts, index: usize) -> R<String> {
    let stem = src.file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_else(|| "image".into());
    let num = if opts.number { format!("_{:03}", opts.number_start as usize + index) } else { String::new() };
    Ok(format!("{}{}{}{}.{}", opts.prefix, stem, opts.suffix, num, out_ext(src, opts)?))
}

fn unique_dest(dir: &Path, name: &str) -> PathBuf {
    let cand = dir.join(name);
    if !cand.exists() { return cand; }
    let p = Path::new(name);
    let stem = p.file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_else(|| "image".into());
    let ext = p.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    for n in 2..100000 {
        let c = if ext.is_empty() { dir.join(format!("{stem} ({n})")) } else { dir.join(format!("{stem} ({n}).{ext}")) };
        if !c.exists() { return c; }
    }
    cand
}

#[derive(Serialize, Clone, Debug)]
pub struct PlanItem { pub src: String, pub name: String, pub dest: String, pub dest_name: String,
    pub width: u32, pub height: u32, pub out_width: u32, pub out_height: u32, pub size: u64 }

pub fn plan(items: &[ImageItem], opts: &ResizeOpts) -> Vec<PlanItem> {
    items.iter().enumerate().map(|(i, it)| {
        let src = PathBuf::from(&it.path);
        let dest_dir = if opts.dest_dir.trim().is_empty() {
            src.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."))
        } else { expand_home(opts.dest_dir.trim()) };
        let name = out_name(&src, opts, i).unwrap_or_else(|_| it.name.clone());
        let dest = if opts.overwrite { dest_dir.join(&name) } else { unique_dest(&dest_dir, &name) };
        let (ow, oh) = target_size(it.width, it.height, opts);
        PlanItem { src: it.path.clone(), name: it.name.clone(),
            dest_name: dest.file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or(name),
            dest: dest.to_string_lossy().into_owned(), width: it.width, height: it.height,
            out_width: ow, out_height: oh, size: it.size }
    }).collect()
}

// --------------------------------------------------------- memory cap ----

/// Rough decoded working set: RGBA pixels + resize/encode buffers (×8 B/px).
pub fn estimate_bytes(w: u32, h: u32) -> u64 { (w as u64).saturating_mul(h as u64).saturating_mul(8) }

fn check_memory(w: u32, h: u32, max_memory_mb: u32) -> R<()> {
    if max_memory_mb == 0 { return Ok(()); }
    let est = estimate_bytes(w, h);
    let cap = max_memory_mb as u64 * 1024 * 1024;
    if est > cap {
        return err(format!(
            "memory cap: {w}x{h} needs about {} MB, over the {max_memory_mb} MB limit (raise it in options)",
            est / (1024 * 1024)));
    }
    Ok(())
}

/// Parallel worker count: requested/auto, clamped by CPU, item count and by
/// how many largest images fit in the memory cap at once.
pub fn worker_count(items: &[ImageItem], opts: &ResizeOpts) -> usize {
    if items.is_empty() { return 0; }
    let cpu = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let mut want = if opts.workers > 0 { opts.workers as usize } else { cpu };
    want = want.clamp(1, 32);
    if opts.max_memory_mb > 0 {
        let cap = opts.max_memory_mb as u64 * 1024 * 1024;
        let biggest = items.iter().map(|i| estimate_bytes(i.width, i.height)).max().unwrap_or(1).max(1);
        let by_mem = (cap / biggest).max(1) as usize;
        want = want.min(by_mem);
    }
    want.clamp(1, items.len())
}

fn decode_limited(path: &Path, max_memory_mb: u32) -> R<image::DynamicImage> {
    let (w, h) = image::image_dimensions(path).unwrap_or((0, 0));
    check_memory(w, h, max_memory_mb)?;
    let mut reader = image::ImageReader::open(path).map_err(|e| e.to_string())?;
    reader = reader.with_guessed_format().map_err(|e| e.to_string())?;
    if max_memory_mb > 0 {
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(max_memory_mb as u64 * 1024 * 1024);
        reader.limits(limits);
    }
    reader.decode().map_err(|e| e.to_string())
}

// -------------------------------------------------------------- encode ----

fn parse_bg(s: &str) -> [u8; 3] {
    let s = s.trim().trim_start_matches('#');
    if s.len() == 6 {
        if let Ok(v) = u32::from_str_radix(s, 16) {
            return [((v >> 16) & 0xff) as u8, ((v >> 8) & 0xff) as u8, (v & 0xff) as u8];
        }
    }
    [255, 255, 255]
}

/// Alpha-composite over a solid background (for formats without alpha).
pub fn flatten(img: &image::RgbaImage, bg: [u8; 3]) -> image::RgbImage {
    let (w, h) = img.dimensions();
    let mut out = image::RgbImage::new(w, h);
    for (dst, src) in out.pixels_mut().zip(img.pixels()) {
        let a = src.0[3] as u32;
        for c in 0..3 {
            dst.0[c] = ((src.0[c] as u32 * a + bg[c] as u32 * (255 - a)) / 255) as u8;
        }
    }
    out
}

fn encode_bytes(img: &image::RgbaImage, ext: &str, quality: u8, bg: [u8; 3]) -> R<Vec<u8>> {
    use image::ImageEncoder;
    let (w, h) = img.dimensions();
    let mut buf: Vec<u8> = Vec::new();
    let q = quality.clamp(1, 100);
    match ext {
        "jpg" | "jpeg" => {
            let rgb = flatten(img, bg);
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, q)
                .write_image(rgb.as_raw(), w, h, image::ExtendedColorType::Rgb8)
                .map_err(|e| e.to_string())?;
        }
        "bmp" => {
            let rgb = flatten(img, bg);
            image::codecs::bmp::BmpEncoder::new(&mut buf)
                .write_image(rgb.as_raw(), w, h, image::ExtendedColorType::Rgb8)
                .map_err(|e| e.to_string())?;
        }
        "png" => {
            image::codecs::png::PngEncoder::new(&mut buf)
                .write_image(img.as_raw(), w, h, image::ExtendedColorType::Rgba8)
                .map_err(|e| e.to_string())?;
        }
        "webp" => {
            // image crate WebP encoding is lossless-only; alpha is kept.
            image::codecs::webp::WebPEncoder::new_lossless(&mut buf)
                .write_image(img.as_raw(), w, h, image::ExtendedColorType::Rgba8)
                .map_err(|e| e.to_string())?;
        }
        "avif" => {
            // speed 7 of 10: much faster than the default, small quality cost.
            image::codecs::avif::AvifEncoder::new_with_speed_quality(&mut buf, 7, q)
                .write_image(img.as_raw(), w, h, image::ExtendedColorType::Rgba8)
                .map_err(|e| e.to_string())?;
        }
        "tiff" => {
            // TiffEncoder needs Seek: encode into a Cursor, then take bytes.
            let mut cur = std::io::Cursor::new(Vec::new());
            image::codecs::tiff::TiffEncoder::new(&mut cur)
                .write_image(img.as_raw(), w, h, image::ExtendedColorType::Rgba8)
                .map_err(|e| e.to_string())?;
            buf = cur.into_inner();
        }
        "gif" => {
            image::codecs::gif::GifEncoder::new(&mut buf)
                .write_image(img.as_raw(), w, h, image::ExtendedColorType::Rgba8)
                .map_err(|e| e.to_string())?;
        }
        other => return err(format!("unsupported format: {other}")),
    }
    Ok(buf)
}

/// Encode, honouring target_kb: search quality (JPG/AVIF), then shrink the
/// picture step by step if even the lowest quality is too big. Lossless
/// formats (PNG/WebP/TIFF/BMP/GIF) can only shrink. Returns bytes plus a
/// warning when the target could not be reached.
fn encode_target(img: &image::RgbaImage, ext: &str, opts: &ResizeOpts) -> R<(Vec<u8>, Option<String>)> {
    let bg = parse_bg(&opts.bg);
    if opts.target_kb == 0 {
        return Ok((encode_bytes(img, ext, opts.quality, bg)?, None));
    }
    let target = opts.target_kb as u64 * 1024;
    let lossy = matches!(ext, "jpg" | "jpeg" | "avif");
    let mut cur = img.clone();
    let mut smallest: Option<Vec<u8>> = None;
    for _step in 0..12 {
        if lossy {
            // AVIF encodes are slow: try a short quality ladder, stop at fit.
            // JPG is cheap: binary-search the best fitting quality.
            let mut fitted: Option<Vec<u8>> = None;
            if ext == "avif" {
                for q in [80u8, 62, 47, 34, 24, 15, 8] {
                    let bytes = encode_bytes(&cur, ext, q, bg)?;
                    if (bytes.len() as u64) <= target { fitted = Some(bytes); break; }
                    if smallest.as_ref().map(|s| bytes.len() < s.len()).unwrap_or(true) {
                        smallest = Some(bytes);
                    }
                }
            } else {
                let (mut lo, mut hi) = (5u8, 95u8);
                while lo <= hi {
                    let mid = ((lo as u16 + hi as u16) / 2) as u8;
                    let bytes = encode_bytes(&cur, ext, mid, bg)?;
                    if (bytes.len() as u64) <= target {
                        fitted = Some(bytes);
                        if mid == 95 { break; }
                        lo = mid + 1;
                    } else {
                        if smallest.as_ref().map(|s| bytes.len() < s.len()).unwrap_or(true) {
                            smallest = Some(bytes);
                        }
                        if mid == 5 { break; }
                        hi = mid - 1;
                    }
                }
            }
            if let Some(bytes) = fitted { return Ok((bytes, None)); }
        } else {
            let bytes = encode_bytes(&cur, ext, opts.quality, bg)?;
            if (bytes.len() as u64) <= target { return Ok((bytes, None)); }
            if smallest.as_ref().map(|s| bytes.len() < s.len()).unwrap_or(true) {
                smallest = Some(bytes);
            }
        }
        let (w, h) = cur.dimensions();
        if w <= 16 || h <= 16 { break; }
        let over = smallest.as_ref().map(|s| s.len() as f64).unwrap_or(target as f64 * 2.0);
        let factor = ((target as f64 / over).sqrt() * 0.92).clamp(0.45, 0.9);
        let nw = ((w as f64 * factor).round() as u32).max(1);
        let nh = ((h as f64 * factor).round() as u32).max(1);
        if nw == w && nh == h { break; }
        cur = image::DynamicImage::ImageRgba8(cur)
            .resize_exact(nw, nh, image::imageops::FilterType::Lanczos3)
            .to_rgba8();
    }
    match smallest {
        Some(bytes) => {
            let kb = bytes.len() / 1024;
            Ok((bytes, Some(format!("target {} KB not reached, saved at {kb} KB", opts.target_kb))))
        }
        None => err("encode failed"),
    }
}

// ------------------------------------------------------------- convert ----

pub fn convert_one(src: &str, dest: &Path, opts: &ResizeOpts, index: usize) -> R<String> {
    Ok(convert_one_note(src, dest, opts, index)?.0)
}

/// Like convert_one, plus an optional warning (e.g. target size not reached).
pub fn convert_one_note(src: &str, dest: &Path, opts: &ResizeOpts, index: usize) -> R<(String, Option<String>)> {
    let s = expand_home(src);
    if let Some(parent) = dest.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
    // Never overwrite the source itself, even if overwrite=true and names collide.
    let final_dest;
    let dest = if dest == s.as_path() {
        final_dest = unique_dest(dest.parent().unwrap_or(Path::new(".")), &out_name(&s, opts, index)?);
        &final_dest
    } else { dest };

    let orientation = exif_orientation(&s);
    let img = decode_limited(&s, opts.max_memory_mb)?;
    let img = apply_orientation(img, orientation);
    let (ow, oh) = (img.width(), img.height());

    // Center crop (exact mode crops to the exact ratio first).
    let img = if opts.mode == "exact" && opts.value > 0 && opts.value2 > 0 {
        let (x, y, cw, ch) = crop_rect(ow, oh, opts.value, opts.value2);
        if (cw, ch) != (ow, oh) { img.crop_imm(x, y, cw, ch) } else { img }
    } else if opts.crop_w > 0 && opts.crop_h > 0 {
        let (x, y, cw, ch) = crop_rect(ow, oh, opts.crop_w, opts.crop_h);
        if (cw, ch) != (ow, oh) { img.crop_imm(x, y, cw, ch) } else { img }
    } else { img };

    let (tw, th) = target_size(ow, oh, opts);
    let img = if (tw, th) != (img.width(), img.height()) {
        img.resize_exact(tw, th, image::imageops::FilterType::Lanczos3)
    } else { img };

    // Keep alpha all the way; only JPG/BMP flatten (onto opts.bg).
    let mut rgba = img.to_rgba8();
    if !opts.watermark.trim().is_empty() { draw_watermark(&mut rgba, opts); }

    let ext = dest.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let (bytes, warning) = encode_target(&rgba, &ext, opts)?;

    // Write via a temp file in the same folder, then rename: a failed or
    // cancelled convert never leaves a half-written output behind.
    let tmp = dest.with_file_name(format!(
        ".{}.tmp-{}-{}", dest.file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default(),
        std::process::id(), index));
    if let Err(e) = fs::write(&tmp, &bytes) {
        let _ = fs::remove_file(&tmp);
        return err(e.to_string());
    }
    if let Err(e) = fs::rename(&tmp, dest) {
        let _ = fs::remove_file(&tmp);
        return err(e.to_string());
    }
    Ok((dest.to_string_lossy().into_owned(), warning))
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct BatchResult {
    pub done: usize, pub failed: usize, pub cancelled: bool,
    pub errors: Vec<String>, pub outputs: Vec<String>,
    pub warnings: Vec<String>, pub workers_used: usize,
}

/// Parallel batch convert. Output names are assigned up front (sequentially)
/// so workers can never race onto the same file — even with overwrite=true,
/// two sources in one batch get different names, and a source file itself is
/// never overwritten. Progress is called with the real finished count.
pub fn convert_batch(items: &[ImageItem], opts: &ResizeOpts, cancel: &AtomicBool,
                     progress: impl FnMut(usize, usize, &str) + Send) -> BatchResult {
    let plans = plan(items, opts);
    let total = plans.len();
    let workers = worker_count(items, opts);
    let mut res = BatchResult { workers_used: workers, ..Default::default() };
    if total == 0 { return res; }

    // Assign final destinations before any worker starts.
    let mut dests: Vec<PathBuf> = Vec::with_capacity(total);
    let mut used: HashSet<String> = HashSet::new();
    for p in &plans {
        let mut dest = PathBuf::from(&p.dest);
        let clash = dest.to_string_lossy() == p.src
            || used.contains(&p.dest)
            || (!opts.overwrite && dest.exists());
        if clash {
            if let Some(parent) = dest.parent() {
                let stem = Path::new(&p.dest_name).file_stem()
                    .map(|x| x.to_string_lossy().into_owned()).unwrap_or_else(|| "image".into());
                let ext = Path::new(&p.dest_name).extension()
                    .map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
                for n in 2..100000 {
                    let cand = if ext.is_empty() { parent.join(format!("{stem} ({n})")) }
                               else { parent.join(format!("{stem} ({n}).{ext}")) };
                    let key = cand.to_string_lossy().into_owned();
                    if key != p.src && !used.contains(&key) && (opts.overwrite || !cand.exists()) {
                        dest = cand;
                        break;
                    }
                }
            }
        }
        used.insert(dest.to_string_lossy().into_owned());
        dests.push(dest);
    }

    let progress = Mutex::new(progress);
    let next = AtomicUsize::new(0);
    let finished = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, Result<(String, Option<String>), String>)>> = Mutex::new(Vec::new());
    if let Ok(mut cb) = progress.lock() { cb(0, total, &plans[0].name); }

    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                if cancel.load(Ordering::Relaxed) { break; }
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= total { break; }
                let r = convert_one_note(&plans[i].src, &dests[i], opts, i);
                if let Ok(mut all) = results.lock() { all.push((i, r)); }
                let done = finished.fetch_add(1, Ordering::Relaxed) + 1;
                if let Ok(mut cb) = progress.lock() { cb(done, total, &plans[i].name); }
            });
        }
    });

    let mut all = results.into_inner().unwrap_or_default();
    all.sort_by_key(|(i, _)| *i);
    res.cancelled = cancel.load(Ordering::Relaxed) && all.len() < total;
    for (i, r) in all {
        match r {
            Ok((out, warning)) => {
                res.outputs.push(out);
                res.done += 1;
                if let Some(w) = warning { res.warnings.push(format!("{}: {w}", plans[i].name)); }
            }
            Err(e) => { res.failed += 1; res.errors.push(format!("{}: {e}", plans[i].name)); }
        }
    }
    res
}

// ---------------------------------------------------------- thumbnails ----

fn thumb_cache_dir() -> PathBuf {
    if let Ok(d) = std::env::var("OMARESIZER_CACHE_DIR") {
        if !d.trim().is_empty() { return PathBuf::from(d); }
    }
    if let Ok(x) = std::env::var("XDG_CACHE_HOME") {
        if !x.trim().is_empty() { return PathBuf::from(x).join("omaresizer").join("thumbs"); }
    }
    expand_home("~/.cache/omaresizer/thumbs")
}

fn fnv1a(parts: &[&[u8]]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for &b in *part {
            hash ^= b as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Drop oldest cached thumbnails until the cache is under max_bytes.
pub fn prune_thumb_cache(max_bytes: u64) -> usize {
    let dir = thumb_cache_dir();
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = Vec::new();
    let mut total: u64 = 0;
    if let Ok(rd) = fs::read_dir(&dir) {
        for e in rd.flatten() {
            if let Ok(md) = e.metadata() {
                if md.is_file() {
                    total += md.len();
                    files.push((md.modified().unwrap_or(std::time::UNIX_EPOCH), md.len(), e.path()));
                }
            }
        }
    }
    if total <= max_bytes { return 0; }
    files.sort_by_key(|(t, _, _)| *t);
    let mut removed = 0;
    for (_, len, path) in files {
        if total <= max_bytes { break; }
        if fs::remove_file(&path).is_ok() { total -= len; removed += 1; }
    }
    removed
}

static THUMB_WRITES: AtomicUsize = AtomicUsize::new(0);

/// Small PNG data-url thumbnail for list preview, with a disk cache keyed by
/// path + mtime + size (a changed file gets a fresh thumbnail). EXIF
/// orientation and transparency are preserved. Cache capped at 256 MB.
pub fn thumbnail(path: &str, max: u32) -> R<String> {
    thumbnail_capped(path, max, 1024)
}

pub fn thumbnail_capped(path: &str, max: u32, max_memory_mb: u32) -> R<String> {
    use base64::Engine;
    let p = expand_home(path);
    let max = max.max(16);
    let md = fs::metadata(&p).map_err(|e| e.to_string())?;
    let mtime = md.modified().ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| format!("{}.{}", d.as_secs(), d.subsec_nanos()))
        .unwrap_or_default();
    let key = fnv1a(&[p.to_string_lossy().as_bytes(), mtime.as_bytes(),
                      md.len().to_string().as_bytes(), max.to_string().as_bytes()]);
    let cache_file = thumb_cache_dir().join(format!("{key:016x}.png"));
    if let Ok(bytes) = fs::read(&cache_file) {
        if !bytes.is_empty() {
            return Ok(format!("data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(&bytes)));
        }
    }
    let orientation = exif_orientation(&p);
    let img = decode_limited(&p, max_memory_mb)?;
    let img = apply_orientation(img, orientation);
    let thumb = img.thumbnail(max, max).to_rgba8();
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        use image::ImageEncoder;
        image::codecs::png::PngEncoder::new(&mut buf)
            .write_image(thumb.as_raw(), thumb.width(), thumb.height(),
                         image::ExtendedColorType::Rgba8)
            .map_err(|e| e.to_string())?;
    }
    let bytes = buf.into_inner();
    if let Some(dir) = cache_file.parent() {
        if fs::create_dir_all(dir).is_ok() {
            let tmp = dir.join(format!(".{key:016x}.tmp-{}", std::process::id()));
            if fs::write(&tmp, &bytes).is_ok() {
                let _ = fs::rename(&tmp, &cache_file);
            }
            // Prune occasionally, not on every thumbnail.
            if THUMB_WRITES.fetch_add(1, Ordering::Relaxed) % 64 == 63 {
                prune_thumb_cache(256 * 1024 * 1024);
            }
        }
    }
    Ok(format!("data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&bytes)))
}
/// 5x7 bitmap glyphs for watermark text (ASCII letters/digits/punct).
fn glyph(c: char) -> Option<[u8; 7]> {
    // Each row is 5 bits, MSB = leftmost pixel.
    Some(match c.to_ascii_uppercase() {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x0A, 0x04, 0x04, 0x04, 0x0A, 0x11],
        'Y' => [0x11, 0x0A, 0x04, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x0E, 0x11, 0x01, 0x06, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        ' ' => [0, 0, 0, 0, 0, 0, 0],
        '-' => [0, 0, 0, 0x1F, 0, 0, 0],
        '_' => [0, 0, 0, 0, 0, 0, 0x1F],
        '.' => [0, 0, 0, 0, 0, 0x0C, 0x0C],
        '@' => [0x0E, 0x11, 0x17, 0x15, 0x17, 0x10, 0x0E],
        '/' => [0x01, 0x01, 0x02, 0x04, 0x08, 0x10, 0x10],
        _ => return None,
    })
}

/// Draw watermark text on a translucent plate. Position is a 9-anchor code
/// (tl tc tr / ml mc mr / bl bc br), opacity 0..=100, size is a percent of
/// the auto size, color white = white text on dark plate, black = reverse.
/// Alpha is preserved: fully transparent pixels stay transparent.
fn draw_watermark(img: &mut image::RgbaImage, opts: &ResizeOpts) {
    let text: String = opts.watermark.trim().chars()
        .filter(|c| glyph(*c).is_some())
        .take(48)
        .collect();
    if text.trim().is_empty() || opts.wm_opacity == 0 { return; }
    let (w, h) = img.dimensions();
    let opacity = (opts.wm_opacity.min(100) as f32) / 100.0;
    let size_pct = opts.wm_size.clamp(25, 400) as f32 / 100.0;
    let mut scale = (((w / 320).max(2)).min(8) as f32 * size_pct).round().max(1.0) as u32;
    let (text_rgb, plate_rgb): ([u8; 3], [u8; 3]) = if opts.wm_color == "black" {
        ([0, 0, 0], [255, 255, 255])
    } else {
        ([255, 255, 255], [0, 0, 0])
    };
    // Shrink until the plate fits (small images / big size setting).
    let (box_w, box_h, pad, char_w) = loop {
        let char_w = 6 * scale;
        let pad = 6 * scale / 2 + 4;
        let box_w = char_w * text.chars().count() as u32 + pad * 2;
        let box_h = 7 * scale + pad * 2;
        if (box_w + 16 < w && box_h + 16 < h) || scale <= 1 {
            break (box_w, box_h, pad, char_w);
        }
        scale -= 1;
    };
    if box_w + 8 >= w || box_h + 8 >= h { return; }
    let margin = 12u32.min(w / 4).min(h / 4);
    let pos = opts.wm_position.as_str();
    let x0 = match pos { "tl" | "ml" | "bl" => margin,
                         "tc" | "mc" | "bc" => (w - box_w) / 2,
                         _ => w - box_w - margin };
    let y0 = match pos { "tl" | "tc" | "tr" => margin,
                         "ml" | "mc" | "mr" => (h - box_h) / 2,
                         _ => h - box_h - margin };
    let blend = |px: &mut image::Rgba<u8>, rgb: [u8; 3], alpha: f32| {
        let a = alpha * (px.0[3] as f32 / 255.0);
        if a <= 0.0 { return; }
        for c in 0..3 {
            px.0[c] = (rgb[c] as f32 * a + px.0[c] as f32 * (1.0 - a)).round() as u8;
        }
    };
    for y in y0..y0 + box_h {
        for x in x0..x0 + box_w {
            blend(img.get_pixel_mut(x, y), plate_rgb, 0.55 * opacity);
        }
    }
    for (ci, c) in text.chars().enumerate() {
        let rows = glyph(c).unwrap();
        for (ry, row) in rows.iter().enumerate() {
            for rx in 0..5u32 {
                if row & (0x10 >> rx) == 0 { continue; }
                for dy in 0..scale {
                    for dx in 0..scale {
                        let x = x0 + pad + ci as u32 * char_w + rx * scale + dx;
                        let y = y0 + pad + ry as u32 * scale + dy;
                        if x < w && y < h {
                            blend(img.get_pixel_mut(x, y), text_rgb, opacity);
                        }
                    }
                }
            }
        }
    }
}
