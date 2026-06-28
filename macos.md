# Plan: budowanie wieloplatformowe w GitHub Actions

> Cel: po wypchnięciu tagu `v*` GitHub Actions buduje i publikuje w jednym release’u
> wersje na **Windows x64**, **Windows ARM64**, **macOS (universal: Intel + Apple Silicon)**
> oraz **Linux x64** (AppImage + `.deb`, działa na Ubuntu i Kali). Auto-aktualizacja
> (`latest.json`) obejmuje wszystkie platformy. Buildy są **niepodpisane** (poza
> istniejącym podpisem updatera Tauri).

## Decyzje (ustalone)

- **Zakres:** pełna, działająca aplikacja na każdej platformie — nie tylko „kompiluje się".
- **Wyzwalacz:** istniejący workflow release przy tagu `v*` (jeden release = pliki dla
  wszystkich platform). Bez zmiany na „każdy push".
- **Macierz:** Windows x64, Windows ARM64, macOS universal, Linux x64.
- **Linux:** jeden build x64 pokrywa Ubuntu i Kali (oba Debian/amd64). Format: AppImage
  (przenośny) + `.deb`. Build na `ubuntu-22.04` dla lepszej zgodności glibc.
- **Podpis:** brak notaryzacji Apple ani podpisu Windows (świadoma decyzja — patrz obiekcje).

## Zakres zmian

Praca dzieli się na 3 obszary: **(A) workflow CI**, **(B) konfiguracja Tauri**,
**(C) kod Rust** (największa część — apka jest dziś napisana pod Windows).

### A. `.github/workflows/release.yml` — macierz buildów

Zamiana pojedynczego `runs-on: windows-latest` na strategię macierzy (wzorzec zalecany
przez `tauri-action`):

| platform        | args                                  | cele Rust                                  |
|-----------------|---------------------------------------|--------------------------------------------|
| `windows-latest`| `""` (host x64)                       | `x86_64-pc-windows-msvc`                   |
| `windows-latest`| `--target aarch64-pc-windows-msvc`    | `aarch64-pc-windows-msvc`                  |
| `macos-latest`  | `--target universal-apple-darwin`     | `aarch64-apple-darwin,x86_64-apple-darwin` |
| `ubuntu-22.04`  | `""`                                  | `x86_64-unknown-linux-gnu`                 |

Kroki per job:
1. `actions/checkout@v4`, `actions/setup-node@v4` (node 20).
2. `dtolnay/rust-toolchain@stable` z `targets: ${{ matrix.rust_targets }}`.
3. **Tylko Ubuntu:** instalacja zależności systemowych Tauri:
   `libwebkit2gtk-4.1-dev`, `libappindicator3-dev` / `libayatana-appindicator3-dev`,
   `librsvg2-dev`, `build-essential`, `libssl-dev`, `patchelf`, `file`.
4. `npm ci`.
5. `tauri-apps/tauri-action@v0` z `args: ${{ matrix.args }}`, tym samym env podpisu
   updatera (`TAURI_SIGNING_PRIVATE_KEY`, `..._PASSWORD`, `GITHUB_TOKEN`),
   `tagName`, `includeUpdaterJson: true`.
6. `strategy.fail-fast: false` — żeby awaria jednej platformy nie ubijała pozostałych.

`tauri-action` dograwa artefakty i wpisy `latest.json` do tego samego release’u
(weryfikacja kolizji — patrz obiekcje #6).

### B. `src-tauri/tauri.conf.json` — cele bundla

- `bundle.targets`: z `["nsis"]` na `"all"` (Tauri sam wybierze właściwy bundler per OS:
  NSIS na Windows, `app`/`dmg` na macOS, `deb`/`appimage` na Linux).
- `createUpdaterArtifacts: true` — bez zmian (już jest).
- `updater.installMode.windows.passive` — zostaje; dotyczy tylko Windows, nieszkodliwe.

### C. Kod Rust — uniezależnienie od Windows

#### C1. `engine.rs` — pobieranie binarek per platforma (rdzeń pracy)

Dziś na sztywno: `yt-dlp.exe` + zip BtbN `win64`. Trzeba wprowadzić warstwę rozpoznania
celu (`std::env::consts::OS` / `ARCH` + `#[cfg]`) zwracającą dla bieżącej platformy:
nazwę pliku binarki, URL pobrania i sposób rozpakowania.

- **Nazwy plików:** Windows → `yt-dlp.exe` / `ffmpeg.exe`; Unix → `yt-dlp` / `ffmpeg`
  (+ `chmod 0o755` po pobraniu).
- **yt-dlp (URL):**
  - Windows x64 i ARM64: `yt-dlp.exe` (brak natywnej binarki ARM — x64 działa pod emulacją)
  - macOS: `yt-dlp_macos` (uniwersalna binarka)
  - Linux x64: `yt-dlp_linux`
- **ffmpeg (URL + format archiwum):**
  - Windows x64: BtbN `...win64-gpl.zip` (jest)
  - Windows ARM64: BtbN `...winarm64-gpl.zip`
  - macOS: statyczny build per-architektura wykrywana w runtime (`ARCH` = `aarch64`/`x86_64`),
    źródło osxexperts/evermeet (`.zip`)
  - Linux x64: statyczny build johnvansickle (`...amd64-static.tar.xz`)
- **Rozpakowanie:** dziś tylko `zip`. Dodać obsługę `tar.xz` dla ffmpeg na Linuksie
  (nowe zależności `tar` + `xz2`, albo znaleźć mirror `.zip`).
- `aria2c` i `which()` — uogólnić rozszerzenie `.exe` tak samo jak wyżej (już częściowo
  obsłużone fallbackiem `dir.join(bin)`).

#### C2. `download.rs` — flaga tylko-Windows za `#[cfg]`

`.creation_flags(0x08000000)` (CREATE_NO_WINDOW) pochodzi z
`std::os::windows::process::CommandExt` — na innych OS nie skompiluje się. Zamknąć w
bloku `#[cfg(windows)]` (działa dla obu celów Windows; na macOS/Linux pomijane).

#### C3. `main.rs`

`#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` — atrybut jest
no-op poza Windows, kompiluje się bez zmian. Bez działań.

### D. Dokumentacja

- README: sekcja o uruchamianiu niepodpisanych buildów (Gatekeeper na macOS —
  `prawy klik → Otwórz` lub `xattr -d com.apple.quarantine`; SmartScreen na Windows;
  `chmod +x` dla AppImage na Linuksie).

## Weryfikacja

- CI: build wszystkich 4 celów przechodzi i tworzy artefakty (compile + bundling).
- Lokalnie/ręcznie na realnym sprzęcie: pierwszy start pobiera właściwe yt-dlp/ffmpeg,
  pobranie testowego URL-a działa, mp3/merge działa. (Brak testów automatycznych —
  weryfikacja ręczna, zgodnie z projektem.)

---

## Obiekcje i przewidywane problemy

1. **Brak notaryzacji Apple (macOS).** Niepodpisany `.dmg` wywoła Gatekeepera: „aplikacja
   jest uszkodzona / nie można otworzyć". Użytkownik musi `prawy klik → Otwórz` albo
   `xattr -d com.apple.quarantine`. Pełne rozwiązanie = konto Apple Developer (99 USD/rok)
   + certyfikat + notaryzacja w CI. **Świadomie pominięte** — do udokumentowania.

2. **Brak podpisu na Windows (x64 i ARM).** SmartScreen pokaże ostrzeżenie „nieznany
   wydawca". Certyfikat code-signing kosztuje (~kilkaset USD/rok). Pominięte.

3. **Źródło ffmpeg na macOS jest niepewne.** Nie ma oficjalnych statycznych buildów ffmpeg
   dla macOS — trzeba polegać na stronach trzecich (osxexperts / evermeet), osobno per
   architektura. Mogą zniknąć/zmienić URL → bootstrap silnika by się wywalił. Ryzyko
   utrzymaniowe; warto rozważyć własny mirror w releasach repo.

4. **Rozpakowanie `tar.xz` na Linuksie.** ffmpeg johnvansickle to `.tar.xz` — wymaga nowych
   zależności Rust (`tar`, `xz2`) lub znalezienia mirrora `.zip`. Drobne, ale realne.

5. **Zgodność glibc / webkit na Linuksie.** Build na `ubuntu-22.04` daje szerszą zgodność,
   ale apka i tak wymaga `webkit2gtk-4.1` w systemie użytkownika. Kali (rolling) bywa nowszy
   niż Ubuntu LTS — AppImage łagodzi to częściowo, ale runtime webkit musi być obecny.
   Może wymagać testów na obu dystrybucjach.

6. **`latest.json` w macierzy — możliwy wyścig.** Kilka jobów macierzy aktualizuje ten sam
   asset `latest.json` w jednym release. `tauri-action` to obsługuje (scala wpisy), ale
   przy równoległych jobach bywa wyścig/nadpisanie. Do zweryfikowania; ewentualnie osobny
   krok scalający po macierzy.

7. **Universal macOS podwaja kompilację.** `--target universal-apple-darwin` buduje dwie
   architektury i scala — dłuższy build, oba cele Rust muszą być zainstalowane.

8. **Koszt/minuty CI.** Runnery macOS mają mnożnik 10× rozliczeń (na repo prywatnym).
   ~5 jobów na każdy tag. Na repo publicznym CI jest darmowe.

9. **Nie da się w pełni przetestować w CI.** CI zweryfikuje kompilację i zbudowanie
   instalatorów, ale nie to, czy pobieranie yt-dlp/ffmpeg i sam download faktycznie działają
   na każdym OS — to wymaga ręcznego testu na realnym sprzęcie (Mac, Win ARM, Linux).

10. **Windows ARM64 — yt-dlp pod emulacją.** Brak natywnej binarki ARM yt-dlp; `yt-dlp.exe`
    (x64) działa przez emulację x64 na Windows ARM, ale z narzutem. ffmpeg ma natywny ARM64.

11. **Refaktor `engine.rs` to gros pracy i ryzyka.** Logika pobierania binarek przechodzi z
    1 platformy na 4 warianty (OS × arch) z różnymi formatami archiwów — najwięcej miejsc na
    błędy. Warto wydzielić małą, testowalną warstwę rozpoznania celu.
