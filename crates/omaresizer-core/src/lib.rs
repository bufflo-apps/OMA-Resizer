//! OMA-Resizer core: collect images, plan output names/sizes, batch convert.
//! Watermark glyph code reused from OMA-View batch convert.
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub type R<T> = Result<T, String>;
fn err<T>(m: impl Into<String>) -> R<T> { Err(m.into()) }

pub fn expand_home(p: &str) -> PathBuf {
    if let Some(rest) = p.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") { return PathBuf::from(home).join(rest); }
    }
    if p == "~" { if let Ok(home) = std::env::var("HOME") { return PathBuf::from(home); } }
    PathBuf::from(p)
}

pub const IMAGE_EXTS: &[&str] = &["jpg","jpeg","png","gif","webp","bmp"];
pub fn is_image(p: &Path) -> bool {
    p.extension().map(|e| IMAGE_EXTS.contains(&e.to_string_lossy().to_ascii_lowercase().as_str())).unwrap_or(false)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ImageItem { pub path: String, pub name: String, pub dir: String, pub size: u64, pub width: u32, pub height: u32 }

fn item_of(p: &Path) -> Option<ImageItem> {
    let md = fs::metadata(p).ok()?;
    let (w,h) = image::image_dimensions(p).unwrap_or((0,0));
    Some(ImageItem{ path:p.to_string_lossy().into_owned(),
        name:p.file_name().map(|x|x.to_string_lossy().into_owned()).unwrap_or_default(),
        dir:p.parent().map(|x|x.to_string_lossy().into_owned()).unwrap_or_default(),
        size:md.len(), width:w, height:h })
}

/// Add files and/or folders. Folders scanned, sub-folders when `recursive`.
/// Duplicates (same canonical-ish path string) are dropped, order kept.
pub fn collect(paths: &[String], recursive: bool) -> Vec<ImageItem> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    let mut stack: Vec<PathBuf> = paths.iter().map(|p| expand_home(p)).collect();
    stack.reverse();
    // process in given order: use queue-like Vec
    let mut queue: Vec<PathBuf> = paths.iter().map(|p| expand_home(p)).collect();
    let _ = stack;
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
                    if seen.insert(key) { if let Some(it)=item_of(&e){ out.push(it); } }
                }
            }
        } else if p.is_file() && is_image(&p) {
            let key = p.to_string_lossy().into_owned();
            if seen.insert(key) { if let Some(it)=item_of(&p){ out.push(it); } }
        }
    }
    out
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct ResizeOpts {
    /// "long" | "width" | "height" | "percent" | "none"
    pub mode: String,
    pub value: u32,          // px for long/width/height, percent for percent
    pub allow_upscale: bool,
    pub format: String,      // jpg|png|webp|"" keep
    pub quality: u8,
    pub watermark: String,
    pub prefix: String,
    pub suffix: String,
    pub number: bool,        // append _001 numbering
    pub number_start: u32,
    pub dest_dir: String,    // "" = same folder as source
    pub overwrite: bool,     // default false
}
impl Default for ResizeOpts {
    fn default() -> Self { Self{ mode:"long".into(), value:1920, allow_upscale:false,
        format:"jpg".into(), quality:88, watermark:String::new(), prefix:String::new(),
        suffix:String::new(), number:false, number_start:1, dest_dir:String::new(), overwrite:false } }
}

/// Target size for one image. Pure.
pub fn target_size(w: u32, h: u32, opts: &ResizeOpts) -> (u32,u32) {
    if w==0 || h==0 || opts.value==0 { return (w,h); }
    let scale = match opts.mode.as_str() {
        "long" => opts.value as f64 / w.max(h) as f64,
        "width" => opts.value as f64 / w as f64,
        "height" => opts.value as f64 / h as f64,
        "percent" => opts.value as f64 / 100.0,
        _ => 1.0,
    };
    let scale = if !opts.allow_upscale && scale > 1.0 { 1.0 } else { scale };
    if (scale-1.0).abs() < f64::EPSILON { return (w,h); }
    (((w as f64*scale).round() as u32).max(1), ((h as f64*scale).round() as u32).max(1))
}

pub fn out_ext(src: &Path, opts: &ResizeOpts) -> R<String> {
    let fmt = if opts.format.trim().is_empty() {
        src.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_else(|| "jpg".into())
    } else { opts.format.trim().to_ascii_lowercase() };
    Ok(match fmt.as_str() {
        "jpg"|"jpeg" => "jpg".into(), "png" => "png".into(), "webp" => "webp".into(),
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
    items.iter().enumerate().map(|(i,it)| {
        let src = PathBuf::from(&it.path);
        let dest_dir = if opts.dest_dir.trim().is_empty() {
            src.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."))
        } else { expand_home(opts.dest_dir.trim()) };
        let name = out_name(&src, opts, i).unwrap_or_else(|_| it.name.clone());
        let dest = if opts.overwrite { dest_dir.join(&name) } else { unique_dest(&dest_dir, &name) };
        let (ow,oh) = target_size(it.width, it.height, opts);
        PlanItem{ src:it.path.clone(), name:it.name.clone(),
            dest_name:dest.file_name().map(|x|x.to_string_lossy().into_owned()).unwrap_or(name),
            dest:dest.to_string_lossy().into_owned(), width:it.width, height:it.height,
            out_width:ow, out_height:oh, size:it.size }
    }).collect()
}

pub fn convert_one(src: &str, dest: &Path, opts: &ResizeOpts, index: usize) -> R<String> {
    let s = expand_home(src);
    if let Some(parent) = dest.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
    // Never overwrite the source itself, even if overwrite=true and names collide.
    let final_dest;
    let dest = if dest == s.as_path() {
        final_dest = unique_dest(dest.parent().unwrap_or(Path::new(".")), &out_name(&s, opts, index)?);
        &final_dest
    } else { dest };
    let mut img = image::open(&s).map_err(|e| e.to_string())?;
    let (tw,th) = target_size(img.width(), img.height(), opts);
    if (tw,th) != (img.width(), img.height()) {
        img = img.resize_exact(tw, th, image::imageops::FilterType::Lanczos3);
    }
    let mut rgb = img.to_rgb8();
    if !opts.watermark.trim().is_empty() { draw_watermark(&mut rgb, opts.watermark.trim()); }
    let ext = dest.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "jpg"|"jpeg" => {
            let file = fs::File::create(dest).map_err(|e| e.to_string())?;
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(
                std::io::BufWriter::new(file), opts.quality.clamp(1,100));
            enc.encode_image(&rgb).map_err(|e| e.to_string())?;
        }
        _ => { rgb.save(dest).map_err(|e| e.to_string())?; }
    }
    Ok(dest.to_string_lossy().into_owned())
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct BatchResult { pub done: usize, pub failed: usize, pub cancelled: bool, pub errors: Vec<String>, pub outputs: Vec<String> }

pub fn convert_batch(items: &[ImageItem], opts: &ResizeOpts, cancel: &AtomicBool,
                     mut progress: impl FnMut(usize, usize, &str)) -> BatchResult {
    let plans = plan(items, opts);
    let total = plans.len();
    let mut res = BatchResult::default();
    // Re-check uniqueness at write time so two same-named sources in one batch
    // (planned before either existed) don't clobber each other.
    let mut used: HashSet<String> = HashSet::new();
    for (i,p) in plans.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) { res.cancelled = true; break; }
        progress(i, total, &p.name);
        let mut dest = PathBuf::from(&p.dest);
        if !opts.overwrite {
            if used.contains(&p.dest) || (dest.exists() && dest.to_string_lossy() != p.src) {
                if let Some(parent) = dest.parent() {
                    dest = unique_dest(parent, &p.dest_name);
                    // unique_dest checks disk; also avoid names used this batch
                    let mut guard = 0;
                    while used.contains(&dest.to_string_lossy().into_owned()) && guard < 1000 {
                        guard += 1;
                        let stem = dest.file_stem().map(|x|x.to_string_lossy().into_owned()).unwrap_or_default();
                        let ext = dest.extension().map(|x|x.to_string_lossy().into_owned()).unwrap_or_default();
                        dest = dest.parent().unwrap().join(format!("{stem} ({guard}).{ext}"));
                    }
                }
            }
        }
        match convert_one(&p.src, &dest, opts, i) {
            Ok(out) => { used.insert(out.clone()); res.outputs.push(out); res.done += 1; }
            Err(e) => { res.failed += 1; res.errors.push(format!("{}: {e}", p.name)); }
        }
        progress(i+1, total, &p.name);
    }
    res
}

/// Small JPEG/PNG data-url thumbnail for list preview.
pub fn thumbnail(path: &str, max: u32) -> R<String> {
    use base64::Engine;
    let img = image::open(expand_home(path)).map_err(|e| e.to_string())?;
    let thumb = img.thumbnail(max.max(16), max.max(16)).to_rgb8();
    let mut buf = std::io::Cursor::new(Vec::new());
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 80);
    enc.encode_image(&thumb).map_err(|e| e.to_string())?;
    Ok(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(buf.into_inner())))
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

/// Draw watermark text bottom-right on a translucent dark plate.
fn draw_watermark(img: &mut image::RgbImage, text: &str) {
    let text: String = text
        .chars()
        .filter(|c| glyph(*c).is_some())
        .take(48)
        .collect();
    if text.trim().is_empty() {
        return;
    }
    let (w, h) = img.dimensions();
    let scale = ((w / 320).max(2)).min(8);
    let char_w = 6 * scale;
    let text_w = char_w * text.chars().count() as u32;
    let text_h = 7 * scale;
    let pad = 6 * scale / 2 + 4;
    let box_w = text_w + pad * 2;
    let box_h = text_h + pad * 2;
    if box_w + 8 >= w || box_h + 8 >= h {
        return;
    }
    let x0 = w - box_w - 12;
    let y0 = h - box_h - 12;
    for y in y0..y0 + box_h {
        for x in x0..x0 + box_w {
            let p = img.get_pixel_mut(x, y);
            p.0 = [
                (p.0[0] as u32 * 45 / 100) as u8,
                (p.0[1] as u32 * 45 / 100) as u8,
                (p.0[2] as u32 * 45 / 100) as u8,
            ];
        }
    }
    for (ci, c) in text.chars().enumerate() {
        let rows = glyph(c).unwrap();
        for (ry, row) in rows.iter().enumerate() {
            for rx in 0..5u32 {
                if row & (0x10 >> rx) == 0 {
                    continue;
                }
                for dy in 0..scale {
                    for dx in 0..scale {
                        let x = x0 + pad + ci as u32 * char_w + rx * scale + dx;
                        let y = y0 + pad + ry as u32 * scale + dy;
                        if x < w && y < h {
                            *img.get_pixel_mut(x, y) = image::Rgb([255, 255, 255]);
                        }
                    }
                }
            }
        }
    }
}

