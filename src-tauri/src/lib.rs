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
fn get_logs(db: tauri::State<Db>) -> Result<Vec<db::LogRecord>, String> {
    // retencja: przy każdym odczycie kasujemy wpisy starsze niż 10 dni
    let _ = db.prune_logs(10);
    db.logs(500).map_err(|e| e.to_string())
}

#[tauri::command]
fn clear_logs(db: tauri::State<Db>) -> Result<(), String> {
    db.clear_logs().map_err(|e| e.to_string())
}

#[tauri::command]
async fn debug_info(app: AppHandle) -> Result<serde_json::Value, String> {
    let bin = engine::bin_dir(&app).map_err(|e| e.to_string())?;
    let db_path = bin.parent().unwrap_or(&bin).join("registry.sqlite");
    // wersja deno (runtime JS) — null gdy brak; sygnał dla diagnostyki YouTube
    let deno = engine::deno_version(&app).await;
    Ok(serde_json::json!({
        "binDir": bin.to_string_lossy(),
        "dbPath": db_path.to_string_lossy(),
        "outputDir": engine::default_output_dir(&app),
        "deno": deno,
    }))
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
                    if let Some(db) = handle.try_state::<Db>() {
                        let _ = db.log("error", "bootstrap", &e.to_string(), None);
                    }
                    eprintln!("bootstrap silnika nieudany: {e}");
                }
                // retencja dziennika: skasuj wpisy starsze niż 10 dni
                if let Some(db) = handle.try_state::<Db>() {
                    let _ = db.prune_logs(10);
                }
                // auto-aktualizacja yt-dlp, gdy binarka jest starsza niż 3 dni
                // (YouTube często unieważnia stare wersje -> 403 / niska jakość)
                match engine::auto_update_ytdlp_if_stale(&handle, 3).await {
                    Ok(Some(v)) => {
                        if let Some(db) = handle.try_state::<Db>() {
                            let _ = db.log("info", "yt-dlp",
                                &format!("Auto-aktualizacja yt-dlp na starcie: {v}"), None);
                        }
                    }
                    Ok(None) => {}
                    Err(e) => {
                        if let Some(db) = handle.try_state::<Db>() {
                            let _ = db.log("warn", "yt-dlp",
                                &format!("Auto-aktualizacja yt-dlp nieudana: {e}"), None);
                        }
                    }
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
            get_logs,
            clear_logs,
            debug_info,
        ])
        .run(tauri::generate_context!())
        .expect("błąd uruchomienia aplikacji Tauri");
}
