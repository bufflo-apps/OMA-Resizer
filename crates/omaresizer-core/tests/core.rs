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
    o.format = "tiff".into();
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
