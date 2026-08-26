# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

Streamhaul is a small Windows desktop app for downloading from YouTube and ~1800 other
sites. Tauri 2 (Rust core) + a frameworkless HTML/CSS/JS frontend (no framework, to keep
the `.exe` tiny). The download engine is **yt-dlp**; **ffmpeg** merges streams and converts
to mp3. Neither binary ships with the app — they are downloaded on first launch into a
`bin/` folder next to the executable (see `engine.rs::ensure_engines`). Recent yt-dlp also
needs a JavaScript runtime for YouTube, so **deno** is downloaded into `bin/` too (best-effort;
its download failure does not block bootstrap). yt-dlp finds deno by PATH — `run_once` prepends
`bin/` to the child process PATH rather than passing `--js-runtimes deno:PATH` (a Windows
drive-letter colon would break that flag's parsing).

> Note: all code comments and UI strings are in **Polish**. Match this when editing existing
> files.

## Commands

```bash
npm install              # install JS deps (also bootstraps via package-lock)
npm run tauri dev        # run the full app in dev (first run downloads yt-dlp + ffmpeg)
npm run tauri build      # production build -> src-tauri/target/release/bundle/ (NSIS + updater)
npm run dev              # Vite frontend only, port 1420 (rarely useful alone — no Tauri APIs)
```

There is **no test suite and no linter configured.** Verify changes by running `npm run tauri dev`.
Rust-only checks: `cargo build` / `cargo clippy` from `src-tauri/`.

## Architecture

The app is two halves bridged by Tauri commands (frontend → Rust) and events (Rust → frontend).

**Frontend** (`index.html`, `src/main.js`, `src/styles.css`): one file of vanilla JS. It calls
Rust via `invoke(...)` and subscribes to backend progress with `listen("dl://...")`. State lives
in the DOM and `localStorage` (theme, output dir). No build step beyond Vite bundling.

**Rust core** (`src-tauri/src/`):
- `lib.rs` — registers plugins, opens the SQLite DB into Tauri managed state, kicks off engine
  bootstrap on startup, and defines all `#[tauri::command]` handlers (the API surface).
- `download.rs` — the heart. Builds yt-dlp args, spawns the process, parses progress, retries.
- `engine.rs` — locates / downloads / updates yt-dlp + ffmpeg; resolves `bin/` and default dirs.
- `db.rs` — SQLite registry of downloads (`registry.sqlite` next to the app).

### Key flows to understand before editing

**Download pipeline** (`download.rs`): `start_downloads` spawns `process()`, which loops over
URLs. For each: `run_once` spawns `yt-dlp.exe` with `CREATE_NO_WINDOW`, reads **both stdout and
stderr concurrently** (yt-dlp splits progress vs. `--print` output across streams; reading only
one can deadlock on a full buffer), and scans every line for tagged prefixes (`PROGRESS|`,
`TITLE|`, `DONE|`) emitted via yt-dlp's `--progress-template` / `--print`. Each tag becomes a
`dl://*` event to the frontend.

**YouTube-resilience design** (the reason several things look the way they do — don't "simplify"
these away):
- `build_format_selector` never uses numeric YouTube format codes; selectors are `-f` expressions
  ending in `/b` (best) so a download always succeeds even when the ideal format is gone.
- After a download, if the requested height (e.g. 1080) came back much lower (≤480), the entry is
  marked `low_res` and, when `auto_retry` is on, `process()` re-runs with a fallback
  `player_client` set (`web_safari,tv,web` — these values drift over time; see README).
- `player_clients` is editable from the UI so player changes don't require a recompile.

**Engine bootstrap** (`engine.rs::ensure_engines`): on startup, if `bin/yt-dlp.exe` /
`bin/ffmpeg.exe` are missing, downloads them (yt-dlp single exe from GitHub latest; ffmpeg
extracted from the BtbN zip). yt-dlp is always told `--ffmpeg-location bin/` — without it,
video+audio download as two un-merged files. `aria2c.exe` is **not** auto-downloaded; it's used
only if present in `bin/` or PATH.

### Adding a Tauri command

Add the `#[tauri::command]` fn in `lib.rs`, register it in `invoke_handler![...]`, then call it
from `main.js` with `invoke("name", { args })`. Args are camelCase in JS and deserialized into
the `#[serde(rename_all = "camelCase")]` Rust struct (see `DownloadOpts`).

## Releases & self-update

Pushing a `v*` tag triggers `.github/workflows/release.yml`, which builds, signs, and publishes a
GitHub Release plus `latest.json`. The in-app updater (`tauri-plugin-updater`) compares versions
against the endpoint in `tauri.conf.json` and installs signed updates.

**To release:** bump `version` in **both** `package.json` and `src-tauri/tauri.conf.json` (they
must match), then tag and push. Signing requires the `TAURI_SIGNING_PRIVATE_KEY` /
`..._PASSWORD` repo secrets. Full one-time updater setup (keygen, pubkey, endpoint) is in
`README.md`.
