use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::Stdio;
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use crate::db::Db;
use crate::engine;

/// Zestaw klientów playera używany jako fallback przy błędzie/niskiej jakości.
/// Wartości dryfują w czasie wraz ze zmianami YouTube (patrz README).
const FALLBACK_CLIENTS: &str = "tv,ios,web_safari,mweb";

/// Czy komunikat błędu wygląda na HTTP 403 / brak dostępu — to prawie zawsze
/// znak, że yt-dlp jest przestarzały względem aktualnego YouTube.
fn looks_like_forbidden(msg: &str) -> bool {
    let m = msg.to_lowercase();
    m.contains("403") || m.contains("forbidden")
}

/// Opcje pobierania przekazane z frontendu.
#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DownloadOpts {
    pub urls: Vec<String>,
    pub format: String,    // "mp4" | "mp3" | "webm"
    pub quality: String,   // "best" | "1080" | "720" | "480"
    pub output_dir: String,
    pub concurrency: u32,
    pub use_aria2c: bool,
    pub player_clients: String, // np. "default" lub "web_safari,tv,web"
    pub auto_retry: bool,
}

#[derive(Serialize, Clone)]
struct ProgressEvent {
    id: String,
    percent: Option<f64>,
    speed: Option<String>,
    eta: Option<String>,
}

/// Wynik pojedynczego pobrania (do wykrywania degradacji jakości).
struct Outcome {
    title: Option<String>,
    filepath: Option<String>,
    height: Option<i64>,
    filesize: Option<i64>,
}

/// Mapuje (format, quality) na łańcuch selektora -f z FALLBACKAMI.
/// Klucz odporności: każdy łańcuch kończy się "/b" (best), więc zawsze coś
/// się pobierze, nawet gdy idealny format jest chwilowo niedostępny.
///
/// KLUCZOWE (YouTube): każdy łańcuch zaczyna się od preferencji `[protocol^=https]`
/// (progresywny DASH) PRZED wariantem bez ograniczenia protokołu. Bez tego yt-dlp
/// sortuje najwyżej formaty m3u8/HLS (wyższy bitrate/„Premium") i wybiera je do
/// pobrania — a strumienie HLS potrafią wywalić scalanie ffmpeg
/// (`ERROR: Postprocessing: Stream ... (copy)`), przez co pobranie spada na
/// retry z zapasowym player_client i kończy w niższej jakości (np. 360p).
fn build_format_selector(format: &str, quality: &str) -> (String, Option<&'static str>) {
    let h = match quality {
        "1080" => Some(1080),
        "720" => Some(720),
        "480" => Some(480),
        _ => None, // "best"
    };
    match format {
        "mp3" => ("ba[protocol^=https]/ba/b".to_string(), None),
        "webm" => {
            let sel = match h {
                Some(h) => format!(
                    "bv*[height<={h}][ext=webm][protocol^=https]+ba[ext=webm][protocol^=https]/bv*[height<={h}][ext=webm]+ba[ext=webm]/bv*[height<={h}]+ba/b[height<={h}]/bv*+ba/b"
                ),
                None => "bv*[ext=webm][protocol^=https]+ba[ext=webm][protocol^=https]/bv*[ext=webm]+ba[ext=webm]/bv*+ba/b".to_string(),
            };
            (sel, Some("webm"))
        }
        // mp4 (domyślny)
        _ => {
            let sel = match h {
                Some(h) => format!(
                    "bv*[height<={h}][ext=mp4][protocol^=https]+ba[ext=m4a][protocol^=https]/bv*[height<={h}][ext=mp4]+ba[ext=m4a]/bv*[height<={h}]+ba/b[height<={h}]/bv*+ba/b"
                ),
                None => "bv*[ext=mp4][protocol^=https]+ba[ext=m4a][protocol^=https]/bv*[ext=mp4]+ba[ext=m4a]/bv*+ba/b".to_string(),
            };
            (sel, Some("mp4"))
        }
    }
}

/// Składa pełną listę argumentów yt-dlp dla jednego URL-a.
fn build_args(
    ytdlp_aria2c_available: bool,
    opts: &DownloadOpts,
    url: &str,
    player_clients: &str,
    ffmpeg_dir: &str,
) -> Vec<String> {
    let (selector, merge) = build_format_selector(&opts.format, &opts.quality);
    let out_template = format!("{}/%(title).200B [%(id)s].%(ext)s", opts.output_dir);

    let mut args: Vec<String> = vec![
        // KLUCZOWE (Windows): wymuś UTF-8 na wyjściu yt-dlp. Domyślnie yt-dlp pisze
        // w kodowaniu konsoli (cp1252). Gdy tytuł/ścieżka zawiera znak spoza ASCII
        // (np. „ó"), zapis tej linii na potok tworzony przez Rusta wywala
        // `OSError: [Errno 22] Invalid argument` i całe pobranie kończy się błędem.
        // UTF-8 naprawia crash i jednocześnie eliminuje „mojibake" w tytułach
        // (nasz czytnik po stronie Rusta dekoduje strumień jako UTF-8).
        "--encoding".into(), "UTF-8".into(),
        "-f".into(), selector,
        "-o".into(), out_template,
        "--no-overwrites".into(),
        "--no-mtime".into(),
        "--newline".into(),
        // maszynowo czytelny postęp (parsujemy w Rust)
        "--progress-template".into(),
        "download:PROGRESS|%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s".into(),
        // tytuł zanim ruszy pobieranie
        "--print".into(), "before_dl:TITLE|%(title)s".into(),
        // metadane po przeniesieniu pliku (bez implikowania --simulate)
        "--print".into(), "after_move:DONE|%(height)s|%(filepath)s".into(),
    ];

    // KLUCZOWE: wskaż yt-dlp, gdzie jest ffmpeg (folder bin/). Bez tego yt-dlp
    // pobiera wideo i audio osobno, ale NIE łączy ich -> dwa bezużyteczne pliki.
    // Ta sama flaga umożliwia konwersję do mp3.
    if !ffmpeg_dir.is_empty() {
        args.push("--ffmpeg-location".into());
        args.push(ffmpeg_dir.to_string());
    }

    // Łączenie strumieni do kontenera
    if let Some(m) = merge {
        args.push("--merge-output-format".into());
        args.push(m.into());
    }

    // mp3 = ekstrakcja dźwięku z wybranym bitrate (320/192 kbps)
    if opts.format == "mp3" {
        args.push("-x".into());
        args.push("--audio-format".into());
        args.push("mp3".into());
        args.push("--audio-quality".into());
        let bitrate = match opts.quality.as_str() {
            "320" | "192" => format!("{}K", opts.quality),
            _ => "320K".into(),
        };
        args.push(bitrate);
    }

    // Prędkość: aria2c (wiele połączeń) jeśli dostępny, inaczej -N fragmentów
    if opts.use_aria2c && ytdlp_aria2c_available {
        args.push("--downloader".into());
        args.push("aria2c".into());
        args.push("--downloader-args".into());
        args.push("aria2c:-x16 -s16 -k1M".into());
    } else {
        args.push("-N".into());
        args.push(opts.concurrency.to_string());
    }

    // Odporność: wymuszenie klientów playera (wartości edytowalne z UI)
    if !player_clients.is_empty() && player_clients != "default" {
        args.push("--extractor-args".into());
        args.push(format!("youtube:player_client={player_clients}"));
    }

    args.push(url.to_string());
    args
}

/// Uruchamia yt-dlp dla jednego URL-a i streamuje postęp do frontendu.
async fn run_once(
    app: &AppHandle,
    job_id: &str,
    ytdlp: &PathBuf,
    aria2c: bool,
    opts: &DownloadOpts,
    url: &str,
    player_clients: &str,
) -> anyhow::Result<Outcome> {
    // ffmpeg leży obok yt-dlp (w folderze bin/)
    let ffmpeg_dir = ytdlp
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    let args = build_args(aria2c, opts, url, player_clients, &ffmpeg_dir);

    let mut cmd = Command::new(ytdlp);
    cmd.args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    // KLUCZOWE (YouTube): dołóż folder bin/ na początek PATH procesu potomnego.
    // Nowe yt-dlp wymaga runtime'u JavaScript (deno) do rozwiązania „JS challenge"
    // playera; deno jest u niego włączone domyślnie i wyszukiwane w PATH. Bez tego
    // yt-dlp spada na awaryjne formaty HLS/visionos, które wywalają scalanie ffmpeg
    // (`ERROR: Postprocessing: Stream ... (copy)`). Nie przekazujemy `--js-runtimes
    // deno:ŚCIEŻKA`, bo na Windows dwukropek litery dysku (C:\) psuje parsowanie.
    if !ffmpeg_dir.is_empty() {
        let existing = std::env::var_os("PATH").unwrap_or_default();
        let mut paths = vec![PathBuf::from(&ffmpeg_dir)];
        paths.extend(std::env::split_paths(&existing));
        if let Ok(joined) = std::env::join_paths(paths) {
            cmd.env("PATH", joined);
        }
    }
    // CREATE_NO_WINDOW - brak okna konsoli. Metoda istnieje tylko na Windows.
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    let mut child = cmd.spawn()?;

    // yt-dlp pisze postęp na stderr, a --print na stdout. Czytamy OBA strumienie
    // równolegle (inaczej zapełniony bufor stderr może zakleszczyć proces) i
    // skanujemy każdą linię pod kątem wszystkich prefiksów - niezależnie od tego,
    // na którym strumieniu się pojawi.
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let (tx, mut rx) = tokio::sync::mpsc::channel::<String>(256);

    let tx2 = tx.clone();
    tokio::spawn(async move {
        let mut lines = BufReader::new(stdout).lines();
        while let Ok(Some(l)) = lines.next_line().await {
            let _ = tx.send(l).await;
        }
    });
    tokio::spawn(async move {
        let mut lines = BufReader::new(stderr).lines();
        while let Ok(Some(l)) = lines.next_line().await {
            let _ = tx2.send(l).await;
        }
    });

    let mut outcome = Outcome {
        title: None,
        filepath: None,
        height: None,
        filesize: None,
    };
    // Bufor ostatnich nietagowanych linii (ostrzeżenia, ERROR, pełne tracebacki
    // Pythona). Trzymamy ograniczoną „ogonkę", by przy błędzie zalogować pełny
    // kontekst — pojedyncza linia gubi traceback (np. „OSError" bez miejsca błędu).
    let mut recent: std::collections::VecDeque<String> = std::collections::VecDeque::new();
    // Pasek postępu: yt-dlp raportuje procenty ODDZIELNIE dla każdego strumienia
    // (wideo, potem audio) — każdy 0→100%. Gdybyśmy pokazywali surową wartość,
    // pasek dobiłby do 100% i skoczył z powrotem do 0%. Dlatego trzymamy postęp
    // MONOTONICZNIE i limitujemy do 99% aż do faktycznego DONE (100% ustawia front).
    let mut last_pct: f64 = 0.0;

    while let Some(line) = rx.recv().await {
        if let Some(rest) = line.strip_prefix("PROGRESS|") {
            let p: Vec<&str> = rest.split('|').collect();
            if let Some(raw) = p
                .first()
                .and_then(|s| s.trim().trim_end_matches('%').trim().parse::<f64>().ok())
            {
                let capped = raw.min(99.0);
                if capped > last_pct {
                    last_pct = capped;
                }
            }
            let _ = app.emit(
                "dl://progress",
                ProgressEvent {
                    id: job_id.to_string(),
                    percent: Some(last_pct),
                    speed: p.get(1).map(|s| s.trim().to_string()),
                    eta: p.get(2).map(|s| s.trim().to_string()),
                },
            );
        } else if let Some(t) = line.strip_prefix("TITLE|") {
            outcome.title = Some(t.to_string());
            let _ = app.emit("dl://title", serde_json::json!({ "id": job_id, "title": t }));
        } else if let Some(rest) = line.strip_prefix("DONE|") {
            let p: Vec<&str> = rest.split('|').collect();
            outcome.height = p.get(0).and_then(|s| s.trim().parse::<i64>().ok());
            outcome.filepath = p.get(1).map(|s| s.trim().to_string());
        } else if !line.trim().is_empty() {
            if recent.len() >= 80 {
                recent.pop_front();
            }
            recent.push_back(line);
        }
    }

    let status = child.wait().await?;
    if !status.success() {
        // Zwięzła wiadomość = ostatnia linia zawierająca „error"/„ERROR" (zwykle
        // sedno), a jeśli brak — ostatnia linia. Pełny ogon (z tracebackiem)
        // dołączamy po separatorze i logujemy w treści błędu (ekran Diagnostyka).
        let concise = recent
            .iter()
            .rev()
            .find(|l| l.to_lowercase().contains("error"))
            .or_else(|| recent.back())
            .cloned()
            .unwrap_or_else(|| "yt-dlp zakończył błędem".to_string());
        let tail: Vec<String> = recent.into_iter().collect();
        anyhow::bail!("{concise}\n---\n{}", tail.join("\n"));
    }

    // rozmiar pliku z dysku (pewniejsze niż metadane)
    if let Some(fp) = &outcome.filepath {
        if let Ok(meta) = std::fs::metadata(fp) {
            outcome.filesize = Some(meta.len() as i64);
        }
    }
    Ok(outcome)
}

/// Główny worker: dla każdego URL-a próbuje pobrać, wykrywa degradację jakości
/// i (opcjonalnie) ponawia z alternatywnymi klientami playera.
pub async fn process(app: AppHandle, opts: DownloadOpts) {
    let ytdlp = match engine::ytdlp_path(&app) {
        Ok(p) => p,
        Err(e) => {
            let _ = app.emit("dl://error", serde_json::json!({ "id": "init", "message": e.to_string() }));
            return;
        }
    };
    let aria2c = engine::aria2c_available(&app);
    // dla mp3 jakość to bitrate, nie wysokość wideo -> nie traktujemy jej jak wysokości
    let requested_h: i64 = if opts.format == "mp3" {
        0
    } else {
        opts.quality.parse().unwrap_or(0) // 0 == best
    };

    // yt-dlp aktualizujemy najwyżej raz na całą serię (kosztowna operacja sieciowa)
    let mut did_auto_update = false;

    for (i, url) in opts.urls.iter().enumerate() {
        let job_id = format!("job-{}-{}", chrono::Local::now().timestamp_millis(), i);
        let db = app.state::<Db>();

        // 1. próba podstawowa (klienci z UI)
        let mut result = run_once(&app, &job_id, &ytdlp, aria2c, &opts, url, &opts.player_clients).await;

        // 2. HTTP 403 -> yt-dlp prawie na pewno przestarzały: auto-aktualizacja i ponów.
        if opts.auto_retry && result.is_err() {
            let msg = result.as_ref().err().map(|e| e.to_string()).unwrap_or_default();
            if looks_like_forbidden(&msg) {
                let _ = db.log("error", "download",
                    &format!("HTTP 403 dla {url} — aktualizuję yt-dlp i ponawiam"), Some(&msg));
                if !did_auto_update {
                    did_auto_update = true;
                    match engine::update_ytdlp(&app, "stable").await {
                        Ok(v) => { let _ = db.log("info", "yt-dlp",
                            &format!("Auto-aktualizacja po 403: {v}"), None); }
                        Err(ue) => { let _ = db.log("warn", "yt-dlp",
                            &format!("Auto-aktualizacja po 403 nieudana: {ue}"), None); }
                    }
                }
                result = run_once(&app, &job_id, &ytdlp, aria2c, &opts, url, &opts.player_clients).await;
            }
        }

        // 3. wykrycie degradacji: poprosiliśmy o konkret, dostaliśmy znacznie mniej
        let degraded = matches!(&result,
            Ok(o) if requested_h > 0
                && o.height.map(|h| h + 1 < requested_h).unwrap_or(false));

        // 4. ewentualny retry z innym zestawem klientów playera
        if opts.auto_retry
            && opts.format != "mp3"
            && (result.is_err() || degraded)
            && FALLBACK_CLIENTS != opts.player_clients
        {
            if let Ok(o) = run_once(&app, &job_id, &ytdlp, aria2c, &opts, url, FALLBACK_CLIENTS).await {
                result = Ok(o);
            }
        }

        match result {
            Ok(o) => {
                let low_res = requested_h > 0
                    && o.height.map(|h| h + 1 < requested_h).unwrap_or(false);
                let status = if low_res { "low_res" } else { "ok" };
                if low_res {
                    let _ = db.log("warn", "download",
                        &format!("Niska jakość: {}p zamiast {}p dla {url}",
                            o.height.unwrap_or(0), requested_h),
                        Some("Zaktualizuj yt-dlp lub zmień player_client."));
                }
                let _ = db.insert(
                    url, o.title.as_deref(), &opts.format, &opts.quality,
                    o.filepath.as_deref(), o.filesize, status, None,
                );
                let _ = app.emit(
                    "dl://done",
                    serde_json::json!({
                        "id": job_id,
                        "title": o.title,
                        "lowRes": low_res,
                        "requested": requested_h,
                        "actual": o.height,
                    }),
                );
            }
            Err(e) => {
                // Błąd ma postać „zwięzła_wiadomość\n---\npełny_traceback".
                let full = e.to_string();
                let concise = full.split("\n---\n").next().unwrap_or(&full).to_string();
                let _ = db.log("error", "download",
                    &format!("Pobieranie nieudane: {url}"), Some(&full));
                let _ = db.insert(
                    url, None, &opts.format, &opts.quality, None, None, "error", Some(&concise),
                );
                let _ = app.emit(
                    "dl://error",
                    serde_json::json!({ "id": job_id, "message": concise }),
                );
            }
        }
    }
}
