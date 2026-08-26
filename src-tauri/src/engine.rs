use std::path::PathBuf;
use std::process::Stdio;
use tauri::{AppHandle, Manager};
use tokio::process::Command;

/// Katalog z binariami silnika: <katalog_aplikacji>/bin
pub fn bin_dir(app: &AppHandle) -> anyhow::Result<PathBuf> {
    // Najpierw obok pliku wykonywalnego (przenośnie). Jeśli ten katalog jest tylko
    // do odczytu (np. Linux AppImage montuje exe w squashfs), użyj katalogu danych
    // aplikacji — inaczej bootstrap silnika by się wywalił na EROFS.
    if let Some(exe_bin) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.join("bin")))
    {
        if std::fs::create_dir_all(&exe_bin).is_ok() {
            return Ok(exe_bin);
        }
    }
    let dir = app.path().app_data_dir()?.join("bin");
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

/// Nazwa pliku wykonywalnego deno na bieżącej platformie.
/// deno = runtime JavaScript wymagany przez nowe yt-dlp do ekstrakcji YouTube
/// (rozwiązanie „JS challenge" playera). Bez niego yt-dlp spada na awaryjne
/// formaty HLS/visionos, które potrafią wywalić scalanie ffmpeg
/// (`ERROR: Postprocessing: Stream ... (copy)`).
fn deno_name() -> &'static str {
    if cfg!(windows) { "deno.exe" } else { "deno" }
}

/// URL pobrania yt-dlp dla bieżącego OS.
fn ytdlp_url() -> &'static str {
    if cfg!(target_os = "windows") {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe"
    } else if cfg!(target_os = "macos") {
        // uniwersalna binarka (Intel + Apple Silicon)
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos"
    } else {
        // linux x86_64
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux"
    }
}

/// URL pobrania ffmpeg dla bieżącej pary OS+architektura.
/// Uwaga: dla macOS nie ma oficjalnych statycznych buildów — używamy źródła
/// społecznościowego (osxexperts). URL bywa wersjonowany i może wymagać
/// aktualizacji (patrz README / macos.md, obiekcja #3).
fn ffmpeg_url() -> &'static str {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        "https://github.com/BtbN/FFmpeg-Builds/releases/latest/download/ffmpeg-master-latest-win64-gpl.zip"
    } else if cfg!(all(target_os = "windows", target_arch = "aarch64")) {
        "https://github.com/BtbN/FFmpeg-Builds/releases/latest/download/ffmpeg-master-latest-winarm64-gpl.zip"
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "https://www.osxexperts.net/ffmpeg711arm.zip"
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        // ffmpeg711intel.zip zwrócił 404; aktualna wersja to 8.0 (sprawdzone 2026-06-28)
        "https://www.osxexperts.net/ffmpeg80intel.zip"
    } else {
        // linux x86_64 (BtbN, tar.xz)
        "https://github.com/BtbN/FFmpeg-Builds/releases/latest/download/ffmpeg-master-latest-linux64-gpl.tar.xz"
    }
}

/// URL pobrania deno dla bieżącej pary OS+architektura.
/// Każdy asset to zip z pojedynczym plikiem `deno`/`deno.exe`
/// (nazwy assetów = trójki docelowe Rusta; patrz denoland/deno releases).
fn deno_url() -> &'static str {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip"
    } else if cfg!(all(target_os = "windows", target_arch = "aarch64")) {
        "https://github.com/denoland/deno/releases/latest/download/deno-aarch64-pc-windows-msvc.zip"
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "https://github.com/denoland/deno/releases/latest/download/deno-aarch64-apple-darwin.zip"
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-apple-darwin.zip"
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        "https://github.com/denoland/deno/releases/latest/download/deno-aarch64-unknown-linux-gnu.zip"
    } else {
        // linux x86_64
        "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-unknown-linux-gnu.zip"
    }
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

/// Ścieżka do deno w folderze bin/, o ile plik istnieje.
/// Zwraca None, gdy runtime JS nie jest (jeszcze) pobrany.
pub fn deno_path(app: &AppHandle) -> Option<PathBuf> {
    let p = bin_dir(app).ok()?.join(deno_name());
    if p.exists() { Some(p) } else { None }
}

/// Wersja deno (do diagnostyki). None, gdy brak binarki lub wywołanie zawiodło.
pub async fn deno_version(app: &AppHandle) -> Option<String> {
    let p = deno_path(app)?;
    let mut cmd = Command::new(&p);
    cmd.arg("--version").stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    let out = cmd.output().await.ok()?;
    // `deno --version` zwraca kilka linii; bierzemy pierwszą, np. "deno 2.9.5".
    let txt = String::from_utf8_lossy(&out.stdout);
    txt.lines().next().map(|l| l.trim().to_string())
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

/// Auto-aktualizacja yt-dlp, jeśli binarka jest starsza niż `max_age_days` dni.
/// YouTube często zmienia sygnaturę playera i unieważnia stare wersje yt-dlp
/// (objaw: HTTP 403 albo tylko niska jakość). Odświeżamy więc silnik przy starcie.
/// Zwraca Some(wersja) gdy zaktualizowano, None gdy binarka jest wystarczająco świeża.
pub async fn auto_update_ytdlp_if_stale(
    app: &AppHandle,
    max_age_days: u64,
) -> anyhow::Result<Option<String>> {
    use std::time::{Duration, SystemTime};
    let p = ytdlp_path(app)?;
    let modified = std::fs::metadata(&p)?.modified()?;
    let age = SystemTime::now()
        .duration_since(modified)
        .unwrap_or(Duration::ZERO);
    if age < Duration::from_secs(max_age_days * 24 * 3600) {
        return Ok(None);
    }
    let v = update_ytdlp(app, "stable").await?;
    Ok(Some(v))
}

/// Nadaje plikowi prawa wykonywania na Unix; na Windows nic nie robi.
#[cfg(unix)]
fn make_executable(p: &PathBuf) -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = std::fs::metadata(p)?.permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(p, perms)?;
    Ok(())
}

#[cfg(not(unix))]
fn make_executable(_p: &PathBuf) -> anyhow::Result<()> {
    Ok(())
}

/// Wyciąga jedną binarkę z archiwum zip po nazwie pliku (ostatni segment
/// ścieżki). Używane dla ffmpeg (BtbN: ".../bin/ffmpeg.exe"; osxexperts:
/// "ffmpeg") oraz deno (".../deno.exe").
fn extract_zip_member(zip_path: &PathBuf, dest: &PathBuf, want: &str) -> anyhow::Result<()> {
    let file = std::fs::File::open(zip_path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let name = entry.name().to_string();
        if name.rsplit('/').next() == Some(want) {
            let mut out = std::fs::File::create(dest)?;
            std::io::copy(&mut entry, &mut out)?;
            return Ok(());
        }
    }
    anyhow::bail!("nie znaleziono {want} w archiwum zip")
}

/// Wyciąga binarkę ffmpeg z archiwum tar.xz (BtbN linux: ".../bin/ffmpeg").
fn extract_ffmpeg_tar_xz(archive: &PathBuf, dest: &PathBuf, want: &str) -> anyhow::Result<()> {
    let f = std::fs::File::open(archive)?;
    let mut reader = std::io::BufReader::new(f);
    let mut decompressed: Vec<u8> = Vec::new();
    lzma_rs::xz_decompress(&mut reader, &mut decompressed)?;
    let mut tar = tar::Archive::new(std::io::Cursor::new(decompressed));
    for entry in tar.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        if path.file_name().and_then(|n| n.to_str()) == Some(want) {
            let mut out = std::fs::File::create(dest)?;
            std::io::copy(&mut entry, &mut out)?;
            return Ok(());
        }
    }
    anyhow::bail!("nie znaleziono {want} w archiwum tar.xz")
}

/// Bootstrap: pobiera yt-dlp i ffmpeg przy pierwszym uruchomieniu,
/// dobierając właściwy URL dla bieżącego OS i architektury.
pub async fn ensure_engines(app: &AppHandle) -> anyhow::Result<()> {
    let dir = bin_dir(app)?;

    // --- yt-dlp: pojedynczy plik z najnowszego release'u na GitHubie ---
    let ytdlp = dir.join(ytdlp_name());
    if !ytdlp.exists() {
        download_file(ytdlp_url(), &ytdlp).await?;
        make_executable(&ytdlp)?;
    }

    // --- ffmpeg: niezbędny do łączenia wideo+audio i do mp3 ---
    let ffmpeg = dir.join(ffmpeg_name());
    if !ffmpeg.exists() {
        let url = ffmpeg_url();
        let tmp = dir.join("ffmpeg-download.tmp");
        download_file(url, &tmp).await?;
        if url.ends_with(".tar.xz") {
            extract_ffmpeg_tar_xz(&tmp, &ffmpeg, ffmpeg_name())?;
        } else {
            extract_zip_member(&tmp, &ffmpeg, ffmpeg_name())?;
        }
        make_executable(&ffmpeg)?;
        let _ = std::fs::remove_file(&tmp);
    }

    // --- deno: runtime JS wymagany przez nowe yt-dlp do YouTube ---
    // Best-effort: awaria pobrania deno NIE blokuje bootstrapu (yt-dlp + ffmpeg
    // wystarczają dla stron bez „JS challenge"); status widać w Diagnostyce.
    let deno = dir.join(deno_name());
    if !deno.exists() {
        if let Err(e) = ensure_deno(&dir, &deno).await {
            eprintln!("pobranie deno nieudane (YouTube może zawodzić): {e}");
        }
    }
    Ok(())
}

/// Pobiera i rozpakowuje deno do folderu bin/. Wydzielone, by błąd był
/// „miękki" — patrz komentarz w `ensure_engines`.
async fn ensure_deno(dir: &std::path::Path, deno: &PathBuf) -> anyhow::Result<()> {
    let tmp = dir.join("deno-download.tmp");
    download_file(deno_url(), &tmp).await?;
    let r = extract_zip_member(&tmp, deno, deno_name());
    let _ = std::fs::remove_file(&tmp);
    r?;
    make_executable(deno)?;
    Ok(())
}

async fn download_file(url: &str, dest: &PathBuf) -> anyhow::Result<()> {
    let resp = reqwest::get(url).await?.error_for_status()?;
    let bytes = resp.bytes().await?;
    std::fs::write(dest, &bytes)?;
    Ok(())
}

/// Domyślny katalog zapisu: obok exe jeśli zapisywalny, inaczej systemowy
/// katalog „Pobrane", a w ostateczności katalog danych aplikacji.
pub fn default_output_dir(app: &AppHandle) -> String {
    // Obok exe, jeśli zapisywalny (klasyczny portable install na Windows).
    if let Some(exe_dl) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.join("downloads")))
    {
        if std::fs::create_dir_all(&exe_dl).is_ok() {
            return exe_dl.to_string_lossy().to_string();
        }
    }
    // Inaczej: systemowy katalog „Pobrane", a w ostateczności katalog danych aplikacji.
    if let Ok(d) = app.path().download_dir() {
        return d.to_string_lossy().to_string();
    }
    app.path()
        .app_data_dir()
        .map(|p| p.join("downloads").to_string_lossy().to_string())
        .unwrap_or_else(|_| "./downloads".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_y_sa_https() {
        assert!(ytdlp_url().starts_with("https://"));
        assert!(ffmpeg_url().starts_with("https://"));
    }

    #[test]
    fn nazwy_binariow_pasuja_do_platformy() {
        if cfg!(windows) {
            assert_eq!(ytdlp_name(), "yt-dlp.exe");
            assert_eq!(ffmpeg_name(), "ffmpeg.exe");
        } else {
            assert_eq!(ytdlp_name(), "yt-dlp");
            assert_eq!(ffmpeg_name(), "ffmpeg");
        }
    }
}
