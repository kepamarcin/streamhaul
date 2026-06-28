use std::path::PathBuf;
use std::process::Stdio;
use tauri::{AppHandle, Manager};
use tokio::process::Command;

/// Katalog z binariami silnika: <katalog_aplikacji>/bin
pub fn bin_dir(app: &AppHandle) -> anyhow::Result<PathBuf> {
    // obok pliku .exe (przenośnie), z fallbackiem do katalogu danych aplikacji
    let dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .map(|p| p.join("bin"))
        .or_else(|| app.path().app_data_dir().ok().map(|p| p.join("bin")))
        .ok_or_else(|| anyhow::anyhow!("nie mogę ustalić katalogu bin"))?;
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Nazwa pliku wykonywalnego yt-dlp na bieżącej platformie.
fn ytdlp_name() -> &'static str {
    if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" }
}

/// Nazwa pliku wykonywalnego ffmpeg na bieżącej platformie.
fn ffmpeg_name() -> &'static str {
    if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" }
}

/// Nazwa pliku wykonywalnego aria2c na bieżącej platformie.
fn aria2c_name() -> &'static str {
    if cfg!(windows) { "aria2c.exe" } else { "aria2c" }
}

pub fn ytdlp_path(app: &AppHandle) -> anyhow::Result<PathBuf> {
    let p = bin_dir(app)?.join(ytdlp_name());
    if !p.exists() {
        anyhow::bail!("Brak yt-dlp. Uruchom bootstrap (ensure_engines).");
    }
    Ok(p)
}

pub fn aria2c_available(app: &AppHandle) -> bool {
    bin_dir(app).map(|d| d.join(aria2c_name()).exists()).unwrap_or(false)
        || which("aria2c")
}

fn which(bin: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| {
            std::env::split_paths(&paths).any(|dir| {
                dir.join(format!("{bin}.exe")).exists() || dir.join(bin).exists()
            })
        })
        .unwrap_or(false)
}

/// Wersja yt-dlp (do wyświetlenia w UI).
pub async fn ytdlp_version(app: &AppHandle) -> anyhow::Result<String> {
    let p = ytdlp_path(app)?;
    let mut cmd = Command::new(&p);
    cmd.arg("--version").stdout(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    let out = cmd.output().await?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Aktualizacja yt-dlp z poziomu UI.
/// channel: "stable" (yt-dlp -U) lub "nightly" (--update-to nightly).
pub async fn update_ytdlp(app: &AppHandle, channel: &str) -> anyhow::Result<String> {
    let p = ytdlp_path(app)?;
    let mut cmd = Command::new(&p);
    if channel == "nightly" {
        cmd.arg("--update-to").arg("nightly");
    } else {
        cmd.arg("-U");
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    let out = cmd.output().await?;
    let txt = String::from_utf8_lossy(&out.stdout);
    Ok(txt.lines().last().unwrap_or("zaktualizowano").trim().to_string())
}

/// Bootstrap: pobiera yt-dlp.exe i ffmpeg.exe przy pierwszym uruchomieniu,
/// dzięki czemu plik dystrybucyjny aplikacji pozostaje malutki.
pub async fn ensure_engines(app: &AppHandle) -> anyhow::Result<()> {
    let dir = bin_dir(app)?;

    // --- yt-dlp: pojedynczy plik z najnowszego rele5asu na GitHubie ---
    let ytdlp = dir.join(ytdlp_name());
    if !ytdlp.exists() {
        download_file(
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe",
            &ytdlp,
        )
        .await?;
    }

    // --- ffmpeg: niezbędny do łączenia wideo+audio i do mp3 ---
    let ffmpeg = dir.join(ffmpeg_name());
    if !ffmpeg.exists() {
        // build BtbN (essentials) - zip, z którego wyciągamy ffmpeg.exe
        let url = "https://github.com/BtbN/FFmpeg-Builds/releases/latest/download/ffmpeg-master-latest-win64-gpl.zip";
        let tmp = dir.join("ffmpeg.zip");
        download_file(url, &tmp).await?;
        extract_ffmpeg(&tmp, &ffmpeg)?;
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(())
}

async fn download_file(url: &str, dest: &PathBuf) -> anyhow::Result<()> {
    let resp = reqwest::get(url).await?.error_for_status()?;
    let bytes = resp.bytes().await?;
    std::fs::write(dest, &bytes)?;
    Ok(())
}

/// Wyciąga ffmpeg.exe z zipa BtbN (ścieżka typu ffmpeg-*/bin/ffmpeg.exe).
fn extract_ffmpeg(zip_path: &PathBuf, dest: &PathBuf) -> anyhow::Result<()> {
    let file = std::fs::File::open(zip_path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let name = entry.name().to_string();
        if name.ends_with("bin/ffmpeg.exe") {
            let mut out = std::fs::File::create(dest)?;
            std::io::copy(&mut entry, &mut out)?;
            return Ok(());
        }
    }
    anyhow::bail!("nie znaleziono ffmpeg.exe w archiwum")
}

/// Domyślny katalog zapisu: <katalog_aplikacji>/downloads
pub fn default_output_dir(_app: &AppHandle) -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.join("downloads")))
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "./downloads".to_string())
}
