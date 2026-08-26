import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getVersion } from "@tauri-apps/api/app";
import { open, confirm } from "@tauri-apps/plugin-dialog";
import { check } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";

// ---------- Pomocnicze ----------
const $ = (id) => document.getElementById(id);
const jobs = new Map(); // id -> element

// Zabezpiecza tekst przed wstrzyknięciem HTML (komunikaty logów bywają dowolne).
function escapeHtml(s) {
  return String(s ?? "").replace(/[&<>"']/g, (c) =>
    ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c])
  );
}

function toast(msg, ms = 3200) {
  const t = $("toast");
  t.textContent = msg;
  t.classList.remove("hidden");
  clearTimeout(toast._t);
  toast._t = setTimeout(() => t.classList.add("hidden"), ms);
}

// ---------- Motyw jasny/ciemny ----------
function applyTheme(theme) {
  document.documentElement.setAttribute("data-theme", theme);
  localStorage.setItem("theme", theme);
}
function initTheme() {
  const saved = localStorage.getItem("theme");
  const prefersDark = window.matchMedia("(prefers-color-scheme: dark)").matches;
  applyTheme(saved || (prefersDark ? "dark" : "light"));
}
$("theme-toggle").addEventListener("click", () => {
  const cur = document.documentElement.getAttribute("data-theme");
  applyTheme(cur === "dark" ? "light" : "dark");
});

// ---------- Format / jakość ----------
// Przy MP3 jakość oznacza bitrate (kbps), przy wideo - rozdzielczość.
function updateQualityOptions() {
  const q = $("quality");
  if ($("format").value === "mp3") {
    q.innerHTML = `
      <option value="320" selected>320 kbps</option>
      <option value="192">192 kbps</option>`;
  } else {
    q.innerHTML = `
      <option value="best">Najlepsza dostępna</option>
      <option value="1080" selected>1080p</option>
      <option value="720">720p</option>
      <option value="480">480p</option>`;
  }
}
$("format").addEventListener("change", updateQualityOptions);

// ---------- Wybór katalogu zapisu ----------
$("pick-dir-btn").addEventListener("click", async () => {
  const dir = await open({ directory: true, multiple: false });
  if (dir) {
    $("outdir").value = dir;
    localStorage.setItem("outdir", dir);
  }
});

// ---------- Pobieranie ----------
$("download-btn").addEventListener("click", async () => {
  const urls = $("links").value
    .split("\n")
    .map((s) => s.trim())
    .filter(Boolean);
  if (urls.length === 0) {
    toast("Wklej przynajmniej jeden link.");
    return;
  }
  const opts = {
    urls,
    format: $("format").value,
    quality: $("quality").value,
    outputDir: $("outdir").value,
    concurrency: parseInt($("concurrency").value, 10) || 8,
    useAria2c: $("use-aria2c").checked,
    playerClients: $("player-clients").value.trim() || "default",
    autoRetry: $("auto-retry").checked,
  };
  $("download-btn").disabled = true;
  try {
    await invoke("start_downloads", { opts });
  } catch (e) {
    toast("Błąd startu: " + e);
  } finally {
    $("download-btn").disabled = false;
  }
});

// ---------- Render aktywnego pobrania ----------
function ensureJobRow(id, title) {
  let el = jobs.get(id);
  if (!el) {
    $("active").classList.remove("hidden");
    el = document.createElement("div");
    el.className = "dl-item";
    el.innerHTML = `
      <div class="dl-top">
        <span class="dl-title">${title || "…"}</span>
        <span class="dl-meta">—</span>
      </div>
      <div class="progress"><div class="progress-bar"></div></div>`;
    $("active-list").appendChild(el);
    jobs.set(id, el);
  }
  return el;
}

// ---------- Nasłuch zdarzeń z backendu ----------
listen("dl://title", (e) => {
  const { id, title } = e.payload;
  ensureJobRow(id, title).querySelector(".dl-title").textContent = title;
});

listen("dl://progress", (e) => {
  const { id, percent, speed, eta } = e.payload;
  const el = ensureJobRow(id);
  const bar = el.querySelector(".progress-bar");
  // Backend trzyma postęp monotonicznie (limit 99% do DONE); dokładamy tu drugi
  // bezpiecznik, by pasek nigdy nie cofnął się (np. przy ponownej próbie).
  const cur = parseFloat(bar.style.width) || 0;
  const next = Math.max(cur, percent || 0);
  bar.style.width = next + "%";
  el.querySelector(".dl-meta").textContent =
    `${Math.round(next)}%  ·  ${speed || ""}  ·  ETA ${eta || ""}`;
});

listen("dl://done", (e) => {
  const { id, title, lowRes, requested, actual } = e.payload;
  const el = ensureJobRow(id, title);
  const bar = el.querySelector(".progress-bar");
  bar.style.width = "100%";
  if (lowRes) {
    bar.classList.add("warn");
    el.querySelector(".dl-meta").textContent =
      `⚠ ${actual}p zamiast ${requested}p — zaktualizuj yt-dlp`;
    toast(`„${title}" pobrane tylko w ${actual}p. Kliknij ⟳ przy yt-dlp, by zaktualizować.`, 6000);
  } else {
    el.querySelector(".dl-meta").textContent = "✓ gotowe";
  }
  loadHistory();
});

listen("dl://error", (e) => {
  const { id, message } = e.payload;
  const el = ensureJobRow(id);
  el.querySelector(".progress-bar").classList.add("err");
  el.querySelector(".dl-meta").textContent = "✗ " + (message || "błąd");
});

// ---------- Historia (SQLite) ----------
async function loadHistory() {
  try {
    const rows = await invoke("get_history");
    const body = $("history-body");
    body.innerHTML = "";
    if (rows.length === 0) {
      body.innerHTML = `<tr><td colspan="7" class="muted">Brak pobrań.</td></tr>`;
      return;
    }
    for (const r of rows) {
      const cls = r.status === "ok" ? "status-ok" : r.status === "low_res" ? "status-warn" : "status-err";
      const statusTxt = r.status === "ok" ? "OK" : r.status === "low_res" ? "Niska jakość" : "Błąd";
      const fileTxt = r.exists
        ? `<span class="file-yes">✓ na dysku</span>`
        : `<span class="file-no">✗ brak</span>`;
      const tr = document.createElement("tr");
      tr.innerHTML = `
        <td class="muted">${r.created_at?.slice(0, 16).replace("T", " ") ?? ""}</td>
        <td>${r.title ?? r.url}</td>
        <td>${r.format}</td>
        <td>${r.format === "mp3" ? r.quality + " kbps" : r.quality}</td>
        <td class="${cls}">${statusTxt}</td>
        <td>${fileTxt}</td>
        <td>
          <button class="btn btn-mini open-btn" data-path="${r.filepath ?? ""}" ${r.exists ? "" : "disabled"}>Otwórz</button>
          <button class="btn btn-mini btn-del del-btn" data-id="${r.id}">Usuń</button>
        </td>`;
      body.appendChild(tr);
    }
    body.querySelectorAll(".open-btn").forEach((b) =>
      b.addEventListener("click", () => {
        if (b.dataset.path) invoke("open_in_folder", { path: b.dataset.path });
      })
    );
    body.querySelectorAll(".del-btn").forEach((b) =>
      b.addEventListener("click", async () => {
        const ok = await confirm(
          "Usunąć ten wpis z historii? Plik na dysku pozostanie nienaruszony.",
          { title: "Usuń wpis", kind: "warning", okLabel: "Usuń", cancelLabel: "Anuluj" }
        );
        if (!ok) return;
        try {
          await invoke("remove_download", { id: Number(b.dataset.id), deleteFile: false });
          loadHistory();
        } catch (e) {
          toast("Nie udało się usunąć: " + e);
        }
      })
    );
  } catch (e) {
    console.error(e);
  }
}
$("refresh-history").addEventListener("click", loadHistory);

// ---------- Diagnostyka (logi + info o środowisku) ----------
async function loadDebugInfo() {
  try {
    const info = await invoke("debug_info");
    $("debug-info").innerHTML = `
      <div>Wersja aplikacji: <b>${escapeHtml($("app-version").textContent)}</b></div>
      <div>yt-dlp: <b>${escapeHtml($("ytdlp-version").textContent)}</b></div>
      <div>Runtime JS (deno): ${info.deno
        ? "<b>" + escapeHtml(info.deno) + "</b>"
        : '<span class="status-warn">brak — YouTube może zawodzić</span>'}</div>
      <div>Katalog silnika (bin): ${escapeHtml(info.binDir)}</div>
      <div>Baza danych: ${escapeHtml(info.dbPath)}</div>
      <div>Katalog zapisu: ${escapeHtml(info.outputDir)}</div>`;
  } catch (e) {
    $("debug-info").textContent = "Nie udało się pobrać informacji: " + e;
  }
}
async function loadLogs() {
  try {
    const rows = await invoke("get_logs");
    const body = $("logs-body");
    body.innerHTML = "";
    if (rows.length === 0) {
      body.innerHTML = `<tr><td colspan="4" class="muted">Brak błędów w ostatnich 10 dniach. 🎉</td></tr>`;
      return;
    }
    for (const r of rows) {
      const cls = r.level === "error" ? "status-err" : r.level === "warn" ? "status-warn" : "status-ok";
      const tr = document.createElement("tr");
      tr.innerHTML = `
        <td class="muted">${escapeHtml(r.created_at?.slice(0, 19).replace("T", " ") ?? "")}</td>
        <td class="${cls}">${escapeHtml(r.level)}</td>
        <td>${escapeHtml(r.source)}</td>
        <td>${escapeHtml(r.message)}${r.detail ? `<div class="muted small">${escapeHtml(r.detail)}</div>` : ""}</td>`;
      body.appendChild(tr);
    }
  } catch (e) {
    console.error(e);
  }
}
$("refresh-logs").addEventListener("click", () => {
  loadDebugInfo();
  loadLogs();
});
$("clear-logs").addEventListener("click", async () => {
  const ok = await confirm("Wyczyścić wszystkie logi diagnostyczne?", {
    title: "Wyczyść logi", kind: "warning", okLabel: "Wyczyść", cancelLabel: "Anuluj",
  });
  if (!ok) return;
  try {
    await invoke("clear_logs");
    loadLogs();
  } catch (e) {
    toast("Nie udało się wyczyścić: " + e);
  }
});

// ---------- Przełączanie zakładek ----------
document.querySelectorAll(".tab").forEach((tab) =>
  tab.addEventListener("click", () => {
    document.querySelectorAll(".tab").forEach((t) => t.classList.remove("active"));
    tab.classList.add("active");
    const target = tab.dataset.tab;
    $("tab-download").classList.toggle("hidden", target !== "download");
    $("tab-history").classList.toggle("hidden", target !== "history");
    $("tab-debug").classList.toggle("hidden", target !== "debug");
    if (target === "history") loadHistory(); // odśwież obecność plików przy wejściu
    if (target === "debug") {
      loadDebugInfo();
      loadLogs();
    }
  })
);

// ---------- Aktualizacja yt-dlp z UI ----------
async function loadYtdlpVersion() {
  try {
    $("ytdlp-version").textContent = await invoke("ytdlp_version");
  } catch {
    $("ytdlp-version").textContent = "brak";
  }
}
$("ytdlp-update-btn").addEventListener("click", async () => {
  const btn = $("ytdlp-update-btn");
  btn.disabled = true;
  toast("Aktualizuję yt-dlp…");
  try {
    const log = await invoke("update_ytdlp", { channel: "stable" });
    toast("yt-dlp: " + (log || "zaktualizowano"));
    await loadYtdlpVersion();
  } catch (e) {
    toast("Błąd aktualizacji yt-dlp: " + e);
  } finally {
    btn.disabled = false;
  }
});

// ---------- Samoaktualizacja aplikacji (Tauri updater + GitHub) ----------
let pendingUpdate = null;
async function checkAppUpdate(silent = true) {
  try {
    const update = await check();
    if (update) {
      pendingUpdate = update;
      $("app-update-text").textContent =
        `Dostępna wersja ${update.version}. ${update.body ? "— " + update.body.slice(0, 120) : ""}`;
      $("app-update-banner").classList.remove("hidden");
    } else if (!silent) {
      toast("Masz najnowszą wersję aplikacji.");
    }
  } catch (e) {
    if (!silent) toast("Nie udało się sprawdzić aktualizacji: " + e);
  }
}
$("check-update-btn").addEventListener("click", () => checkAppUpdate(false));
$("app-update-dismiss").addEventListener("click", () =>
  $("app-update-banner").classList.add("hidden")
);
$("app-update-btn").addEventListener("click", async () => {
  if (!pendingUpdate) return;
  $("app-update-btn").disabled = true;
  $("app-update-text").textContent = "Pobieram aktualizację…";
  try {
    await pendingUpdate.downloadAndInstall((ev) => {
      if (ev.event === "Progress") {
        $("app-update-text").textContent = "Pobieranie aktualizacji…";
      }
    });
    await relaunch();
  } catch (e) {
    toast("Błąd aktualizacji aplikacji: " + e);
    $("app-update-btn").disabled = false;
  }
});

// ---------- Start ----------
(async function init() {
  initTheme();
  $("format").dispatchEvent(new Event("change"));
  try {
    $("app-version").textContent = "v" + (await getVersion());
  } catch {}
  // domyślny katalog: ./downloads obok aplikacji (ustala backend)
  const saved = localStorage.getItem("outdir");
  $("outdir").value = saved || (await invoke("default_output_dir").catch(() => "./downloads"));
  await loadYtdlpVersion();
  await loadHistory();
  // sprawdź aktualizację aplikacji po cichu przy starcie
  checkAppUpdate(true);
})();
