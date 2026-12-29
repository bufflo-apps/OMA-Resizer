use omaresizer_core as core;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

static JOB_CANCEL: AtomicBool = AtomicBool::new(false);
static JOB_DONE: AtomicU64 = AtomicU64::new(0);
static JOB_TOTAL: AtomicU64 = AtomicU64::new(0);
static JOB_CURRENT: Mutex<String> = Mutex::new(String::new());

#[derive(Serialize)]
struct JobStatus { done: u64, total: u64, current: String, cancelled: bool }

#[tauri::command]
fn job_status() -> JobStatus {
    JobStatus { done: JOB_DONE.load(Ordering::Relaxed), total: JOB_TOTAL.load(Ordering::Relaxed),
        current: JOB_CURRENT.lock().map(|c| c.clone()).unwrap_or_default(),
        cancelled: JOB_CANCEL.load(Ordering::Relaxed) }
}
#[tauri::command]
fn cancel_job() { JOB_CANCEL.store(true, Ordering::Relaxed); }

#[tauri::command]
async fn collect_paths(paths: Vec<String>, recursive: bool) -> Vec<core::ImageItem> {
    tauri::async_runtime::spawn_blocking(move || core::collect(&paths, recursive)).await.unwrap_or_default()
}
#[tauri::command]
fn plan_items(items: Vec<core::ImageItem>, opts: core::ResizeOpts) -> Vec<core::PlanItem> {
    core::plan(&items, &opts)
}
#[tauri::command]
async fn convert_items(items: Vec<core::ImageItem>, opts: core::ResizeOpts) -> Result<core::BatchResult, String> {
    JOB_CANCEL.store(false, Ordering::Relaxed);
    JOB_DONE.store(0, Ordering::Relaxed);
    JOB_TOTAL.store(items.len() as u64, Ordering::Relaxed);
    tauri::async_runtime::spawn_blocking(move || {
        core::convert_batch(&items, &opts, &JOB_CANCEL, |done, total, name| {
            JOB_DONE.store(done as u64, Ordering::Relaxed);
            JOB_TOTAL.store(total as u64, Ordering::Relaxed);
            if let Ok(mut c) = JOB_CURRENT.lock() { *c = name.to_string(); }
        })
    }).await.map_err(|e| e.to_string())
}
#[tauri::command]
async fn thumbnail(path: String, max_memory_mb: Option<u32>) -> Result<String, String> {
    let cap = max_memory_mb.unwrap_or(1024);
    tauri::async_runtime::spawn_blocking(move || core::thumbnail_capped(&path, 160, cap))
        .await.map_err(|e| e.to_string())?
}
#[tauri::command]
fn home_dir() -> String { std::env::var("HOME").unwrap_or_default() }
#[tauri::command]
fn open_path(path: String) -> Result<(), String> {
    std::process::Command::new("xdg-open").arg(&path).spawn().map(|_| ()).map_err(|e| e.to_string())
}

pub fn run() {
    // Keep the thumbnail disk cache under its 256 MB cap from the start.
    std::thread::spawn(|| { core::prune_thumb_cache(256 * 1024 * 1024); });
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![job_status, cancel_job, collect_paths, plan_items, convert_items, thumbnail, home_dir, open_path])
        .run(tauri::generate_context!())
        .expect("error while running OMA-Resizer");
}
