use omaresizer_core::*;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("omaresizer-test-{}-{}", tag, std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}
fn make_png(p: &PathBuf, w: u32, h: u32) {
    image::RgbImage::from_pixel(w, h, image::Rgb([200, 80, 40])).save(p).unwrap();
}

#[test]
fn target_sizes() {
    let mut o = ResizeOpts::default();
    o.mode = "long".into(); o.value = 1000;
    assert_eq!(target_size(4000, 2000, &o), (1000, 500));
    assert_eq!(target_size(500, 250, &o), (500, 250)); // no upscale
    o.allow_upscale = true;
    assert_eq!(target_size(500, 250, &o), (1000, 500));
    o.mode = "width".into(); o.value = 800; o.allow_upscale = false;
    assert_eq!(target_size(1600, 900, &o), (800, 450));
    o.mode = "height".into(); o.value = 450;
    assert_eq!(target_size(1600, 900, &o), (800, 450));
    o.mode = "percent".into(); o.value = 25;
    assert_eq!(target_size(1600, 900, &o), (400, 225));
    o.mode = "none".into();
    assert_eq!(target_size(1600, 900, &o), (1600, 900));
}

#[test]
fn naming_rules() {
    let mut o = ResizeOpts::default();
    o.prefix = "web_".into(); o.suffix = "_small".into(); o.number = true; o.number_start = 7; o.format = "jpg".into();
    assert_eq!(out_name(&PathBuf::from("/x/photo.png"), &o, 0).unwrap(), "web_photo_small_007.jpg");
    assert_eq!(out_name(&PathBuf::from("/x/photo.png"), &o, 2).unwrap(), "web_photo_small_009.jpg");
    o.format = "".into();
    assert_eq!(out_name(&PathBuf::from("/x/photo.PNG"), &o, 0).unwrap(), "web_photo_small_007.png");
    o.format = "tiff".into(); // supported since v4
    assert_eq!(out_name(&PathBuf::from("/x/photo.png"), &o, 0).unwrap(), "web_photo_small_007.tiff");
    o.format = "heic".into();
    assert!(out_name(&PathBuf::from("/x/photo.png"), &o, 0).is_err());
}

#[test]
fn collect_recursive_and_dedup() {
    let d = tmpdir("collect");
    make_png(&d.join("a.png"), 10, 10);
    fs::write(d.join("note.txt"), "x").unwrap();
    let sub = d.join("sub"); fs::create_dir_all(&sub).unwrap();
    make_png(&sub.join("b.png"), 20, 10);
    let flat = collect(&[d.to_string_lossy().into_owned()], false);
    assert_eq!(flat.len(), 1);
    let deep = collect(&[d.to_string_lossy().into_owned(), d.join("a.png").to_string_lossy().into_owned()], true);
    assert_eq!(deep.len(), 2);
    assert!(deep.iter().any(|i| i.name == "b.png" && i.width == 20));
}

#[test]
fn batch_convert_never_overwrites() {
    let d = tmpdir("batch");
    let src = d.join("photo.png"); make_png(&src, 400, 200);
    let before = fs::read(&src).unwrap();
    let items = collect(&[src.to_string_lossy().into_owned()], false);
    let mut o = ResizeOpts::default();
    o.mode = "long".into(); o.value = 100; o.format = "png".into();
    o.watermark = "BUFFLO".into(); o.dest_dir = String::new(); // same folder, same format
    let cancel = AtomicBool::new(false);
    let mut seen = Vec::new();
    let res = convert_batch(&items, &o, &cancel, |done, total, name| seen.push((done, total, name.to_string())));
    assert_eq!(res.done, 1); assert_eq!(res.failed, 0);
    assert_eq!(fs::read(&src).unwrap(), before, "original must be untouched");
    let out = PathBuf::from(&res.outputs[0]);
    assert_ne!(out, src);
    assert_eq!(image::image_dimensions(&out).unwrap(), (100, 50));
    assert!(!seen.is_empty());
    // second run creates another unique file, still no overwrite
    let res2 = convert_batch(&items, &o, &cancel, |_, _, _| {});
    assert_eq!(res2.done, 1);
    assert_ne!(res2.outputs[0], res.outputs[0]);
}

#[test]
fn batch_cancel_and_plan_preview() {
    let d = tmpdir("cancel");
    for n in ["a.png", "b.png"] { make_png(&d.join(n), 100, 100); }
    let items = collect(&[d.to_string_lossy().into_owned()], false);
    let mut o = ResizeOpts::default();
    o.mode = "percent".into(); o.value = 50; o.format = "webp".into();
    o.dest_dir = d.join("out").to_string_lossy().into_owned();
    let plans = plan(&items, &o);
    assert_eq!(plans.len(), 2);
    assert_eq!((plans[0].out_width, plans[0].out_height), (50, 50));
    assert!(plans[0].dest_name.ends_with(".webp"));
    let cancel = AtomicBool::new(true);
    let res = convert_batch(&items, &o, &cancel, |_, _, _| {});
    assert!(res.cancelled); assert_eq!(res.done, 0);
}

// ---------------- v4 ----------------

fn make_rgba_png(p: &PathBuf, w: u32, h: u32) {
    // left half opaque red, right half fully transparent
    let mut img = image::RgbaImage::new(w, h);
    for (x, _y, px) in img.enumerate_pixels_mut() {
        *px = if x < w / 2 { image::Rgba([220, 30, 30, 255]) } else { image::Rgba([0, 0, 0, 0]) };
    }
    img.save(p).unwrap();
}

#[test]
fn v4_crop_and_exact() {
    let mut o = ResizeOpts::default();
    o.mode = "long".into(); o.value = 100; o.crop_w = 1; o.crop_h = 1;
    assert_eq!(target_size(400, 200, &o), (100, 100));
    assert_eq!(crop_rect(400, 200, 16, 9), (22, 0, 355, 200));
    o.mode = "exact".into(); o.value = 320; o.value2 = 180; o.crop_w = 0; o.crop_h = 0;
    assert_eq!(target_size(400, 400, &o), (320, 180));
    let d = tmpdir("exact");
    let src = d.join("a.png"); make_png(&src, 400, 400);
    let items = collect(&[src.to_string_lossy().into_owned()], false);
    o.format = "png".into(); o.dest_dir = d.join("out").to_string_lossy().into_owned();
    let res = convert_batch(&items, &o, &AtomicBool::new(false), |_, _, _| {});
    assert_eq!(res.done, 1, "{:?}", res.errors);
    assert_eq!(image::image_dimensions(&res.outputs[0]).unwrap(), (320, 180));
}

#[test]
fn v4_alpha_preserved_and_flattened() {
    let d = tmpdir("alpha");
    let src = d.join("a.png"); make_rgba_png(&src, 200, 100);
    let items = collect(&[src.to_string_lossy().into_owned()], false);
    let mut o = ResizeOpts::default();
    o.mode = "none".into(); o.dest_dir = d.join("out").to_string_lossy().into_owned();
    o.format = "png".into();
    let res = convert_batch(&items, &o, &AtomicBool::new(false), |_, _, _| {});
    assert_eq!(res.done, 1, "{:?}", res.errors);
    let out = image::open(&res.outputs[0]).unwrap().to_rgba8();
    assert_eq!(out.get_pixel(190, 50).0[3], 0, "PNG must keep transparency");
    assert_eq!(out.get_pixel(10, 50).0[3], 255);
    // JPG flattens onto the chosen background (white default, then black)
    o.format = "jpg".into();
    let res = convert_batch(&items, &o, &AtomicBool::new(false), |_, _, _| {});
    let out = image::open(&res.outputs[0]).unwrap().to_rgb8();
    assert!(out.get_pixel(190, 50).0[0] > 240, "transparent -> white, got {:?}", out.get_pixel(190, 50));
    o.bg = "#000000".into();
    let res = convert_batch(&items, &o, &AtomicBool::new(false), |_, _, _| {});
    let out = image::open(&res.outputs[0]).unwrap().to_rgb8();
    assert!(out.get_pixel(190, 50).0[0] < 15, "transparent -> black bg, got {:?}", out.get_pixel(190, 50));
}

#[test]
fn v4_avif_tiff_output() {
    let d = tmpdir("formats");
    let src = d.join("a.png"); make_rgba_png(&src, 160, 120);
    let items = collect(&[src.to_string_lossy().into_owned()], false);
    let mut o = ResizeOpts::default();
    o.mode = "none".into(); o.dest_dir = d.join("out").to_string_lossy().into_owned();
    o.format = "avif".into(); o.quality = 70;
    let res = convert_batch(&items, &o, &AtomicBool::new(false), |_, _, _| {});
    assert_eq!(res.done, 1, "{:?}", res.errors);
    let bytes = fs::read(&res.outputs[0]).unwrap();
    assert_eq!(&bytes[4..8], b"ftyp");
    assert!(bytes.windows(4).any(|w| w == b"avif"), "AVIF brand missing");
    o.format = "tiff".into();
    let res = convert_batch(&items, &o, &AtomicBool::new(false), |_, _, _| {});
    assert_eq!(res.done, 1, "{:?}", res.errors);
    assert_eq!(image::image_dimensions(&res.outputs[0]).unwrap(), (160, 120));
    // keep-original for tif input, unsupported still errors
    o.format = "".into();
    assert_eq!(out_ext(&PathBuf::from("/x/a.tif"), &o).unwrap(), "tiff");
    assert_eq!(out_ext(&PathBuf::from("/x/a.png"), &o).unwrap(), "png");
}

fn jpeg_with_orientation(path: &PathBuf, w: u32, h: u32, orientation: u16) {
    let img = image::RgbImage::from_pixel(w, h, image::Rgb([40, 120, 200]));
    let mut jpg: Vec<u8> = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 90)
        .encode(&img, w, h, image::ExtendedColorType::Rgb8).unwrap();
    // TIFF blob: II, 42, IFD at 8, 1 entry: tag 0x0112 SHORT count 1 value
    let mut tiff: Vec<u8> = Vec::new();
    tiff.extend_from_slice(b"II");
    tiff.extend_from_slice(&42u16.to_le_bytes());
    tiff.extend_from_slice(&8u32.to_le_bytes());
    tiff.extend_from_slice(&1u16.to_le_bytes());
    tiff.extend_from_slice(&0x0112u16.to_le_bytes());
    tiff.extend_from_slice(&3u16.to_le_bytes());
    tiff.extend_from_slice(&1u32.to_le_bytes());
    tiff.extend_from_slice(&orientation.to_le_bytes());
    tiff.extend_from_slice(&[0, 0]);
    tiff.extend_from_slice(&0u32.to_le_bytes());
    let mut app1: Vec<u8> = Vec::new();
    app1.extend_from_slice(b"Exif\0\0");
    app1.extend_from_slice(&tiff);
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(&jpg[0..2]); // SOI
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&((app1.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(&app1);
    out.extend_from_slice(&jpg[2..]);
    fs::write(path, out).unwrap();
}

#[test]
fn v4_exif_orientation() {
    let d = tmpdir("exif");
    let src = d.join("phone.jpg");
    jpeg_with_orientation(&src, 200, 100, 6); // rotate 90 CW to display
    assert_eq!(exif_orientation(&src), 6);
    let items = collect(&[src.to_string_lossy().into_owned()], false);
    assert_eq!((items[0].width, items[0].height), (100, 200), "list shows upright size");
    let mut o = ResizeOpts::default();
    o.mode = "none".into(); o.format = "png".into();
    o.dest_dir = d.join("out").to_string_lossy().into_owned();
    let res = convert_batch(&items, &o, &AtomicBool::new(false), |_, _, _| {});
    assert_eq!(res.done, 1, "{:?}", res.errors);
    assert_eq!(image::image_dimensions(&res.outputs[0]).unwrap(), (100, 200));
    // orientation 3 keeps dims; plain file defaults to 1
    let src3 = d.join("upside.jpg");
    jpeg_with_orientation(&src3, 200, 100, 3);
    assert_eq!(exif_orientation(&src3), 3);
    let plain = d.join("plain.png"); make_png(&plain, 10, 10);
    assert_eq!(exif_orientation(&plain), 1);
    // pixel-level: orientation 6 moves top-left marker to top-right
    let mut img = image::RgbaImage::from_pixel(4, 2, image::Rgba([0, 0, 0, 255]));
    img.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
    let turned = apply_orientation(image::DynamicImage::ImageRgba8(img), 6).to_rgba8();
    assert_eq!(turned.dimensions(), (2, 4));
    assert_eq!(turned.get_pixel(1, 0).0[0], 255);
}

#[test]
fn v4_target_kb() {
    let d = tmpdir("targetkb");
    // deterministic noise: hard to compress, forces quality search + shrink
    let mut img = image::RgbImage::new(900, 700);
    let mut seed: u32 = 12345;
    for px in img.pixels_mut() {
        seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
        *px = image::Rgb([(seed >> 16) as u8, (seed >> 8) as u8, seed as u8]);
    }
    let src = d.join("noise.png"); img.save(&src).unwrap();
    let items = collect(&[src.to_string_lossy().into_owned()], false);
    let mut o = ResizeOpts::default();
    o.mode = "none".into(); o.format = "jpg".into(); o.target_kb = 40;
    o.dest_dir = d.join("out").to_string_lossy().into_owned();
    let res = convert_batch(&items, &o, &AtomicBool::new(false), |_, _, _| {});
    assert_eq!(res.done, 1, "{:?}", res.errors);
    let len = fs::metadata(&res.outputs[0]).unwrap().len();
    assert!(len <= 40 * 1024, "output {len} bytes over 40 KB target, warnings {:?}", res.warnings);
}

#[test]
fn v4_parallel_same_name_and_workers() {
    let d = tmpdir("parallel");
    let mut paths = Vec::new();
    for i in 0..12 {
        let sub = d.join(format!("s{i}")); fs::create_dir_all(&sub).unwrap();
        let p = sub.join("same.png"); make_png(&p, 300, 200);
        paths.push(p.to_string_lossy().into_owned());
    }
    let items = collect(&paths, false);
    assert_eq!(items.len(), 12);
    let mut o = ResizeOpts::default();
    o.mode = "long".into(); o.value = 100; o.format = "jpg".into();
    o.dest_dir = d.join("out").to_string_lossy().into_owned();
    o.workers = 4; o.overwrite = true; // even overwrite: batch names must not collide
    let res = convert_batch(&items, &o, &AtomicBool::new(false), |_, _, _| {});
    assert_eq!(res.done, 12, "{:?}", res.errors);
    assert!(res.workers_used >= 1 && res.workers_used <= 4);
    let uniq: std::collections::HashSet<_> = res.outputs.iter().collect();
    assert_eq!(uniq.len(), 12, "parallel outputs collided: {:?}", res.outputs);
    for out in &res.outputs { assert!(PathBuf::from(out).exists()); }
}

#[test]
fn v4_memory_cap() {
    let d = tmpdir("memcap");
    let src = d.join("big.png"); make_png(&src, 1000, 1000); // ~8 MB working set
    let items = collect(&[src.to_string_lossy().into_owned()], false);
    let mut o = ResizeOpts::default();
    o.format = "png".into(); o.dest_dir = d.join("out").to_string_lossy().into_owned();
    o.max_memory_mb = 1;
    let res = convert_batch(&items, &o, &AtomicBool::new(false), |_, _, _| {});
    assert_eq!(res.done, 0);
    assert!(res.errors[0].contains("memory cap"), "{:?}", res.errors);
    // worker count shrinks to fit the cap
    o.max_memory_mb = 16; o.workers = 8;
    let many: Vec<_> = (0..8).map(|_| items[0].clone()).collect();
    assert_eq!(worker_count(&many, &o), 2);
    o.max_memory_mb = 0;
    assert!(worker_count(&many, &o) >= 1);
}

#[test]
fn v4_watermark_position_opacity() {
    let d = tmpdir("wm");
    let src = d.join("a.png"); make_png(&src, 800, 600);
    let items = collect(&[src.to_string_lossy().into_owned()], false);
    let mut o = ResizeOpts::default();
    o.mode = "none".into(); o.format = "png".into();
    o.dest_dir = d.join("out").to_string_lossy().into_owned();
    o.watermark = "BUFFLO".into(); o.wm_position = "tl".into(); o.wm_opacity = 100;
    let res = convert_batch(&items, &o, &AtomicBool::new(false), |_, _, _| {});
    let out = image::open(&res.outputs[0]).unwrap().to_rgba8();
    // top-left plate darkens the (200,80,40) base; bottom-right untouched
    assert!(out.get_pixel(14, 14).0[0] < 150, "tl plate missing: {:?}", out.get_pixel(14, 14));
    assert_eq!(out.get_pixel(790, 590).0[0], 200);
    // opacity 0 = no watermark at all
    o.wm_opacity = 0;
    let res = convert_batch(&items, &o, &AtomicBool::new(false), |_, _, _| {});
    let out = image::open(&res.outputs[0]).unwrap().to_rgba8();
    assert_eq!(out.get_pixel(14, 14).0[0], 200);
}

#[test]
fn v4_thumbnail_cache() {
    let d = tmpdir("thumb");
    let cache = d.join("cache");
    std::env::set_var("OMARESIZER_CACHE_DIR", &cache);
    let src = d.join("a.png"); make_rgba_png(&src, 400, 300);
    let t1 = thumbnail(&src.to_string_lossy(), 160).unwrap();
    assert!(t1.starts_with("data:image/png;base64,"));
    let cached: Vec<_> = fs::read_dir(&cache).unwrap().flatten().collect();
    assert_eq!(cached.len(), 1, "one cache file expected");
    let t2 = thumbnail(&src.to_string_lossy(), 160).unwrap();
    assert_eq!(t1, t2);
    // prune to zero removes it
    assert_eq!(prune_thumb_cache(0), 1);
    std::env::remove_var("OMARESIZER_CACHE_DIR");
}
