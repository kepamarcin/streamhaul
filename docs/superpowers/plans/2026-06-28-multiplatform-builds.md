# Budowanie wieloplatformowe (Windows x64/ARM64, macOS universal, Linux x64) — plan implementacji

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Po wypchnięciu tagu `v*` GitHub Actions buduje i publikuje w jednym release’u działające (niepodpisane) wersje Streamhaul na Windows x64, Windows ARM64, macOS (universal) i Linux x64, z auto-aktualizacją obejmującą wszystkie platformy.

**Architecture:** Apka jest dziś napisana pod Windows. Praca dzieli się na: (1) uniezależnienie kodu Rust od Windows — flaga „ukryj konsolę” chowana za `#[cfg(windows)]`, nazwy binariów i URL-e pobierania yt-dlp/ffmpeg dobierane per platforma/architektura w `engine.rs`; (2) zmiana celów bundla Tauri na `"all"`; (3) zamiana pojedynczego joba CI na macierz `tauri-action`; (4) dokumentacja.

**Tech Stack:** Tauri 2, Rust (tokio, reqwest, zip, **+tar, +lzma-rs**), GitHub Actions, `tauri-apps/tauri-action@v0`.

## Global Constraints

- Wszystkie komentarze i stringi UI/dokumentacji po **polsku** (konwencja projektu).
- **Brak frameworków JS**, brak zmian we frontendzie poza ewentualną dokumentacją.
- **Brak podpisu/notaryzacji** poza istniejącym podpisem updatera Tauri (`TAURI_SIGNING_PRIVATE_KEY`).
- Selektory formatów yt-dlp i logika retry/low-res **bez zmian** — nie dotykać `build_format_selector`, `build_args`, `process`.
- `version` musi być identyczne w `package.json` i `src-tauri/tauri.conf.json` (istniejąca zasada).
- Macierz buildów: `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc`, `universal-apple-darwin` (= `aarch64-apple-darwin` + `x86_64-apple-darwin`), `x86_64-unknown-linux-gnu`.
- Linux budowany na `ubuntu-22.04` (zgodność glibc dla Ubuntu i Kali); format: AppImage + `.deb`.
- Weryfikacja: projekt **nie ma testów ani lintera** poza `cargo build` / `cargo clippy`. Każde zadanie Rust musi przejść `cargo build` i `cargo clippy` na hoście (Windows). Pełną kompilację wszystkich platform weryfikuje CI (Zadanie 5). Dodajemy minimalne testy jednostkowe tylko dla czystych funkcji rozpoznania platformy.

---

### Task 1: Uniezależnienie uruchamiania procesów od Windows (`#[cfg(windows)]`)

Flaga `creation_flags(0x08000000)` (CREATE_NO_WINDOW) to metoda dostępna na `tokio::process::Command` **tylko na Windows** — na macOS/Linux nie istnieje i kod się nie skompiluje. Występuje w **trzech** miejscach. Chowamy ją za atrybutem `#[cfg(windows)]`.

**Files:**
- Modify: `src-tauri/src/download.rs:166-171` (`run_once`)
- Modify: `src-tauri/src/engine.rs:43-52` (`ytdlp_version`)
- Modify: `src-tauri/src/engine.rs:56-72` (`update_ytdlp`)

**Interfaces:**
- Consumes: nic nowego.
- Produces: bez zmian sygnatur — czysto wewnętrzny refaktor. Zachowanie na Windows identyczne; na innych OS proces startuje bez flagi.

- [ ] **Step 1: `download.rs` — rozbij łańcuch i ocfg-uj flagę**

W `run_once` zamień blok budujący `child`:

```rust
    let mut cmd = Command::new(ytdlp);
    cmd.args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // CREATE_NO_WINDOW - brak okna konsoli. Metoda istnieje tylko na Windows.
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    let mut child = cmd.spawn()?;
```

- [ ] **Step 2: `engine.rs` — `ytdlp_version`**

Zamień łańcuch `Command::new(&p).arg("--version")...`:

```rust
    let mut cmd = Command::new(&p);
    cmd.arg("--version").stdout(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    let out = cmd.output().await?;
```

- [ ] **Step 3: `engine.rs` — `update_ytdlp`**

Usuń `.creation_flags(...)` z łańcucha `.output()` i dodaj ocfg-owaną instrukcję. Pełny blok po zmianie:

```rust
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
```

- [ ] **Step 4: Build + clippy na hoście**

Run: `cargo build` oraz `cargo clippy` z katalogu `src-tauri/`
Expected: kompilacja OK, brak nowych ostrzeżeń o nieużytym `creation_flags`. (Na Windows zachowanie bez zmian.)

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/download.rs src-tauri/src/engine.rs
git commit -m "refactor: ukryj flagę CREATE_NO_WINDOW za cfg(windows)"
```

---

### Task 2: Nazwy binariów silnika zależne od platformy

`yt-dlp.exe` / `ffmpeg.exe` / `aria2c.exe` mają rozszerzenie `.exe` tylko na Windows. Dodajemy funkcje pomocnicze i używamy ich zamiast literałów.

**Files:**
- Modify: `src-tauri/src/engine.rs` (dodanie helperów + użycie w `ytdlp_path`, `aria2c_available`, `ensure_engines`)

**Interfaces:**
- Consumes: nic.
- Produces: `fn ytdlp_name() -> &'static str`, `fn ffmpeg_name() -> &'static str`, `fn aria2c_name() -> &'static str` (prywatne) — używane przez Zadanie 3.

- [ ] **Step 1: Dodaj helpery (po `bin_dir`, przed `ytdlp_path`)**

```rust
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
```

- [ ] **Step 2: Użyj w `ytdlp_path`**

Zamień `let p = bin_dir(app)?.join("yt-dlp.exe");` na:

```rust
    let p = bin_dir(app)?.join(ytdlp_name());
```

- [ ] **Step 3: Użyj w `aria2c_available`**

Zamień `bin_dir(app).map(|d| d.join("aria2c.exe").exists())` na:

```rust
    bin_dir(app).map(|d| d.join(aria2c_name()).exists()).unwrap_or(false)
        || which("aria2c")
```

- [ ] **Step 4: Użyj w `ensure_engines` (lokalne ścieżki)**

Zamień `let ytdlp = dir.join("yt-dlp.exe");` na `let ytdlp = dir.join(ytdlp_name());`
oraz `let ffmpeg = dir.join("ffmpeg.exe");` na `let ffmpeg = dir.join(ffmpeg_name());`
(URL-e i rozpakowanie zmienia Zadanie 3 — tu tylko nazwy plików.)

- [ ] **Step 5: Build + clippy**

Run: `cargo build && cargo clippy` z `src-tauri/`
Expected: OK. Na Windows nazwy rozwiązują się do `*.exe` — zachowanie bez zmian.

- [ ] **Step 6: Commit**

```bash
git add src-tauri/src/engine.rs
git commit -m "feat: nazwy binariów silnika zależne od platformy"
```

---

### Task 3: Pobieranie i rozpakowanie yt-dlp/ffmpeg per platforma+architektura

Dziś `ensure_engines` pobiera tylko binarki Windows (yt-dlp.exe + zip BtbN win64). Dodajemy dobór URL-i per OS/arch, rozpakowanie `tar.xz` dla Linuksa oraz `chmod +x` na Unix.

**Files:**
- Modify: `src-tauri/Cargo.toml` (dodanie `tar`, `lzma-rs`)
- Modify: `src-tauri/src/engine.rs` (`ensure_engines` + nowe funkcje URL/ekstrakcji/uprawnień + testy)

**Interfaces:**
- Consumes: `ytdlp_name()`, `ffmpeg_name()` z Zadania 2; `download_file(url, dest)` (istnieje).
- Produces: `fn ytdlp_url() -> &'static str`, `fn ffmpeg_url() -> &'static str`,
  `fn make_executable(p: &PathBuf) -> anyhow::Result<()>`,
  `fn extract_ffmpeg_zip(zip: &PathBuf, dest: &PathBuf, want: &str) -> anyhow::Result<()>`,
  `fn extract_ffmpeg_tar_xz(archive: &PathBuf, dest: &PathBuf, want: &str) -> anyhow::Result<()>`.

- [ ] **Step 1: Napisz testy jednostkowe (czyste funkcje URL/nazw)**

Dodaj na końcu `engine.rs`:

```rust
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
```

- [ ] **Step 2: Uruchom testy — mają NIE skompilować się (brak `ytdlp_url`/`ffmpeg_url`)**

Run: `cargo test` z `src-tauri/`
Expected: błąd kompilacji „cannot find function `ytdlp_url`” — potwierdza, że test celuje w jeszcze nieistniejący kod.

- [ ] **Step 3: Dodaj funkcje doboru URL-i (po helperach nazw z Zadania 2)**

```rust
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
        "https://www.osxexperts.net/ffmpeg711intel.zip"
    } else {
        // linux x86_64 (BtbN, tar.xz)
        "https://github.com/BtbN/FFmpeg-Builds/releases/latest/download/ffmpeg-master-latest-linux64-gpl.tar.xz"
    }
}
```

> Sub-krok weryfikacji (macOS): otwórz oba URL-e osxexperts w przeglądarce. Jeśli zwracają 404, podmień na aktualną nazwę pliku z https://www.osxexperts.net (osobny plik dla arm i intel). To jedyny zewnętrzny, „dryfujący” URL w całym planie.

- [ ] **Step 4: Dodaj `make_executable` (Unix: chmod 0o755; Windows: no-op)**

```rust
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
```

- [ ] **Step 5: Uogólnij ekstrakcję zip i dodaj ekstrakcję tar.xz**

Zastąp istniejącą funkcję `extract_ffmpeg` dwiema funkcjami:

```rust
/// Wyciąga binarkę ffmpeg z archiwum zip (BtbN: ".../bin/ffmpeg.exe";
/// osxexperts: "ffmpeg"). Dopasowuje po nazwie pliku (ostatni segment ścieżki).
fn extract_ffmpeg_zip(zip_path: &PathBuf, dest: &PathBuf, want: &str) -> anyhow::Result<()> {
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
```

- [ ] **Step 6: Przepisz `ensure_engines` na dobór per platforma**

```rust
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
            extract_ffmpeg_zip(&tmp, &ffmpeg, ffmpeg_name())?;
        }
        make_executable(&ffmpeg)?;
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(())
}
```

- [ ] **Step 7: Dodaj zależności do `Cargo.toml`**

W sekcji `[dependencies]`, obok `zip`, dodaj:

```toml
# rozpakowanie ffmpeg na Linuksie (archiwum tar.xz)
tar = "0.4"
lzma-rs = "0.3"
```

- [ ] **Step 8: Uruchom testy — mają przejść**

Run: `cargo test` z `src-tauri/`
Expected: oba testy PASS.

- [ ] **Step 9: Build + clippy**

Run: `cargo build && cargo clippy` z `src-tauri/`
Expected: OK, brak ostrzeżeń.

- [ ] **Step 10: Smoke test na hoście (Windows)**

Usuń `src-tauri/target/.../bin/ffmpeg.exe` i `yt-dlp.exe` (jeśli są obok exe dev), uruchom `npm run tauri dev` i potwierdź, że bootstrap nadal pobiera oba pliki i pobranie testowego linku działa.
Expected: yt-dlp i ffmpeg pobrane do `bin/`, pobranie kończy się sukcesem.

- [ ] **Step 11: Commit**

```bash
git add src-tauri/src/engine.rs src-tauri/Cargo.toml src-tauri/Cargo.lock
git commit -m "feat: pobieranie yt-dlp/ffmpeg per platforma+architektura"
```

---

### Task 4: Cele bundla Tauri dla wszystkich platform

NSIS to bundler tylko-Windows. `"all"` pozwala Tauri wybrać właściwy format per OS (NSIS na Windows, `app`/`dmg` na macOS, `deb`/`appimage` na Linux).

**Files:**
- Modify: `src-tauri/tauri.conf.json:29`

**Interfaces:**
- Consumes: nic. Produces: nic (konfiguracja).

- [ ] **Step 1: Zmień `bundle.targets`**

Zamień `"targets": ["nsis"],` na:

```json
    "targets": "all",
```

- [ ] **Step 2: Weryfikacja lokalna (Windows)**

Run: `npm run tauri build`
Expected: nadal powstaje instalator NSIS w `src-tauri/target/release/bundle/` (na Windows `"all"` mapuje się na NSIS; brak błędu o nieznanym targetcie).

- [ ] **Step 3: Commit**

```bash
git add src-tauri/tauri.conf.json
git commit -m "build: cele bundla Tauri = all (wszystkie platformy)"
```

---

### Task 5: Macierz buildów w GitHub Actions

Zamiana pojedynczego joba `windows-latest` na macierz 4 platform. Każdy job buduje przez `tauri-action` i dograwa artefakty + wpisy `latest.json` do tego samego release’u tagu `v*`.

**Files:**
- Modify: `.github/workflows/release.yml` (cały plik)

**Interfaces:**
- Consumes: sekrety `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, `GITHUB_TOKEN`. Produces: release z plikami dla 4 platform + `latest.json`.

- [ ] **Step 1: Zastąp całą zawartość `.github/workflows/release.yml`**

```yaml
name: release

# Uruchamia się po wypchnięciu tagu wersji, np. v0.1.3
on:
  push:
    tags:
      - "v*"

jobs:
  build:
    permissions:
      contents: write
    strategy:
      # awaria jednej platformy nie ubija pozostałych
      fail-fast: false
      matrix:
        include:
          - platform: windows-latest
            args: ""
            rust_targets: x86_64-pc-windows-msvc
          - platform: windows-latest
            args: "--target aarch64-pc-windows-msvc"
            rust_targets: aarch64-pc-windows-msvc
          - platform: macos-latest
            args: "--target universal-apple-darwin"
            rust_targets: aarch64-apple-darwin,x86_64-apple-darwin
          - platform: ubuntu-22.04
            args: ""
            rust_targets: x86_64-unknown-linux-gnu
    runs-on: ${{ matrix.platform }}
    steps:
      - uses: actions/checkout@v4

      - uses: actions/setup-node@v4
        with:
          node-version: 20

      - name: Install Rust
        uses: dtolnay/rust-toolchain@stable
        with:
          targets: ${{ matrix.rust_targets }}

      - name: Install Linux system deps
        if: matrix.platform == 'ubuntu-22.04'
        run: |
          sudo apt-get update
          sudo apt-get install -y \
            libwebkit2gtk-4.1-dev \
            libayatana-appindicator3-dev \
            librsvg2-dev \
            patchelf \
            libssl-dev \
            libxdo-dev \
            file \
            build-essential \
            curl \
            wget

      - name: Install frontend deps
        run: npm ci

      - name: Build + sign + create release (+ latest.json)
        uses: tauri-apps/tauri-action@v0
        env:
          GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}
          # klucz prywatny i hasło wygenerowane przez `tauri signer generate`
          TAURI_SIGNING_PRIVATE_KEY: ${{ secrets.TAURI_SIGNING_PRIVATE_KEY }}
          TAURI_SIGNING_PRIVATE_KEY_PASSWORD: ${{ secrets.TAURI_SIGNING_PRIVATE_KEY_PASSWORD }}
        with:
          tagName: ${{ github.ref_name }}
          releaseName: "Streamhaul ${{ github.ref_name }}"
          releaseBody: "Automatyczny release. Szczegóły w commitach."
          releaseDraft: false
          prerelease: false
          # tauri-action sam wygeneruje i wgra latest.json (scalając wpisy platform)
          includeUpdaterJson: true
          args: ${{ matrix.args }}
```

- [ ] **Step 2: Walidacja składni YAML**

Run (z katalogu repo, jeśli dostępny `python`): `python -c "import yaml,sys; yaml.safe_load(open('.github/workflows/release.yml')); print('YAML OK')"`
Expected: `YAML OK`. (Jeśli brak `yaml`, pominąć — krok 4 zweryfikuje realnym uruchomieniem.)

- [ ] **Step 3: Commit**

```bash
git add .github/workflows/release.yml
git commit -m "ci: macierz buildów Windows x64/ARM64 + macOS universal + Linux x64"
```

- [ ] **Step 4: Weryfikacja end-to-end (wymaga taga)**

Po scaleniu wszystkich zadań: podbij `version` w `package.json` i `src-tauri/tauri.conf.json`, otaguj i wypchnij testowy tag (np. `v0.2.0`). Obserwuj zakładkę Actions.
Expected: 4 joby zielone; w release’u pliki `.exe`/NSIS (x64 i ARM64), `.dmg`/`.app.tar.gz` (macOS), `.AppImage` + `.deb` (Linux) oraz `latest.json` z wpisami `windows-x86_64`, `windows-aarch64`, `darwin-aarch64`, `darwin-x86_64`, `linux-x86_64`.

> Jeśli `latest.json` ma niekomplet wpisów (możliwy wyścig równoległych jobów aktualizujących ten sam asset — patrz `macos.md`, obiekcja #6): ponów workflow przez „Re-run jobs”, lub usuń asset `latest.json` z release i ponownie wypchnij tag.

---

### Task 6: Dokumentacja (README)

Aktualizacja README: apka nie jest już „tylko Windows”, oraz instrukcje uruchamiania niepodpisanych buildów na każdym OS.

**Files:**
- Modify: `README.md`

**Interfaces:** brak (dokumentacja).

- [ ] **Step 1: Zaktualizuj nagłówkowy opis (linia ~3)**

Zamień „Lekka aplikacja desktopowa (Windows) do pobierania…” na:

```markdown
Lekka aplikacja desktopowa (Windows, macOS, Linux) do pobierania plików z YouTube
i ~1800 innych serwisów. Wklejasz jeden lub wiele linków, wybierasz format i jakość,
a aplikacja pobiera pliki z maksymalną prędkością i prowadzi rejestr w bazie SQLite.
```

- [ ] **Step 2: Rozszerz „Wymagania (do budowania)”**

Pod istniejącą listą wymagań dodaj:

```markdown
Budowanie pod inne platformy (w CI robi to automat — patrz niżej):
- **macOS:** Xcode Command Line Tools; cel uniwersalny wymaga
  `rustup target add aarch64-apple-darwin x86_64-apple-darwin`.
- **Linux:** zależności Tauri (`libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`,
  `librsvg2-dev`, `patchelf`, `build-essential` itd.).
- **Windows ARM64:** `rustup target add aarch64-pc-windows-msvc`.
```

- [ ] **Step 3: Dodaj nową sekcję „Instalacja na poszczególnych platformach” (przed „Uwaga prawna”)**

```markdown
## Instalacja na poszczególnych platformach (buildy niepodpisane)

Wydania są **niepodpisane** (poza wewnętrznym podpisem updatera). Systemy mogą
ostrzegać przy pierwszym uruchomieniu — to normalne dla aplikacji bez płatnego
certyfikatu wydawcy.

- **Windows (x64 i ARM64):** uruchom instalator NSIS. SmartScreen może pokazać
  „Windows ochronił Twój komputer” → *Więcej informacji* → *Uruchom mimo to*.
  Na Windows ARM64 yt-dlp działa przez emulację x64 (ffmpeg jest natywny ARM64).

- **macOS (Intel + Apple Silicon, jeden plik universal):** otwórz `.dmg` i przeciągnij
  aplikację do `Aplikacje`. Przy pierwszym starcie Gatekeeper może blokować
  („nie można otworzyć / uszkodzona”). Wtedy: **prawy klik na aplikacji → Otwórz**,
  albo w Terminalu:

  ```bash
  xattr -dr com.apple.quarantine /Applications/Streamhaul.app
  ```

- **Linux (Ubuntu, Kali — x64):**
  - *AppImage:* nadaj prawa wykonywania i uruchom:

    ```bash
    chmod +x Streamhaul_*.AppImage
    ./Streamhaul_*.AppImage
    ```

  - *`.deb`:* `sudo apt install ./Streamhaul_*.deb` (wymaga `webkit2gtk-4.1`
    w systemie). Build powstaje na Ubuntu 22.04, więc działa też na Kali (rolling)
    dzięki zgodności wstecznej; jeśli brakuje webkita, doinstaluj
    `libwebkit2gtk-4.1-0`.

> Auto-aktualizacja działa na Windows, macOS i Linux (**AppImage**). Pakiety `.deb`
> aktualizuje się ręcznie (pobierając nowszy z Releases).
```

- [ ] **Step 4: Zaktualizuj wzmiankę o pobieranych binariach (sekcja „Wymagania”)**

Zamień zdanie „Pierwszy start pobierze `yt-dlp.exe` i `ffmpeg.exe`…” oraz analogiczne, by nie zakładać Windows. W sekcji „Uruchomienie w trybie deweloperskim” zamień:

```markdown
Pierwszy start pobierze yt-dlp i ffmpeg w tle (chwilę to potrwa) — wersje właściwe
dla Twojego systemu i architektury.
```

- [ ] **Step 5: Commit**

```bash
git add README.md
git commit -m "docs: instrukcje instalacji dla Windows/macOS/Linux"
```

---

## Self-Review

**Spec coverage (vs `macos.md`):**
- A. Workflow CI macierz → Zadanie 5. ✓
- B. `tauri.conf.json` targets → Zadanie 4. ✓
- C1. `engine.rs` binarki per platforma → Zadania 2 (nazwy) + 3 (URL-e/ekstrakcja/chmod). ✓
- C2. `download.rs` flaga cfg → Zadanie 1 (+ dwa dodatkowe miejsca w `engine.rs`, których `macos.md` nie wymieniał — uzupełnione). ✓
- C3. `main.rs` — atrybut `windows_subsystem` jest no-op poza Windows, kompiluje się bez zmian → brak zadania (świadomie). ✓
- D. Dokumentacja → Zadanie 6. ✓
- Linux tar.xz / nowe zależności (obiekcja #4) → Zadanie 3 (Step 5, 7). ✓
- Gatekeeper/SmartScreen/AppImage chmod (obiekcje #1, #2) → Zadanie 6. ✓
- Wyścig `latest.json` (obiekcja #6) → Zadanie 5, Step 4 (instrukcja naprawy). ✓
- Fragilny URL ffmpeg macOS (obiekcja #3) → Zadanie 3, Step 3 (sub-krok weryfikacji + komentarz). ✓

**Placeholder scan:** brak „TBD/TODO”; każdy krok kodu ma pełny kod; jedyny zewnętrznie zmienny element (URL ffmpeg macOS) ma jawny krok weryfikacji, nie placeholder.

**Type consistency:** `ytdlp_name`/`ffmpeg_name`/`aria2c_name` (Zadanie 2) używane spójnie w Zadaniu 3; `extract_ffmpeg_zip`/`extract_ffmpeg_tar_xz`/`make_executable`/`ytdlp_url`/`ffmpeg_url` zdefiniowane i wołane z tymi samymi sygnaturami; `ensure_engines` używa `download_file` o istniejącej sygnaturze.

**Uwaga dot. TDD:** projekt nie ma środowiska testowego dla logiki I/O (pobieranie binariów, spawnowanie procesów). Cykl „test→implementacja” zastosowano tam, gdzie ma sens (czyste funkcje URL/nazw, Zadanie 3); reszta weryfikowana przez `cargo build`/`clippy`, lokalny smoke test i pełny przebieg CI — zgodnie z konwencją repo (brak testów/lintera).
