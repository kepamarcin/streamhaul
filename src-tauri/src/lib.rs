mod db;
mod download;
mod engine;

use db::Db;
use download::DownloadOpts;
use tauri::{AppHandle, Manager};

#[tauri::command]
async fn start_downloads(app: AppHandle, opts: DownloadOpts) -> Result<(), String> {
    // upewnij się, że katalog docelowy istnieje
    if let Err(e) = std::fs::create_dir_all(&opts.output_dir) {
        return Err(format!("nie mogę utworzyć katalogu: {e}"));
    }
    // odpal w tle, by nie blokować UI
    tauri::async_runtime::spawn(async move {
        download::process(app, opts).await;
    });
    Ok(())
}

#[tauri::command]
fn get_history(db: tauri::State<Db>) -> Result<Vec<db::Record>, String> {
    db.history(500).map_err(|e| e.to_string())
}

#[tauri::command]
fn remove_download(db: tauri::State<Db>, id: i64, delete_file: bool) -> Result<(), String> {
    db.remove(id, delete_file).map_err(|e| e.to_string())
}

#[tauri::command]
fn default_output_dir(app: AppHandle) -> String {
    engine::default_output_dir(&app)
}

#[tauri::command]
async fn ytdlp_version(app: AppHandle) -> Result<String, String> {
    engine::ytdlp_version(&app).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn update_ytdlp(app: AppHandle, channel: String) -> Result<String, String> {
    engine::update_ytdlp(&app, &channel).await.map_err(|e| e.to_string())
}

#[tauri::command]
fn open_in_folder(app: AppHandle, path: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    // pokaż plik w eksploratorze (zaznaczony)
    let parent = std::path::Path::new(&path)
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or(path.clone());
    app.opener()
        .open_path(parent, None::<&str>)
        .map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            // baza obok aplikacji (lub w app_data jako fallback)
            let bin = engine::bin_dir(app.handle())?;
            let db_path = bin
                .parent()
                .unwrap_or(&bin)
                .join("registry.sqlite");
            let database = Db::open(&db_path)?;
            app.manage(database);

            // domyślny folder pobrań w katalogu głównym aplikacji (<app>/downloads)
            let _ = std::fs::create_dir_all(engine::default_output_dir(app.handle()));

            // bootstrap silnika (yt-dlp + ffmpeg) w tle przy pierwszym starcie
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = engine::ensure_engines(&handle).await {
                    eprintln!("bootstrap silnika nieudany: {e}");
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            start_downloads,
            get_history,
            remove_download,
            default_output_dir,
            ytdlp_version,
            update_ytdlp,
            open_in_folder,
        ])
        .run(tauri::generate_context!())
        .expect("błąd uruchomienia aplikacji Tauri");
}
