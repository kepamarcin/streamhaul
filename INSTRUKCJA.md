# Instrukcja uruchomienia Streamhaul — krok po kroku (Windows 11)

Ten przewodnik prowadzi Cię od zera do działającej aplikacji. Nie musisz nic
wiedzieć wcześniej. Komendy wpisujesz w **Terminalu** (pokażę, jak go otworzyć).

Całość dzieli się na etapy:

- **Etap A** — instalacja 3 narzędzi (raz na zawsze).
- **Etap B** — uruchomienie aplikacji w trybie testowym.
- **Etap C** — zbudowanie gotowego instalatora `.exe`.
- **Etap D (opcjonalny)** — samoaktualizacja przez GitHub.

> Zarezerwuj sobie ok. 30–45 minut przy pierwszym razie. Najwięcej czasu zajmą
> pobierania i pierwsza kompilacja (jednorazowo, potem jest szybko).

---

## Etap A — Zainstaluj 3 narzędzia (kolejność jest ważna!)

### A1. Node.js

1. Wejdź na **https://nodejs.org**
2. Kliknij duży przycisk z wersją oznaczoną **LTS** (zalecana).
3. Uruchom pobrany plik `.msi` i klikaj **Next / Dalej**, zostawiając
   domyślne ustawienia. Na koniec **Install / Zainstaluj**.
4. Gotowe. (Weryfikację zrobimy razem w punkcie A4.)

### A2. Narzędzia C++ od Microsoftu  ← NAJWAŻNIEJSZE, nie pomijaj

Rust potrzebuje kompilatora C++ Microsoftu. Bez tego pojawi się błąd o
„linkerze" albo „link.exe".

1. Wejdź na **https://visualstudio.microsoft.com/visual-cpp-build-tools/**
2. Kliknij **Pobierz Build Tools** (Download Build Tools). Pobierze się
   `vs_BuildTools.exe`.
3. Uruchom go. Otworzy się instalator z listą „obciążeń" (workloads).
4. Zaznacz kafelek **„Programowanie aplikacji klasycznych w języku C++"**
   (ang. *Desktop development with C++*).
5. Kliknij **Zainstaluj** (prawy dolny róg). To pobierze ~2–4 GB — chwilę
   potrwa. Po zakończeniu możesz zamknąć instalator.

### A3. Rust

1. Wejdź na **https://rustup.rs**
2. Pobierz i uruchom **`rustup-init.exe`**.
3. Otworzy się czarne okno. Gdy zapyta o opcje, po prostu **wciśnij Enter**
   (wybierze opcję 1 — instalację domyślną).
4. Poczekaj na komunikat o powodzeniu i zamknij okno.

### A4. Sprawdź, czy wszystko się zainstalowało

1. Naciśnij klawisz **Windows**, wpisz **Terminal** i otwórz **Terminal**
   (lub „Windows Terminal").
2. Wklej po kolei (Enter po każdej linii):

   ```powershell
   node -v
   npm -v
   cargo --version
   ```

3. Każda z nich powinna wypisać numer wersji (np. `v20.11.0`, `10.2.4`,
   `cargo 1.xx.0`). Jeśli któraś mówi „nie jest rozpoznawane jako polecenie",
   **zamknij Terminal, otwórz go ponownie** i spróbuj jeszcze raz (instalatory
   często wymagają restartu okna). Jeśli `cargo` dalej nie działa — uruchom
   ponownie komputer.

> WebView2 (silnik okna aplikacji) jest już w Windows 11 — nie musisz nic
> instalować.

---

## Etap B — Uruchom aplikację w trybie testowym

### B1. Rozpakuj projekt

1. Znajdź pobrany plik **`streamhaul.zip`**.
2. Kliknij go prawym przyciskiem → **Wyodrębnij wszystko…** → **Wyodrębnij**.
3. Dla wygody przenieś powstały folder `streamhaul` w proste miejsce, np. do
   `C:\Users\TwojaNazwa\streamhaul`. Unikaj ścieżek z OneDrive i polskimi
   znakami w nazwie folderu.

> W środku folderu `streamhaul` musi być widoczny plik **`package.json`** —
> to znaczy, że jesteś we właściwym miejscu.

### B2. Otwórz Terminal w folderze projektu

1. Wejdź do folderu `streamhaul` w Eksploratorze plików.
2. Kliknij **prawym przyciskiem na pustym miejscu** w tym folderze →
   **Otwórz w Terminalu**.
3. (Alternatywa) Otwórz Terminal i wpisz, podmieniając ścieżkę na swoją:

   ```powershell
   cd C:\Users\TwojaNazwa\streamhaul
   ```

### B3. Zainstaluj zależności frontendu

W Terminalu (wciąż w folderze projektu) wpisz:

```powershell
npm install
```

Poczekaj, aż się skończy (pojawi się nowy folder `node_modules`). To pobiera
biblioteki interfejsu — jednorazowo.

### B4. Pierwsze uruchomienie

```powershell
npm run tauri dev
```

Co się teraz dzieje (i to jest normalne):

1. **Pierwsza kompilacja Rusta trwa kilka minut.** Zobaczysz dużo linii
   `Compiling ...`. Nie przerywaj — kolejne uruchomienia będą już szybkie.
2. Otworzy się **okno aplikacji Streamhaul**.
3. Przy pierwszym starcie aplikacja **w tle pobiera yt-dlp i ffmpeg**
   (ffmpeg to ~80 MB). Przez chwilę pole „yt-dlp" u góry może pokazywać
   „brak" — odczekaj minutę i ewentualnie kliknij ⟳, aż pojawi się numer wersji.

### B5. Przetestuj pobieranie

1. Wklej w pole linki adres filmu, do którego masz prawa (np. własny lub na
   licencji Creative Commons).
2. Zostaw format **MP4** i jakość **1080p**.
3. Kliknij **Pobierz**. Powinien pojawić się pasek postępu, a po zakończeniu
   wpis w „Historii pobrań". Plik trafi do podfolderu `downloads`.
4. Przełącznik **◐** w prawym górnym rogu zmienia tryb jasny/ciemny.

> Aby zatrzymać tryb testowy: wróć do Terminala i naciśnij **Ctrl + C**, albo
> po prostu zamknij okno aplikacji.

---

## Etap C — Zbuduj gotowy instalator .exe

Tryb z Etapu B służy do testów. Żeby mieć prawdziwy instalator do dwukliku,
zbuduj wersję produkcyjną. **Uwaga:** projekt ma włączone artefakty
samoaktualizacji, więc najpierw trzeba raz wygenerować klucze podpisujące
(inaczej budowanie zgłosi błąd o brakującym podpisie).

### C1. Wygeneruj klucze podpisujące (raz na zawsze)

W Terminalu, w folderze projektu:

```powershell
npm run tauri signer generate -- -w streamhaul.key
```

- Poprosi o **hasło** — wymyśl je i **zapamiętaj** (najlepiej w menedżerze haseł).
- Powstaną dwa pliki: `streamhaul.key` (prywatny — **nigdy nikomu**) oraz
  `streamhaul.key.pub` (publiczny).

### C2. Wklej klucz publiczny do konfiguracji

1. Wyświetl zawartość klucza publicznego:

   ```powershell
   Get-Content streamhaul.key.pub
   ```

2. Zaznacz i skopiuj **całą** wypisaną linię.
3. Otwórz plik **`src-tauri\tauri.conf.json`** w Notatniku (prawy przycisk →
   Otwórz za pomocą → Notatnik).
4. Znajdź fragment `"pubkey": "WSTAW_TU_..."` i zamień tekst w cudzysłowie na
   skopiowany klucz. Zapisz plik (Ctrl + S).

### C3. Ustaw klucz w sesji i zbuduj

W tym samym oknie Terminala wpisz (podmień hasło na swoje z C1):

```powershell
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content -Raw "streamhaul.key"
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = "twoje-haslo-z-C1"
npm run tauri build
```

Po zakończeniu instalator znajdziesz tutaj:

```
src-tauri\target\release\bundle\nsis\
```

Będzie tam plik typu `Streamhaul_0.1.0_x64-setup.exe`. To jest Twoja gotowa
aplikacja — możesz ją zainstalować i przekazać dalej.

> Przy pierwszym uruchomieniu zainstalowanej aplikacji Windows SmartScreen może
> ostrzec, że „nie rozpoznaje wydawcy" (bo plik nie ma komercyjnego certyfikatu).
> Kliknij **Więcej informacji → Uruchom mimo to**. To normalne dla własnych aplikacji.

---

## Etap D (opcjonalny) — Samoaktualizacja przez GitHub

To potrzebne tylko, jeśli chcesz, by aplikacja sama wykrywała nowe wersje.
Możesz to zrobić później.

1. Załóż konto na **https://github.com** i utwórz nowe (puste) repozytorium,
   np. `streamhaul`.
2. W pliku `src-tauri\tauri.conf.json` w sekcji `endpoints` zamień
   `mkepa/streamhaul` na `TwojaNazwaGitHub/streamhaul`.
3. Wgraj projekt do repo (jeśli masz zainstalowany Git):

   ```powershell
   git init
   git add .
   git commit -m "pierwsza wersja"
   git branch -M main
   git remote add origin https://github.com/TwojaNazwaGitHub/streamhaul.git
   git push -u origin main
   ```

4. W repo na GitHubie: **Settings → Secrets and variables → Actions →
   New repository secret** i dodaj dwa sekrety:
   - `TAURI_SIGNING_PRIVATE_KEY` → wklej całą zawartość pliku `streamhaul.key`
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` → Twoje hasło z C1
5. Wydaj wersję, wypychając tag:

   ```powershell
   git tag v0.1.1
   git push origin v0.1.1
   ```

   GitHub sam zbuduje aplikację, podpisze ją i opublikuje. Użytkownicy starszej
   wersji zobaczą u góry baner „Aktualizuj".

> Przy każdej nowej wersji podnieś numer `version` w `package.json` **oraz**
> w `src-tauri\tauri.conf.json`, a potem wypchnij nowy tag (np. `v0.1.2`).

---

## Co robić, gdy coś nie działa

**„cargo / node nie jest rozpoznawane jako polecenie"**
Zamknij i otwórz Terminal ponownie. Jeśli nie pomoże — uruchom ponownie komputer
(instalatory dopisują się do ścieżek systemowych po restarcie).

**Błąd o „link.exe" / „linker" / „MSVC" podczas kompilacji**
Nie zainstalowałeś narzędzi C++ (Etap A2) albo zrobiłeś to po instalacji Rusta.
Doinstaluj obciążenie „Programowanie aplikacji klasycznych w języku C++", a potem
spróbuj `npm run tauri dev` jeszcze raz.

**Pole „yt-dlp" pokazuje „brak" i pobieranie nie startuje**
To bootstrap silnika jeszcze trwa lub został zablokowany. Odczekaj minutę i
kliknij ⟳. Jeśli masz aktywny antywirus, mógł zablokować pobranie `yt-dlp.exe`
lub `ffmpeg.exe` do podfolderu `bin` — dodaj folder projektu do wyjątków
i uruchom ponownie.

**Pobiera tylko w niskiej jakości (np. 480p mimo wyboru 1080p)**
To znak, że YouTube się zmienił. Kliknij ⟳ przy „yt-dlp" u góry, żeby
zaktualizować silnik. Jeśli to nie wystarczy — rozwiń „Ustawienia zaawansowane"
i w polu player_client wpisz `web_safari,tv,web`, po czym spróbuj ponownie.

**Budowanie (Etap C) zgłasza błąd o podpisie / kluczu**
Nie ustawiłeś zmiennych z C3 w tym samym oknie Terminala, albo nie wkleiłeś
klucza publicznego do `tauri.conf.json` (C2). Zmienne `$env:...` działają tylko
w bieżącym oknie — po jego zamknięciu trzeba je ustawić ponownie.

**Pierwsza kompilacja trwa „wieczność"**
To normalne (kilka minut przy pierwszym razie). Kolejne uruchomienia są szybkie,
bo Rust kompiluje tylko zmiany.
