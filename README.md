# Streamhaul

Lekka aplikacja desktopowa (Windows, macOS, Linux) do pobierania plików z YouTube i ~1800 innych
serwisów. Wklejasz jeden lub wiele linków, wybierasz format i jakość, a aplikacja
pobiera pliki z maksymalną prędkością i prowadzi rejestr w bazie SQLite.

**Stack:** Tauri 2 (rdzeń w Rust) + frontend w czystym HTML/CSS/JS (bez frameworka,
żeby `.exe` był malutki). Silnikiem pobierania jest **yt-dlp**, a do łączenia
strumieni i konwersji do mp3 — **ffmpeg**.

---

## Co aplikacja robi

- Pobiera jeden lub wiele plików naraz (jeden link na linię).
- Formaty: **MP4** (domyślny), **MP3** (sam dźwięk), **WEBM**.
- Jakość: najlepsza dostępna, **1080p** (domyślna), 720p, 480p.
- Wybór katalogu zapisu (domyślnie `./downloads` obok aplikacji).
- Rejestr pobrań w **SQLite** (`registry.sqlite` obok aplikacji).
- Tryb **jasny i ciemny** (przełącznik + automatyczne wykrycie ustawień systemu).
- **Samoaktualizacja aplikacji** z GitHub Releases (banner + przycisk „Aktualizuj").
- **Aktualizacja yt-dlp z poziomu UI** (przycisk ⟳ przy wersji silnika).
- **Odporność na zmiany YouTube** — patrz sekcja niżej.

---

## Wymagania (do budowania)

- [Rust](https://rustup.rs) (stable)
- [Node.js](https://nodejs.org) 18+ oraz npm
- Windows 10/11 z **WebView2** (jest preinstalowany na Win11 i większości Win10)
- Zależności systemowe Tauri: zob. https://tauri.app/start/prerequisites/

Budowanie pod inne platformy (w CI robi to automat — patrz niżej):
- **macOS:** Xcode Command Line Tools; cel uniwersalny wymaga
  `rustup target add aarch64-apple-darwin x86_64-apple-darwin`.
- **Linux:** zależności Tauri (`libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`,
  `librsvg2-dev`, `patchelf`, `build-essential` itd.).
- **Windows ARM64:** `rustup target add aarch64-pc-windows-msvc`.

`yt-dlp` i `ffmpeg` **nie są potrzebne ręcznie** — aplikacja pobiera je sama przy
pierwszym uruchomieniu do podkatalogu `bin/`. Dzięki temu sam plik instalacyjny
pozostaje mały, a ciężki ffmpeg (~80 MB) ląduje obok dopiero po starcie.

---

## Uruchomienie w trybie deweloperskim

```bash
npm install
npm run tauri dev
```

Pierwszy start pobierze yt-dlp i ffmpeg w tle (chwilę to potrwa) — wersje właściwe
dla Twojego systemu i architektury.

---

## Budowanie wersji produkcyjnej (.exe / instalator)

```bash
npm run tauri build
```

Wynik (instalator NSIS + artefakty updatera) trafia do
`src-tauri/target/release/bundle/`.

---

## Samoaktualizacja aplikacji — konfiguracja jednorazowa

Updater Tauri pobiera podpisane aktualizacje z GitHub Releases i weryfikuje je
kluczem publicznym. Trzeba to skonfigurować raz:

1. **Wygeneruj parę kluczy:**

   ```bash
   npm run tauri signer generate -- -w streamhaul.key
   ```

   Powstaną `streamhaul.key` (prywatny — trzymaj w sekrecie!) i
   `streamhaul.key.pub` (publiczny). Zapamiętaj hasło, które ustawisz.

2. **Wklej klucz publiczny** (zawartość `streamhaul.key.pub`) do
   `src-tauri/tauri.conf.json` w polu `plugins.updater.pubkey`
   (zastąp `WSTAW_TU_...`).

3. **Podmień adres repo** w tym samym pliku, w `plugins.updater.endpoints`:
   zamień `mkepa/streamhaul` na swój `użytkownik/repozytorium`.

4. **Dodaj sekrety w repo GitHub** (Settings → Secrets and variables → Actions):
   - `TAURI_SIGNING_PRIVATE_KEY` = zawartość pliku `streamhaul.key`
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` = Twoje hasło do klucza

### Wydanie nowej wersji

1. Podbij `version` w `package.json` **oraz** `src-tauri/tauri.conf.json`.
2. Otaguj i wypchnij:

   ```bash
   git tag v0.1.1
   git push origin v0.1.1
   ```

3. Workflow `.github/workflows/release.yml` zbuduje, podpisze, utworzy release
   i wgra `latest.json`. Aplikacje użytkowników wykryją nowość przy starcie
   (banner u góry) lub po kliknięciu „Sprawdź aktualizacje".

> Updater porównuje `version` z aplikacji z `version` w `latest.json` i instaluje
> nowszą po kliknięciu „Aktualizuj", a potem restartuje aplikację.

---

## Odporność na zmiany YouTube (objaw „tylko 480p")

Gdy YouTube zmienia swojego playera, yt-dlp potrafi chwilowo nie odszyfrować
sygnatury wysokich formatów i zwraca tylko niskie (np. 360/480p). Aplikacja broni
się trójwarstwowo:

1. **Brak sztywnych kodów formatów.** Selektor `-f` to wyrażenia z fallbackami
   zakończone `/b` (best) — zawsze coś się pobierze. (Numeryczne kody formatów
   YouTube potrafią zniknąć z miesiąca na miesiąc — dlatego ich nie używamy.)

2. **Wykrycie degradacji + retry.** Jeśli poprosiłeś o 1080p, a wyszło ≤480p,
   aplikacja oznacza wpis na żółto, sugeruje aktualizację yt-dlp i — przy włączonej
   opcji „Ponów z innym klientem" — automatycznie próbuje ponownie z innym
   zestawem `player_client`.

3. **`player_client` edytowalny z UI.** W „Ustawieniach zaawansowanych" możesz
   wpisać np. `web_safari,tv,web`. To wentyl bezpieczeństwa na zmiany playera.
   **Uwaga:** rekomendowane wartości klientów zmieniają się w czasie — aktualne
   znajdziesz w issues projektu yt-dlp na GitHubie. Trzymamy je w UI/konfiguracji
   właśnie po to, by nie trzeba było rekompilować aplikacji.

**Pierwszy ruch przy problemach z jakością: kliknij ⟳ przy „yt-dlp" u góry.**
Większość regresji jest łatana w yt-dlp w ciągu godzin/dni (zwłaszcza w kanale
`nightly`).

---

## Prędkość pobierania

- Domyślnie agresywnie: **aria2c** (`-x16 -s16`) jeśli dostępny, inaczej
  `-N 8` (równoległe fragmenty).
- **Kompromis:** zbyt wiele połączeń z jednego IP może wywołać throttling lub
  tymczasową blokadę po stronie YouTube. Jeśli trafisz na limity/błędy 429,
  zmniejsz „Równoległe fragmenty" w ustawieniach.
- aria2c nie jest pobierany automatycznie — jeśli chcesz go używać, wrzuć
  `aria2c.exe` do podkatalogu `bin/` lub do PATH.

---

## Struktura projektu

```
streamhaul/
├─ index.html              # UI
├─ src/
│  ├─ main.js              # logika UI, wywołania komend, zdarzenia, motyw, updater
│  └─ styles.css           # paleta + tryb jasny/ciemny
├─ src-tauri/
│  ├─ src/
│  │  ├─ main.rs           # punkt wejścia
│  │  ├─ lib.rs            # komendy Tauri + rejestracja pluginów
│  │  ├─ download.rs       # budowa argumentów yt-dlp, postęp, retry, low-res
│  │  ├─ engine.rs         # bootstrap/aktualizacja yt-dlp + ffmpeg
│  │  └─ db.rs             # rejestr w SQLite
│  ├─ capabilities/default.json
│  ├─ tauri.conf.json      # m.in. konfiguracja updatera (pubkey, endpoint)
│  └─ Cargo.toml
├─ .github/workflows/release.yml
└─ package.json
```

---

## Instalacja na poszczególnych platformach (buildy niepodpisane)

Wydania są **niepodpisane** (poza wewnętrznym podpisem updatera). Systemy mogą
ostrzegać przy pierwszym uruchomieniu — to normalne dla aplikacji bez płatnego
certyfikatu wydawcy.

- **Windows (x64 i ARM64):** uruchom instalator NSIS. SmartScreen może pokazać
  „Windows ochronił Twój komputer" → *Więcej informacji* → *Uruchom mimo to*.
  Na Windows ARM64 yt-dlp działa przez emulację x64 (ffmpeg jest natywny ARM64).

- **macOS (Intel + Apple Silicon, jeden plik universal):** otwórz `.dmg` i przeciągnij
  aplikację do `Aplikacje`. Przy pierwszym starcie Gatekeeper może blokować
  („nie można otworzyć / uszkodzona"). Wtedy: **prawy klik na aplikacji → Otwórz**,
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

### Utrzymanie: binarki ffmpeg na macOS

macOS nie ma oficjalnych statycznych buildów ffmpeg, więc pobieramy je ze źródła
społecznościowego **osxexperts.net**, którego nazwy plików zawierają numer wersji
(np. `ffmpeg711arm.zip`, `ffmpeg80intel.zip`). Gdy serwis wypuści nowszą wersję,
stary link zaczyna zwracać 404 i pobranie ffmpeg na macOS przestaje działać.
Wtedy zaktualizuj URL-e w funkcji `ffmpeg_url()` w `src-tauri/src/engine.rs`
na aktualne nazwy z https://www.osxexperts.net (osobny plik dla arm i intel).

---

## Uwaga prawna

yt-dlp to legalne, otwarte narzędzie, ale regulaminy wielu serwisów (w tym YouTube)
ograniczają pobieranie. Najbezpieczniejsze zastosowania to własne treści, materiały
na licencji Creative Commons, treści wyraźnie dopuszczone do pobierania lub takie,
na które masz zgodę. Odpowiedzialność za sposób użycia jest po stronie użytkownika.
