"use strict";
/* Metra UI. All file work happens in Rust; this file only renders state and sends commands.
   Edits are applied to a working copy; "Save" exports that copy (or overwrites the source).
   Fields are rendered by their `kind` (Text | Tags | Rating | Date | Number | Enum | Coordinate | Picture),
   so there are no per-format branches in the form code. */
import { t, tf, tc, plural, langPref, setLang, applyStatic } from "./i18n.js";

const T = window.__TAURI__;
const isTauri = Boolean(T && T.core);
const isAndroid = /Android/i.test(navigator.userAgent);
const AB = () => window.MetraAndroid || null; // Kotlin bridge, only present in the Android app
const $ = (id) => document.getElementById(id);
const $$ = (sel) => [...document.querySelectorAll(sel)];
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const clamp = (n, a, b) => Math.min(b, Math.max(a, n));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const VERSION = (document.querySelector('meta[name="app-version"]') || {}).content || "";

const native = {
  invoke: (c, a) => T.core.invoke(c, a),
  // The dialog plugin uses ACTION_GET_CONTENT, whose access can't be kept; Android uses our ACTION_OPEN_DOCUMENT picker.
  pickOpen: () => (AB()?.pickDocument
    ? new Promise((res) => { window.__metraPicked = (uri) => res(uri || null); AB().pickDocument(); })
    : T.dialog.open({ multiple: false })),
  pickMany: () => T.dialog.open({ multiple: true }),
  pickDir: () => T.dialog.open({ directory: true }),
  pickSave: (name) => T.dialog.save({ defaultPath: name }),
  pickImage: () => T.dialog.open({ multiple: false, filters: [{ name: "Images", extensions: ["jpg", "jpeg", "png"] }] }),
  openUrl: (u) => T.opener.openUrl(u),
};
let backend = native;

const S = {
  source: null, name: "", path: null, info: null, tab: "details", incoming: false,
  clear: false, stripGps: false, safe: false, orig: {}, full: null, scroll: {},
  cover: { source: null, remove: false, has: false, url: null },
};
const EXT = { "JPEG Image": "jpg", "PNG Image": "png", "MP3 Audio": "mp3", "M4A Audio": "m4a", "FLAC Audio": "flac", "Opus Audio": "opus", "Ogg Vorbis Audio": "ogg", "WAV Audio": "wav", "AIFF Audio": "aiff", "AAC Audio": "aac", "WMA Audio": "wma", "MP4 Video": "mp4", "M4V Video": "m4v", "QuickTime Video": "mov", "3GP Video": "3gp", "AVI Video": "avi", "WMV Video": "wmv", "ASF Media": "asf", "PDF Document": "pdf", "Word Document": "docx", "Excel Spreadsheet": "xlsx", "PowerPoint Presentation": "pptx", "OpenDocument Text": "odt", "OpenDocument Spreadsheet": "ods", "OpenDocument Presentation": "odp", "GIF Image": "gif", "WebP Image": "webp", "TIFF / RAW Image": "tif", "HEIC Image": "heic", "AVIF Image": "avif", "JPEG XL Image": "jxl" };
const toLocalDt = (v) => (v ? v.replace(/^(\d{4}):(\d\d):(\d\d)[ T]/, "$1-$2-$3T").slice(0, 19) : "");
const fromLocalDt = (v) => (v ? v.replace(/^(\d{4})-(\d\d)-(\d\d)T/, "$1:$2:$3 ").replace(/ (\d\d:\d\d)$/, " $1:00") : "");

/* ---------- feedback: toast, busy, log ---------- */
let toastTimer;
function toast(msg, kind = "") {
  const el = $("toast");
  el.textContent = msg;
  el.className = `toast glass show ${kind}`;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (el.className = "toast glass"), kind === "err" ? 4200 : 2200);
}
const logLines = [];
function log(m) {
  logLines.unshift(`${new Date().toLocaleTimeString()}  ${m}`);
  logLines.length = Math.min(logLines.length, 40);
}
function friendly(m) {
  if (/HEIC layout not supported/.test(m)) return t("err.heic", { why: (m.match(/\((.*)\)/) || [])[1] || "" });
  if (/damaged or not supported/i.test(m)) return t("err.doc");
  if (/document is (read-only|encrypted|signed)|metadata compressed/i.test(m)) return t("err.docro");
  if (/permission|EACCES|SecurityException/i.test(m)) return t("err.perm");
  if (/could not open file/i.test(m)) return t("err.uri");
  return m;
}
function fail(e) {
  const m = String((e && e.message) || e || t("err.generic"));
  log(`Error: ${m}`);
  toast(friendly(m), "err");
}
async function busy(fn) {
  const t0 = setTimeout(() => $("busy").classList.add("show"), 180);
  try { return await fn(); } finally { clearTimeout(t0); $("busy").classList.remove("show"); }
}

/* ---------- overlays (sheets / lightbox) with Android back-button support ---------- */
let overlay = null;
function setModalOpen(on) {
  document.documentElement.classList.toggle("modal-open", on);
  document.body.classList.toggle("modal-open", on);
}
function hideNow() {
  if (!overlay) return;
  const closed = overlay;
  $(overlay).classList.remove("show");
  if (closed === "sheet-gps") PICK.max(false);
  $("scrim").classList.remove("show");
  if (closed === "lightbox") {
    document.body.classList.remove("lb-open");
    lbCancelPendingTap();
  }
  setModalOpen(false);
  overlay = null;
  if (closed === "sheet-presets") renderBatchPresets();
  if (closed === "lightbox" && PV.i >= 0) pvClose();
}
function showOverlay(id) {
  if (overlay) { hideNow(); history.replaceState({ o: id }, ""); } else history.pushState({ o: id }, "");
  overlay = id;
  if (id === "lightbox") {
    lbCancelPendingTap();
    $("lightbox").classList.remove("lb-clean");
    document.body.classList.add("lb-open");
  }
  $(id).classList.add("show");
  setModalOpen(true);
  if (id !== "lightbox") $("scrim").classList.add("show");
}
// A maximized map owns one extra history entry, so closing the sheet from there steps back over both.
function closeOverlay() { if (overlay) history.go(PICK.maxed() ? -2 : -1); }
/* Exit guard: a {root} entry under {home}. Armed on a tap, because Chromium may skip entries pushed without one. */
let askExit = false;
addEventListener("click", () => {
  if (!overlay && history.state == null) { history.replaceState({ root: 1 }, ""); history.pushState({ home: 1 }, ""); }
}, true);
function confirmExit() {
  const n = dirtyCount();
  ask(n ? "exit.dirty" : "exit.title", n ? "exit.discard" : "exit.yes", n ? plural("discard.n", n) : "", () => {
    if (n) resetFile(); // drops the saved session too, so discarded edits are not offered again
    AB()?.exitApp?.();
  });
}
window.addEventListener("popstate", () => {
  if (PICK.maxed()) { PICK.max(false); if (history.state?.o) return; } // Back only shrinks the map
  if (VIEW.maxed()) { VIEW.max(false); return; }
  if (history.state?.root && !overlay) { askExit = true; history.forward(); return; }
  if (askExit) { askExit = false; confirmExit(); return; }
  if (overlay) hideNow();
  else if (S.tab !== "details" && !history.state?.tab) setTab("details");
});
$("scrim").addEventListener("click", closeOverlay);

/* ---------- helpers ---------- */
const fmtName = () => (S.info ? S.info.properties.detected_format : "");
/** `image` | `audio` | `video` | `document` | `other`, decided by the backend from the detected format. */
const mediaKind = () => (S.info && S.info.media) || "other";
/** Audio whose tags and cover can be written (WMA is audio but read-only). */
const isTagAudio = () => Boolean(S.info && S.info.writable && mediaKind() === "audio");
const isRawFamily = () => { const f = fmtName(); return Boolean(S.info && S.info.writable && (f === "TIFF / RAW Image" || f.startsWith("RAW ("))); };
function formatBytes(n) {
  if (n < 1024) return `${n} B`;
  const u = ["KB", "MB", "GB"]; let v = n / 1024, i = 0;
  while (v >= 1024 && i < 2) { v /= 1024; i++; }
  return `${v.toFixed(v < 10 ? 2 : 1)} ${u[i]}`;
}
const p2 = (n) => String(n).padStart(2, "0");
function isoToLocal(iso) {
  if (!iso) return "";
  const d = new Date(`${iso}Z`);
  if (isNaN(d)) return "";
  return `${d.getFullYear()}-${p2(d.getMonth() + 1)}-${p2(d.getDate())}T${p2(d.getHours())}:${p2(d.getMinutes())}:${p2(d.getSeconds())}`;
}
const localToIso = (v) => (v ? new Date(v).toISOString().slice(0, 19) : "");
async function copyText(s, done = "toast.copied") {
  try { await navigator.clipboard.writeText(s); toast(t(done), "ok"); } catch { toast(t("toast.nocopy"), "err"); }
}
const PATTERNS = ["{name}_edited", "{name}_clean", "{name}_{date}"];
const pattern = () => { const p = localStorage.getItem("metra_pattern"); return PATTERNS.includes(p) ? p : PATTERNS[0]; };
const suggestName = () => outName(S.name, fmtName());
const backupOn = () => !isAndroid && $("opt-backup").checked;

/* ---------- dirty tracking + crash-safe session ---------- */
const propsChanged = () =>
  S.info && ($("in-mtime").value !== S.orig.m || $("in-atime").value !== S.orig.a || $("in-ro").checked !== S.orig.ro);
const changedEls = () => $$("#groups .f.changed");
function dirtyCount() {
  if (!S.info) return 0;
  const c = S.cover;
  return changedEls().length + (S.safe ? 1 : 0) + (S.clear ? 1 : 0) + (S.stripGps ? 1 : 0) + (propsChanged() ? 1 : 0) + (c.source || c.remove ? 1 : 0) + rawDiff();
}
function updateDirty() {
  const n = dirtyCount();
  $("fab").hidden = n === 0 || S.tab === "batch";
  $("fab").textContent = `${t("app.save")} · ${n}`;
  renderGpsState();
  renderPrivacy();
  saveSession();
}
const keyOf = (el) => el.dataset.key || ((el.closest(".row").querySelector(".fk") || {}).value || "").trim();

let sessTimer;
function snapshot() {
  if (!S.info || !S.path) return null;
  return {
    v: 1, source: S.source, name: S.name, path: S.path, incoming: S.incoming, clear: S.clear, stripGps: S.stripGps, safe: S.safe, tab: S.tab === "batch" ? "details" : S.tab, at: Date.now(),
    edits: changedEls().map((el) => [keyOf(el), el.value]).filter(([k]) => k),
    props: propsChanged() ? { m: $("in-mtime").value, a: $("in-atime").value, ro: $("in-ro").checked } : null,
  };
}
function saveSession(now) {
  clearTimeout(sessTimer);
  const run = async () => {
    const snap = snapshot();
    if (!snap) return;
    try { await backend.invoke("cmd_session_save", { json: JSON.stringify(snap) }); } catch { /* best effort */ }
  };
  if (now) return run();
  sessTimer = setTimeout(run, 700);
}
async function clearSession() {
  clearTimeout(sessTimer);
  try { await backend.invoke("cmd_session_clear"); } catch { /* ignore */ }
}
document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "hidden") saveSession(true); else checkIncoming();
});
addEventListener("pagehide", () => saveSession(true));

/* ---------- open / refresh ---------- */
async function guarded(fn, title = "discard.title", yes = "discard.yes") {
  const n = dirtyCount();
  if (!n) return fn();
  ask(title, yes, plural("discard.n", n), fn);
}
function ask(title, yes, sub, fn, no = "discard.no") {
  $("discard-no").textContent = t(no);
  document.querySelector("#sheet-discard h2").textContent = t(title);
  $("discard-yes").textContent = t(yes);
  $("discard-sub").textContent = sub;
  $("discard-yes").onclick = () => { closeOverlay(); S.clear = false; S.stripGps = false; S.safe = false; fn(); };
  showOverlay("sheet-discard");
}
async function openFlow() {
  guarded(async () => {
    try {
      const src = await backend.pickOpen();
      if (src) await openSource(src);
    } catch (e) { fail(e); }
  });
}
async function openSource(src, incoming = false, realName = "", reload = false) {
  await busy(async () => {
    const imp = await backend.invoke("cmd_import_file", { source: src });
    S.source = src; S.name = realName || AB()?.fileName?.(src) || imp.name; S.path = imp.path; S.incoming = incoming;
    S.clear = false; S.stripGps = false; S.safe = false; S.scroll = {};
    if (S.tab === "batch") S.tab = "details"; // a freshly opened file is shown in Details
    $("groups").textContent = ""; // a new file starts with default open/closed groups
    $("q").value = "";
    await refresh(true);
    saveSession(true);
    log(`Opened ${S.name}`);
    if (!incoming) addRecent(src, S.name);
  });
  if (!reload) offerPermission();
}
async function refresh(withPreview) {
  const y = window.scrollY;
  S.info = await backend.invoke("cmd_inspect_file", { path: S.path });
  S.clear = false; S.stripGps = false; S.safe = false;
  render();
  window.scrollTo(0, y);
  loadCover();
  if (withPreview) loadPreview();
}

/* ---------- rendering ---------- */
function render() {
  const has = Boolean(S.info);
  $("btn-save").hidden = !has;
  $("btn-close").hidden = !has;
  $("btn-open").hidden = has;
  if (has) {
    $("title").textContent = S.name;
    $("subtitle").textContent = `${fmtName()} · ${formatBytes(S.info.properties.size_bytes)}`;
    renderDetails(); renderInfo();
  } else {
    $("title").textContent = "Metra"; $("subtitle").textContent = t("app.subtitle");
  }
  renderRaw();
  renderRecent();
  showTab();
}
function setTab(tab, animate = true) {
  S.scroll[S.tab] = window.scrollY;
  const step = TABS.indexOf(tab) - TABS.indexOf(S.tab);
  S.tab = tab;
  if (tab !== "details" && !history.state?.tab && !overlay) history.pushState({ tab: 1 }, "");
  else if (tab === "details" && history.state?.tab) history.back();
  showTab();
  window.scrollTo(0, S.scroll[tab] || 0);
  if (step && animate && !calm()) tabEl(tab).animate([{ opacity: 0, transform: `translateX(${step > 0 ? 10 : -10}px)` }, { opacity: 1, transform: "none" }], { duration: 240, easing: EASE });
}
function showTab() {
  const tab = S.tab;
  $$("#dock button").forEach((b) => b.classList.toggle("on", b.dataset.tab === tab));
  ["details", "info"].forEach((n) => ($(`p-${n}`).hidden = !S.info || n !== tab));
  $("p-batch").hidden = tab !== "batch";
  if (tab === "batch") renderBatchPresets();
  $("empty").hidden = Boolean(S.info) || tab === "batch";
  updateDirty();
}
// Hide the dock and Save pill while the on-screen keyboard is open (viewport shrinks); reset on rotation.
let baseW = innerWidth, baseH = innerHeight;
addEventListener("resize", () => {
  if (innerWidth !== baseW) { baseW = innerWidth; baseH = innerHeight; }
  baseH = Math.max(baseH, innerHeight);
  document.body.classList.toggle("typing", innerHeight < baseH - 140);
});

/* navigator.onLine stays true in an Android WebView without real internet, so ask the native bridge first */
function isOnline() {
  const b = AB();
  try { if (b && typeof b.isOnline === "function") return Boolean(b.isOnline()); } catch { /* fall back below */ }
  return navigator.onLine !== false;
}
function updateMap() {
  const g = activeGps();
  if (!g) return;
  const online = isOnline();
  $("map-off").hidden = online;
  $("map").hidden = !online;
  const key = `${g.lat},${g.lon}`;
  if (VIEW.key !== key) { VIEW.key = key; VIEW.show([g.lat, g.lon], 15); } // otherwise keep the user's pan and zoom
  else if (online) VIEW.draw();
}
addEventListener("online", () => window.__metraNet());
addEventListener("offline", () => window.__metraNet());
window.__metraNet = () => { try { updateMap(); if (overlay === "sheet-gps" && curGpsMode() === "pin" && $("gps-pin").hidden === isOnline()) gpsMode("pin"); } catch { /* UI not ready yet */ } }; // called by the Android NetworkCallback
// Connectivity is handled by the Android NetworkCallback plus online/offline and Details opens.

const CAT_ORDER = ["Description", "Origin", "Camera", "Image", "Advanced photo", "GPS", "Song", "More", "Audio", "Video", "Other attributes", "Other frames", "Legacy ID3v1", "PDF Document"];
/** Location to show: the unsaved edit in Details when there is a valid one, else what the file has. */
function activeGps() {
  if (!S.info) return null;
  if (!S.stripGps && !S.clear) {
    const els = GPS.map(([, k]) => gpsField(k)), v = els.map((el) => gpsNum(el?.value));
    if (els.some((el) => el?.classList.contains("changed")) && !gpsBad(v, true).length) return { lat: v[0], lon: v[1], altitude: v[2], pending: true };
  }
  return S.info.gps || null;
}
function renderGpsState() {
  const i = S.info;
  if (!i) return;
  const g = activeGps(), canGps = Boolean(i.writable && i.can_strip_gps);
  $("gps").hidden = !(g || canGps);
  $("gps-text").textContent = g ? `${g.lat.toFixed(6)}, ${g.lon.toFixed(6)}${g.altitude != null ? ` · ${g.altitude.toFixed(1)} m` : ""}` : "";
  $("gps-unsaved").hidden = !g?.pending;
  $("map-unsaved").hidden = !g?.pending;
  $("btn-gps-copy").hidden = $("btn-maps").hidden = VIEW.frame.hidden = !g;
  if (!g && VIEW.maxed()) history.back();
  $("btn-gps-edit").hidden = $("gps-ask").hidden = !canGps;
  $("gps-ask").textContent = t(g ? "gps.ask.change" : "gps.ask.add");
  $("btn-strip-gps").hidden = S.stripGps || !(i.gps && i.can_strip_gps);
  $("gps-banner").hidden = !S.stripGps;
  $("gps").classList.toggle("pending", S.stripGps);
  updateMap();
}
function setStripGps(v) { S.stripGps = v; renderGpsState(); updateDirty(); }
function renderDetails() {
  const i = S.info, fmt = fmtName();
  $("fmt-label").textContent = i.metadata_format;
  $("fmt-sub").textContent = fmt.startsWith("RAW (") ? `RAW (${fmt.match(/(\w+)\)$/)?.[1] || "camera"})` : fmt;
  $("btn-clear").hidden = !i.can_clear;
  $("btn-sidecar").hidden = !isRawFamily();
  renderGpsState();
  $("btn-safe").hidden = !(i.writable && ["JPEG Image", "PNG Image", "WebP Image", "HEIC Image"].includes(fmt));
  $("safe-banner").hidden = !S.safe;
  $("safe-note").hidden = $("btn-safe").hidden;
  renderPermBanner();
  $("clear-banner").hidden = !S.clear;
  $("groups").classList.toggle("cleared", S.clear);
  $("ro-badge").hidden = Boolean(i.writable) || !(i.fields || []).length;
  $("notes").textContent = (i.notes || []).join(" ");

  
  const by = new Map();
  (i.fields || []).filter((f) => !f.custom).forEach((f) => { if (!by.has(f.category)) by.set(f.category, []); by.get(f.category).push(f); });
  // fixed category order; anything not listed keeps its original order after these
  const rank = (c) => { const n = CAT_ORDER.indexOf(c); return n < 0 ? CAT_ORDER.length : n; };
  const ordered = [...by.entries()].sort((a, b) => rank(a[0]) - rank(b[0]));
  const box = $("groups");
  const wasOpen = new Map($$("#groups details.grp").map((d) => [d.dataset.cat, d.dataset.was ? d.dataset.was === "1" : d.open]));
  box.innerHTML = "";
  if (!by.size) {
    box.innerHTML = `<div class="card note">${t("details.none")}</div>`;
    return;
  }
  let first = true;
  ordered.forEach(([cat, fs]) => {
    const d = document.createElement("details");
    d.className = "card grp";
    d.dataset.cat = cat;
    const filled = fs.filter((f) => f.value).length;
    d.open = wasOpen.has(cat) ? wasOpen.get(cat) : first || (filled > 0 && fs.some((f) => f.editable));
    first = false;
    d.innerHTML = `<summary><span>${esc(tc(cat))}</span><em>${filled}/${fs.length}</em></summary><div class="acc"><div class="rows">${fs.map(rowHtml).join("")}</div></div>`;
    box.appendChild(d);
  });
  filterFields();
}

const STAR = '<svg viewBox="0 0 24 24"><path d="M12 2.5l2.9 6.1 6.6.8-4.9 4.6 1.3 6.6L12 17.3 6.1 20.6l1.3-6.6L2.5 9.4l6.6-.8z"/></svg>';
const hiddenIn = (k, v, kind) => `<input type="hidden" class="f" data-key="${k}" data-kind="${kind}" data-orig="${esc(v)}" value="${esc(v)}" />`;
const tagList = (v) => String(v || "").split(";").map((x) => x.trim()).filter(Boolean);
const tagChips = (v) => tagList(v).map((x) => `<span class="tag">${esc(x)}<button type="button" class="tag-x" data-t="${esc(x)}" aria-label="${esc(t("tag.remove"))}">×</button></span>`).join("");

/** One row per field, chosen by `kind`. */
function rowHtml(f) {
  const k = esc(f.key), label = esc(f.custom ? f.key : tf(f.key));
  if (!f.editable) return `<div class="row ro"><span class="k">${label}</span><span class="v">${esc(f.value) || "—"}</span></div>`;
  let v = f.value;
  const attrs = (val) => `class="in f" data-key="${k}" data-kind="${f.kind}" data-orig="${esc(val)}"`;
  switch (f.kind) {
    case "Rating": {
      const n = parseInt(v, 10) || 0;
      return `<div class="row"><span class="k">${label}</span><div class="stars">${[1, 2, 3, 4, 5].map((i) => `<button type="button" class="star${i <= n ? " on" : ""}" data-n="${i}" aria-label="${i}">${STAR}</button>`).join("")}</div>${hiddenIn(k, n ? String(n) : "", "Rating")}</div>`;
    }
    case "Enum": {
      const o = f.options || [], list = v && !o.includes(v) ? [v, ...o] : o;
      return `<div class="row"><span class="k">${label}</span><div class="choice">${list.map((x) => `<button type="button" class="opt${x === v ? " on" : ""}" data-v="${esc(x)}">${esc(x)}</button>`).join("")}</div>${hiddenIn(k, v, "Enum")}</div>`;
    }
    case "Tags":
      return `<div class="row"><span class="k">${label}</span><div class="tagbox">${tagChips(v)}<input class="tag-add" enterkeyhint="done" placeholder="${esc(t("tag.add"))}" /></div>${hiddenIn(k, tagList(v).join(";"), "Tags")}</div>`;
    case "Date":
      v = toLocalDt(v);
      return `<label class="row"><span class="k">${label}</span><input ${attrs(v)} type="datetime-local" step="1" value="${esc(v)}" /></label>`;
    case "Coordinate":
    case "Number":
      return `<label class="row"><span class="k">${label}</span><input ${attrs(v)} value="${esc(v)}" placeholder="—" inputmode="decimal" /></label>`;
    default:
      if (f.multiline) return `<label class="row"><span class="k">${label}</span><textarea ${attrs(v)} rows="4" placeholder="—">${esc(v)}</textarea></label>`;
      return `<label class="row"><span class="k">${label}</span><input ${attrs(v)} value="${esc(v)}" placeholder="—"${f.key === "Genre" ? ' list="genres"' : ""} /></label>`;
  }
}

/** Sets a field's value and keeps its custom widget (stars, choices, chips) in step. */
function setField(el, v) {
  el.value = v;
  const row = el.closest(".row"), kind = el.dataset.kind;
  if (kind === "Rating") row.querySelectorAll(".star").forEach((b) => b.classList.toggle("on", Number(b.dataset.n) <= Number(v || 0)));
  else if (kind === "Enum") row.querySelectorAll(".opt").forEach((b) => b.classList.toggle("on", b.dataset.v === v));
  else if (kind === "Tags") renderTagBox(row);
  el.dispatchEvent(new Event("input", { bubbles: true }));
}
function renderTagBox(row) {
  const box = row.querySelector(".tagbox"), inp = box.querySelector(".tag-add");
  box.querySelectorAll(".tag").forEach((n) => n.remove());
  inp.insertAdjacentHTML("beforebegin", tagChips(row.querySelector(".f").value));
}
function addTags(row, text) {
  const h = row.querySelector(".f"), cur = tagList(h.value);
  String(text).split(/[;,\n]/).map((x) => x.trim()).filter(Boolean).forEach((x) => { if (!cur.some((c) => c.toLowerCase() === x.toLowerCase())) cur.push(x); });
  setField(h, cur.join(";"));
}
const commitTags = () => $$("#groups .tag-add").forEach((i) => { if (i.value.trim()) { addTags(i.closest(".row"), i.value); i.value = ""; } });

$("groups").addEventListener("click", (e) => {
  const x = e.target.closest(".tag-x");
  if (x) {
    const row = x.closest(".row"), h = row.querySelector(".f");
    setField(h, tagList(h.value).filter((v) => v !== x.dataset.t).join(";"));
    return;
  }
  const st = e.target.closest(".star"), op = e.target.closest(".opt");
  if (!st && !op) return;
  const row = e.target.closest(".row"), h = row.querySelector(".f");
  if (st) setField(h, h.value === st.dataset.n ? "" : st.dataset.n);
  else setField(h, h.value === op.dataset.v ? "" : op.dataset.v);
});
$("groups").addEventListener("keydown", (e) => {
  const inp = e.target.closest(".tag-add");
  if (!inp) return;
  const row = inp.closest(".row");
  if (e.key === "Enter" || e.key === "," || e.key === ";") { e.preventDefault(); addTags(row, inp.value); inp.value = ""; }
  else if (e.key === "Backspace" && !inp.value) { const h = row.querySelector(".f"), l = tagList(h.value); if (l.length) setField(h, l.slice(0, -1).join(";")); }
});
$("groups").addEventListener("focusout", (e) => {
  const inp = e.target.closest(".tag-add");
  if (inp && inp.value.trim()) { addTags(inp.closest(".row"), inp.value); inp.value = ""; }
});
$("groups").addEventListener("input", (e) => {
  const el = e.target;
  if (!el.classList.contains("f") && !el.classList.contains("fk")) return;
  const row = el.closest(".row");
  const v = row.querySelector(".f");
  const ch = v.value !== (v.dataset.orig || "");
  v.classList.toggle("changed", ch);
  row.classList.toggle("changed", ch);
  const tb = row.querySelector(".tagbox");
  if (tb) tb.classList.toggle("changed", ch);
  updateDirty();
});
function addFieldRow(key = "", val = "") {
  let grp = $("groups").querySelector(".grp.custom");
  if (!grp) {
    grp = document.createElement("details");
    grp.className = "card grp custom"; grp.open = true;
    grp.innerHTML = `<summary><span>${esc(t("new.fields"))}</span></summary><div class="acc"><div class="rows"></div></div>`;
    $("groups").appendChild(grp);
  }
  const row = document.createElement("div");
  row.className = "row";
  row.innerHTML = `<input class="in fk" placeholder="${esc(t("field.key"))}" maxlength="79" value="${esc(key)}" /><input class="in f" data-kind="Text" data-orig="" placeholder="${esc(t("field.value"))}" value="${esc(val)}" />`;
  row.querySelector(".f").style.marginTop = "6px";
  grp.querySelector(".rows").appendChild(row);
  return row;
}

function renderInfo() {
  const p = S.info.properties;
  const rows = [[t("info.name"), S.name], [t("info.type"), p.detected_format], [t("info.mime"), p.mime_type], [t("info.size"), `${formatBytes(p.size_bytes)} (${p.size_bytes.toLocaleString()} B)`], [t("info.magic"), p.magic_hex || "—", "mono"], [t("info.sha"), p.sha256, "mono tap"]];
  $("props").innerHTML = rows.map(([k, v, c]) => `<div class="kvs"><span>${esc(k)}</span><b class="${c || ""}" ${c && c.includes("tap") ? 'data-copy="1"' : ""}>${esc(v)}</b></div>`).join("");
  S.orig = { m: isoToLocal(p.modified_iso), a: isoToLocal(p.accessed_iso), ro: p.readonly };
  $("in-mtime").value = S.orig.m; $("in-atime").value = S.orig.a; $("in-ro").checked = p.readonly;
  S.orig.m = $("in-mtime").value; S.orig.a = $("in-atime").value; // the input drops ":00" seconds; compare like with like
  $("ts-note").textContent = isAndroid ? t("info.android") : "";
  renderHex();
}
let hexCopyText = "";
function renderHex() {
  const hex = String((S.info && S.info.properties.header_hex) || (S.info && S.info.properties.magic_hex) || "").replace(/[^0-9A-Fa-f]/g, "").toUpperCase();
  const bytes = hex.match(/.{1,2}/g) || [];
  const lines = [];
  for (let i = 0; i < bytes.length; i += 16) {
    const chunk = bytes.slice(i, i + 16);
    const hexPart = chunk.map((b, j) => j === 8 ? ` ${b}` : b).join(" ").padEnd(49, " ");
    const ascii = chunk.map((b) => {
      const n = parseInt(b, 16);
      return n >= 32 && n <= 126 ? String.fromCharCode(n) : ".";
    }).join("");
    lines.push(`${i.toString(16).toUpperCase().padStart(8, "0")}  ${hexPart}  |${ascii}|`);
  }
  hexCopyText = lines.join("\n");
  $("hex-view").textContent = hexCopyText || t("hex.empty");
  $("hex-size").textContent = t("hex.bytes", { n: bytes.length });
  $("hex-card").hidden = bytes.length === 0;
}
$("hex-copy").addEventListener("click", () => { if (hexCopyText) copyText(hexCopyText); else toast(t("toast.nocopy"), "err"); });
$("props").addEventListener("click", (e) => { const b = e.target.closest("[data-copy]"); if (b) copyText(b.textContent); });
["in-mtime", "in-atime", "in-ro"].forEach((id) => $(id).addEventListener("input", updateDirty));
$("btn-now").addEventListener("click", () => {
  const n = isoToLocal(new Date().toISOString().slice(0, 19));
  $("in-mtime").value = n; $("in-atime").value = n; updateDirty();
});

/* ---------- preview + lightbox ---------- */
async function scaled(blob) {
  const b = await createImageBitmap(blob);
  const r = Math.min(1, 900 / b.width), w = Math.round(b.width * r), h = Math.round(b.height * r);
  const c = document.createElement("canvas"); c.width = w; c.height = h;
  c.getContext("2d").drawImage(b, 0, 0, w, h); b.close();
  return c.toDataURL("image/jpeg", 0.82);
}
const ORIENTATIONS = ["Normal", "Mirror horizontal", "Rotate 180", "Mirror vertical", "Mirror horizontal and rotate 270 CW", "Rotate 90 CW", "Mirror horizontal and rotate 90 CW", "Rotate 270 CW"];
const orientOf = (info) => ORIENTATIONS.indexOf(info?.fields?.find((f) => f.key === "Orientation")?.value) + 1; // 0 = unknown
/** True when a JPEG has its own EXIF orientation: the WebView already applies that one. */
function hasExifOrientation(u) {
  if (u[0] !== 0xff || u[1] !== 0xd8) return false;
  for (let p = 2; p + 4 <= u.length && u[p] === 0xff && u[p + 1] !== 0xda; p += 2 + ((u[p + 2] << 8) | u[p + 3])) {
    if (u[p + 1] !== 0xe1 || String.fromCharCode(...u.subarray(p + 4, p + 8)) !== "Exif") continue;
    const t = p + 10, le = u[t] === 0x49;
    const n16 = (o) => (le ? u[o] | (u[o + 1] << 8) : (u[o] << 8) | u[o + 1]);
    const n32 = (o) => (le ? n16(o) + n16(o + 2) * 65536 : n16(o) * 65536 + n16(o + 2));
    const ifd = t + n32(t + 4);
    for (let i = 0, n = n16(ifd); i < n; i++) if (n16(ifd + 2 + i * 12) === 0x0112) return true;
  }
  return false;
}
/** Embedded RAW previews often lack EXIF: apply the RAW file's orientation here, never twice. */
async function uprightBlob(buf, o) {
  const blob = new Blob([buf], { type: sniff(buf) });
  if (!(o > 1) || hasExifOrientation(new Uint8Array(buf))) return blob;
  const b = await createImageBitmap(blob);
  if (o >= 5 && b.height > b.width) { b.close(); return blob; } // pixels are stored upright already
  const k = Math.min(1, 2560 / Math.max(b.width, b.height)), w = Math.round(b.width * k), h = Math.round(b.height * k);
  const c = document.createElement("canvas"), x = c.getContext("2d");
  c.width = o >= 5 ? h : w; c.height = o >= 5 ? w : h;
  x.setTransform(...[[-1, 0, 0, 1, w, 0], [-1, 0, 0, -1, w, h], [1, 0, 0, -1, 0, h], [0, 1, 1, 0, 0, 0], [0, 1, -1, 0, h, 0], [0, -1, -1, 0, h, w], [0, -1, 1, 0, 0, w]][o - 2]);
  x.drawImage(b, 0, 0, w, h); b.close();
  return new Promise((res) => c.toBlob((r) => res(r || blob), "image/jpeg", 0.9));
}
async function nativePreview(path, maxPx) {
  try {
    if (AB() && typeof AB().decodePreview === "function") {
      const b64 = await AB().decodePreview(path, maxPx);
      if (b64) return `data:image/jpeg;base64,${b64}`;
    }
  } catch {}
  return "";
}
function setPhotoBackground(src) {
  if (src) document.documentElement.style.setProperty("--metra-photo-bg", `url("${src}")`);
  else document.documentElement.style.removeProperty("--metra-photo-bg");
}
let previewTok = 0;
async function loadPreview() {
  const tok = ++previewTok;
  if (S.full && S.full.startsWith("blob:")) URL.revokeObjectURL(S.full);
  S.full = null;
  setPhotoBackground("");
  const mime = S.info.properties.mime_type, fmt = fmtName();
  const rawLike = fmt === "TIFF / RAW Image" || fmt.startsWith("RAW (");
  const previewable = rawLike || /^image\/(jpeg|png|gif|webp|heic|heif)$/.test(mime);
  // RAW/TIFF stay hidden until an embedded JPEG is actually found; normal images reserve the space (no layout jump)
  $("preview").hidden = rawLike || !previewable;
  $("preview-img").removeAttribute("src");
  $("preview-none").hidden = true;
  if (!previewable) return;
  try {
    let buf, type = mime;
    if (/^image\/(heic|heif)$/i.test(mime)) {
      const native = await nativePreview(S.path, 1600);
      if (native) {
        if (tok !== previewTok) return;
        $("preview-img").src = native;
        $("preview").hidden = false;
        S.full = native;
        setPhotoBackground(native);
        return;
      }
    }
    if (rawLike) {
      buf = await backend.invoke("cmd_read_preview", { path: S.path });
      if (!buf || !buf.byteLength) {
        const native = await nativePreview(S.path, 1600);
        if (native) {
          if (tok !== previewTok) return;
          $("preview-img").src = native;
          $("preview").hidden = false;
          S.full = native;
          setPhotoBackground(native);
          return;
        }
        $("preview-none").hidden = false;
        return;
      } // RAW without a preview: say so
    } else buf = await backend.invoke("cmd_read_bytes", { path: S.path, maxBytes: 25e6 });
    const blob = rawLike ? await uprightBlob(buf, orientOf(S.info)) : new Blob([buf], { type });
    const thumb = await scaled(blob);
    if (tok !== previewTok) return; // another file was opened meanwhile
    S.full = URL.createObjectURL(blob);
    setPhotoBackground(S.full);
    $("preview-img").src = thumb;
    $("preview").hidden = false;
    smallThumb(blob).then((u) => patchRecent(S.source, { thumb: u }, tok)).catch(() => {});
  } catch { if (tok === previewTok) { $("preview").hidden = true; $("preview-none").hidden = !rawLike; } /* undecodable image: no preview */ }
}

/* lightbox: zoom is always anchored at the pinch midpoint / cursor / tap, relative to the stage centre */
const LB = { s: 1, x: 0, y: 0, mx: 0, my: 0, pts: new Map(), d0: 0, s0: 1, tap: null };
let lbPendingTap = null;
function lbCancelPendingTap() {
  if (lbPendingTap) clearTimeout(lbPendingTap.timer);
  lbPendingTap = null;
  LB.tap = null;
}
function lbSingleTap() { $("lightbox").classList.toggle("lb-clean"); }
function lbDoubleTap(x, y) {
  if (LB.s > 1) { LB.s = 1; lbApply(true); } else lbZoomAt(2.5, x, y, true);
}
function lbApply(smooth = false) {
  LB.s = clamp(LB.s, 1, 6);
  const img = $("lb-img"), stage = $("lb-stage");
  if (LB.s === 1) LB.x = LB.y = 0;
  else {
    const maxX = Math.max(0, (img.offsetWidth * LB.s - stage.clientWidth) / 2);
    const maxY = Math.max(0, (img.offsetHeight * LB.s - stage.clientHeight) / 2);
    LB.x = clamp(LB.x, -maxX, maxX);
    LB.y = clamp(LB.y, -maxY, maxY);
  }
  img.classList.toggle("smooth", smooth); // only discrete zooms animate; fingers and wheel follow at once
  img.style.transform = `translate(${LB.x}px,${LB.y}px) scale(${LB.s})`;
  $("lb-zoom").textContent = `${Math.round(LB.s * 100)}%`;
}
function lbZoomAt(nextS, cx, cy, smooth) {
  const r = $("lb-stage").getBoundingClientRect();
  const fx = cx - (r.left + r.width / 2), fy = cy - (r.top + r.height / 2);
  const newS = clamp(nextS, 1, 6);
  LB.x = fx - (fx - LB.x) * (newS / LB.s);
  LB.y = fy - (fy - LB.y) * (newS / LB.s);
  LB.s = newS;
  lbApply(smooth);
}
const lbCenter = () => { const r = $("lb-stage").getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; };
function openLightbox(src) {
  if (!src) return;
  $("lightbox").classList.remove("lb-batch", "lb-noimg", "lb-clean"); $("lb-panel").hidden = true; $("lb-tile").hidden = true; $("lb-img").hidden = false;
  $("lb-img").src = src; LB.s = 1; lbApply(); showOverlay("lightbox");
}
$("preview").addEventListener("click", () => openLightbox(S.full));
$("cover-img").addEventListener("click", () => openLightbox(S.cover.url));
$("cover-img").addEventListener("keydown", (e) => { if (e.key === "Enter") openLightbox(S.cover.url); });
$("lb-close").addEventListener("click", closeOverlay);
$("lb-in").addEventListener("click", () => lbZoomAt(LB.s + 0.5, ...lbCenter(), true));
$("lb-out").addEventListener("click", () => lbZoomAt(LB.s - 0.5, ...lbCenter(), true));
$("lb-zoom").addEventListener("click", () => { LB.s = 1; lbApply(true); });
const lbs = $("lb-stage");
const pd = () => { const [a, b] = [...LB.pts.values()]; return Math.hypot(a[0] - b[0], a[1] - b[1]); };
const pmid = () => { const [a, b] = [...LB.pts.values()]; return [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2]; };
lbs.addEventListener("pointerdown", (e) => {
  lbs.setPointerCapture(e.pointerId);
  if (!LB.pts.size) {
    const tap = { x: e.clientX, y: e.clientY, prior: null, moved: false };
    if (lbPendingTap) {
      const dt = Date.now() - lbPendingTap.time;
      if (dt <= 320 && Math.hypot(e.clientX - lbPendingTap.x, e.clientY - lbPendingTap.y) <= 32) {
        clearTimeout(lbPendingTap.timer);
        tap.prior = lbPendingTap;
        lbPendingTap = null;
      }
    }
    LB.tap = tap;
  }
  LB.pts.set(e.pointerId, [e.clientX, e.clientY]);
  if (LB.pts.size === 2) {
    if (LB.tap && LB.tap.prior) lbSingleTap();
    LB.tap = null;
    LB.d0 = pd(); LB.s0 = LB.s; [LB.mx, LB.my] = pmid();
  }
});
lbs.addEventListener("pointermove", (e) => {
  const prev = LB.pts.get(e.pointerId);
  if (!prev) return;
  if (LB.tap && LB.pts.size === 1 && Math.hypot(e.clientX - LB.tap.x, e.clientY - LB.tap.y) > 8) LB.tap.moved = true;
  LB.pts.set(e.pointerId, [e.clientX, e.clientY]);
  if (LB.pts.size === 2) {
    const [mx, my] = pmid();
    lbZoomAt(LB.s0 * (pd() / LB.d0), mx, my); // zoom about the fingers' midpoint...
    LB.x += mx - LB.mx; LB.y += my - LB.my;   // ...and pan with it
    LB.mx = mx; LB.my = my;
    lbApply();
    return;
  }
  if (LB.s > 1) { LB.x += e.clientX - prev[0]; LB.y += e.clientY - prev[1]; lbApply(); }
});
lbs.addEventListener("pointerup", (e) => {
  const tap = LB.tap;
  const isSinglePointer = LB.pts.size === 1 && LB.pts.has(e.pointerId);
  LB.pts.delete(e.pointerId);
  if (!isSinglePointer || !tap) return;
  LB.tap = null;
  if (tap.moved) { if (tap.prior) lbSingleTap(); return; }
  if (tap.prior) { lbDoubleTap(e.clientX, e.clientY); return; }
  const pending = { x: e.clientX, y: e.clientY, time: Date.now(), timer: null };
  pending.timer = setTimeout(() => {
    if (lbPendingTap === pending) { lbPendingTap = null; lbSingleTap(); }
  }, 320);
  lbPendingTap = pending;
});
lbs.addEventListener("pointercancel", (e) => {
  const tap = LB.tap;
  LB.pts.delete(e.pointerId);
  LB.tap = null;
  if (tap && tap.prior) lbSingleTap();
});
lbs.addEventListener("wheel", (e) => { e.preventDefault(); lbZoomAt(LB.s * (e.deltaY < 0 ? 1.15 : 1 / 1.15), e.clientX, e.clientY); }, { passive: false });
$("btn-maps").addEventListener("click", () => {
  const g = activeGps();
  if (!g) return;
  backend.openUrl(`https://www.google.com/maps/search/?api=1&query=${g.lat},${g.lon}`).catch(() => toast(t("toast.mapsfail"), "err"));
});

/* ---------- remove location (GPS only): queued like "Remove all", applied on Save ---------- */
$("btn-strip-gps").addEventListener("click", () => setStripGps(true));
$("btn-gps-undo").addEventListener("click", () => setStripGps(false));

/* ---------- add / change location: fills the GPS fields, so Save and the diff summary work as usual ---------- */
const gpsField = (k) => document.querySelector(`#groups .f[data-key="${k}"]`);
const GPS = [["gps-lat", "Latitude", 90], ["gps-lon", "Longitude", 180], ["gps-alt", "Altitude", 100000]];
// "" → null, junk → NaN; accepts a decimal comma and the " m" the backend puts on altitude
const gpsNum = (s) => { const v = String(s ?? "").trim().replace(/\s*m$/i, "").replace(",", "."); return v === "" ? null : Number(v); };
/** Indexes of the invalid values among [lat, lon, alt]. Latitude and longitude only count as a pair. */
function gpsBad(v, required) {
  const pair = required || v[0] !== null || v[1] !== null;
  return GPS.map(([, , max], i) => i).filter((i) => (v[i] === null ? i < 2 && pair : !(Math.abs(v[i]) <= GPS[i][2])));
}
console.assert(String(gpsBad([91, null, null])) === "0,1" && !gpsBad([null, null, null]).length && !gpsBad([-6.2, 106.8, gpsNum("5,0 m")]).length, "gpsBad");
/** Marks the Details inputs; false when a changed location is invalid. */
function checkFieldGps() {
  const els = GPS.map(([, k]) => gpsField(k));
  const touched = !S.clear && els.some((el) => el?.classList.contains("changed"));
  const bad = touched ? gpsBad(els.map((el) => gpsNum(el?.value)), false) : [];
  $$("#groups .gps-msg").forEach((m) => m.remove());
  els.forEach((el, i) => {
    if (!el) return;
    el.classList.toggle("invalid", bad.includes(i));
    if (bad.includes(i)) el.insertAdjacentHTML("afterend", `<p class="gps-msg" role="alert">${esc(t("gps.bad"))}</p>`);
  });
  return !bad.length;
}
const isGpsField = (el) => GPS.some(([, k]) => el.dataset.key === k);
$("groups").addEventListener("input", (e) => { if (isGpsField(e.target)) checkFieldGps(); });
$("groups").addEventListener("change", (e) => { if (isGpsField(e.target) && !checkFieldGps()) toast(t("gps.bad"), "err"); });

/* Tile maps (Details preview and pin picker): plain Web Mercator tiles, no library. */
// Esri tiles need no API key; their path order is z/y/x.
const esri = (service) => (z, x, y) => `https://server.arcgisonline.com/ArcGIS/rest/services/${service}/MapServer/tile/${z}/${y}/${x}`;
const isDark = () => { const th = document.documentElement.dataset.theme; return th ? th === "dark" : matchMedia("(prefers-color-scheme: dark)").matches; };
const LAYERS = {
  map: { urls: () => (isDark() ? [esri("Canvas/World_Dark_Gray_Base"), esri("Canvas/World_Dark_Gray_Reference")] : [esri("World_Street_Map")]), attr: "© Esri, HERE, Garmin, © OpenStreetMap contributors" },
  sat: { urls: () => [esri("World_Imagery"), esri("Reference/World_Boundaries_and_Places")], attr: "© Esri, Maxar, Earthstar Geographics" },
};
let layer = localStorage.getItem("metra_map_layer") === "sat" ? "sat" : "map";
const MAPS = [];
function setLayer(l) {
  layer = l;
  try { localStorage.setItem("metra_map_layer", l); } catch { /* preference only */ }
  MAPS.forEach((m) => m.syncLayer());
}
/** `id` is the container; its controls are `${id}-tiles`, `-pin`, `-in`, `-out`, `-layer`, `-max`, `-attr`.
 *  `onPlace` makes it a picker; `frame` is the element that goes full screen. */
function tileMap(id, frame, onPlace) {
  const el = $(id), box = $(`${id}-tiles`), pin = $(`${id}-pin`), V = { z: 1, x: 256, y: 256, at: null, key: "" };
  const world = () => 256 * 2 ** V.z;
  const project = (lat, lon) => {
    const s = Math.sin((clamp(lat, -85, 85) * Math.PI) / 180);
    return [((lon + 180) / 360) * world(), (0.5 - Math.log((1 + s) / (1 - s)) / (4 * Math.PI)) * world()];
  };
  const unproject = (x, y) => [
    (Math.atan(Math.sinh(Math.PI * (1 - (2 * clamp(y, 0, world())) / world()))) * 180) / Math.PI,
    ((((x / world()) * 360) % 360) + 360) % 360 - 180,
  ];
  const maxZ = () => (layer === "map" && isDark() ? 16 : 18);
  V.draw = () => {
    if (V.z > maxZ()) { const k = 2 ** (maxZ() - V.z); V.z = maxZ(); V.x *= k; V.y *= k; }
    const w = el.clientWidth, h = el.clientHeight;
    if (!w || !isOnline()) return;
    const left = V.x - w / 2, top = V.y - h / 2, n = 2 ** V.z, tiles = [];
    LAYERS[layer].urls().forEach((url) => {
      for (let tx = Math.floor(left / 256); tx * 256 < left + w; tx++) {
        for (let ty = Math.max(0, Math.floor(top / 256)); ty < n && ty * 256 < top + h; ty++) tiles.push([url(V.z, ((tx % n) + n) % n, ty), tx * 256 - left, ty * 256 - top]);
      }
    });
    const old = [...box.children];
    box.replaceChildren(...tiles.map(([src, x, y]) => {
      const i = old.findIndex((o) => o.getAttribute("src") === src && !o.dataset.bad);
      let img = i >= 0 ? old.splice(i, 1)[0] : null;
      if (!img) {
        img = Object.assign(new Image(), { alt: "", draggable: false });
        img.onerror = () => { img.dataset.bad = "1"; img.style.visibility = "hidden"; };
        img.src = src;
      }
      img.style.transform = `translate(${x}px,${y}px)`;
      return img;
    }));
    pin.hidden = !V.at;
    if (V.at) { const [x, y] = project(...V.at); pin.style.transform = `translate(${x - left}px,${y - top}px)`; }
    if (onPlace) $("pin-read").textContent = V.at ? V.at.map((v) => v.toFixed(6)).join(", ") : t("gps.pinhint");
  };
  V.show = (at, z) => {
    V.at = at; V.z = at ? z : 1;
    [V.x, V.y] = at ? project(...at) : [256, 256];
    V.draw();
  };
  V.syncLayer = () => {
    $$(`#${id}-layer button`).forEach((b) => { b.classList.toggle("on", b.dataset.l === layer); b.setAttribute("aria-pressed", b.dataset.l === layer); });
    $(`${id}-attr`).textContent = LAYERS[layer].attr;
    V.draw();
  };
  /** Zooms around a screen point when given, else around the pin (or the centre). */
  const zoom = (dz, cx, cy) => {
    const z = clamp(V.z + dz, 1, maxZ()), k = 2 ** (z - V.z);
    if (cx !== undefined) {
      const r = el.getBoundingClientRect(), ox = cx - r.left - r.width / 2, oy = cy - r.top - r.height / 2;
      V.z = z; V.x = (V.x + ox) * k - ox; V.y = clamp((V.y + oy) * k - oy, 0, world());
    } else if (V.at) { V.z = z; [V.x, V.y] = project(...V.at); } else { V.z = z; V.x *= k; V.y *= k; }
    V.draw();
  };
  const place = (e) => {
    const r = el.getBoundingClientRect();
    V.at = unproject(V.x + e.clientX - r.left - r.width / 2, V.y + e.clientY - r.top - r.height / 2);
    onPlace(...V.at);
    V.draw();
  };
  // One finger pans (or drags the pin), two pinch-zoom, a tap places the pin, a double tap zooms in.
  const pts = new Map();
  let pinch = null, tap = null, drag = null;
  const pinchNow = () => {
    const [a, b] = [...pts.values()];
    return { d: Math.hypot(a.x - b.x, a.y - b.y) || 1, x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
  };
  const flushTap = () => { if (tap) { clearTimeout(tap.timer); if (onPlace) place(tap); tap = null; } };
  const dropTap = () => { clearTimeout(tap?.timer); tap = null; };
  el.addEventListener("pointerdown", (e) => {
    if (e.target.closest("button, a, .seg")) return;
    if (e.isPrimary) { pts.clear(); pinch = null; }
    pts.set(e.pointerId, { x: e.clientX, y: e.clientY });
    el.setPointerCapture(e.pointerId);
    if (pts.size === 2) {
      drag = null; dropTap();
      const p = pinchNow(), r = el.getBoundingClientRect();
      pinch = { ...p, k: 1 };
      box.style.transformOrigin = `${p.x - r.left}px ${p.y - r.top}px`;
      pin.style.opacity = "0";
    } else if (pts.size === 1) {
      if (tap && Math.hypot(e.clientX - tap.clientX, e.clientY - tap.clientY) > 30) flushTap();
      drag = { x: e.clientX, y: e.clientY, cx: V.x, cy: V.y, pin: Boolean(onPlace && e.target === pin), moved: false };
    }
  });
  el.addEventListener("pointermove", (e) => {
    if (!pts.has(e.pointerId)) return;
    pts.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (pinch) {
      if (pts.size < 2) return;
      pinch.k = clamp(pinchNow().d / pinch.d, 2 ** (1 - V.z), 2 ** (maxZ() - V.z));
      box.style.transform = `scale(${pinch.k})`;
      return;
    }
    if (!drag) return;
    drag.moved ||= Math.hypot(e.clientX - drag.x, e.clientY - drag.y) > 6;
    if (!drag.moved) return;
    dropTap();
    if (drag.pin) return place(e);
    V.x = drag.cx - (e.clientX - drag.x); V.y = clamp(drag.cy - (e.clientY - drag.y), 0, world());
    V.draw();
  });
  const end = (e) => {
    if (!pts.delete(e.pointerId)) return;
    if (pinch) {
      const { k, x, y } = pinch;
      pinch = null;
      box.style.transform = pin.style.opacity = "";
      return zoom(Math.round(Math.log2(k)), x, y);
    }
    const d = drag;
    drag = null;
    if (e.type !== "pointerup" || !d || d.moved) return;
    const { clientX, clientY } = e;
    if (tap) { dropTap(); return zoom(1, clientX, clientY); }
    tap = { clientX, clientY };
    tap.timer = setTimeout(flushTap, 280);
  };
  el.addEventListener("pointerup", end);
  el.addEventListener("pointercancel", end);
  const home = document.createComment("map");
  V.frame = frame;
  V.maxed = () => frame.classList.contains("max");
  V.max = (on) => {
    if (frame !== $("sheet-gps") && on !== V.maxed()) {
      if (on) { frame.before(home); document.body.append(frame); } else home.replaceWith(frame);
    }
    frame.classList.toggle("max", on);
    $(`${id}-max`).querySelector("path").setAttribute("d", on ? "M6 6l12 12M18 6L6 18" : "M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5");
    $(`${id}-max`).setAttribute("aria-pressed", on);
    $(`${id}-max`).setAttribute("aria-label", t(on ? "gps.min" : "gps.max"));
    if (frame !== $("sheet-gps")) setModalOpen(on);
  };
  $(`${id}-max`).addEventListener("click", () => {
    if (V.maxed()) return history.back();
    history.pushState({ max: 1 }, "");
    V.max(true);
  });
  $(`${id}-layer`).addEventListener("click", (e) => { const b = e.target.closest("button"); if (b) setLayer(b.dataset.l); });
  $(`${id}-in`).addEventListener("click", () => zoom(1));
  $(`${id}-out`).addEventListener("click", () => zoom(-1));
  new ResizeObserver(() => V.draw()).observe(el);
  MAPS.push(V);
  return V;
}
const PICK = tileMap("pick", $("sheet-gps"), (lat, lon) => {
  $("gps-lat").value = lat.toFixed(6); $("gps-lon").value = lon.toFixed(6);
  clearGpsErr();
});
const VIEW = tileMap("map", document.querySelector(".map-wrap"));
MAPS.forEach((m) => m.syncLayer());
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => MAPS.forEach((m) => m.draw()));
$("btn-gps-copy").addEventListener("click", () => { const g = activeGps(); if (g) copyText(`${g.lat.toFixed(6)}, ${g.lon.toFixed(6)}`, "gps.copied"); });

function gpsMode(mode) {
  $$("#gps-seg button").forEach((b) => { b.classList.toggle("on", b.dataset.m === mode); b.setAttribute("aria-pressed", b.dataset.m === mode); });
  const online = isOnline();
  $("gps-manual").hidden = mode !== "manual";
  $("gps-pin").hidden = mode !== "pin" || !online;
  $("gps-offline").hidden = mode !== "pin" || online;
  if (mode !== "pin" || !online) { if (PICK.maxed()) history.back(); return; }
  const v = [gpsNum($("gps-lat").value), gpsNum($("gps-lon").value)];
  PICK.show(v[0] !== null && v[1] !== null && !gpsBad([...v, null], true).length ? v : null, 13);
}
const curGpsMode = () => $("gps-seg").querySelector(".on").dataset.m;
$("gps-seg").addEventListener("click", (e) => { const b = e.target.closest("button"); if (b) gpsMode(b.dataset.m); });
$("gps-tomanual").addEventListener("click", () => gpsMode("manual"));
function clearGpsErr() {
  $("gps-err").textContent = "";
  GPS.forEach(([id]) => $(id).classList.remove("invalid"));
}
GPS.forEach(([id]) => $(id).addEventListener("input", clearGpsErr));

$("btn-gps-edit").addEventListener("click", () => {
  GPS.forEach(([id, k]) => { $(id).value = (gpsField(k)?.value || "").replace(/\s*m$/i, ""); });
  clearGpsErr();
  gpsMode("manual");
  showOverlay("sheet-gps");
});
$("gps-apply").addEventListener("click", () => {
  const v = GPS.map(([id]) => gpsNum($(id).value)), bad = gpsBad(v, true);
  clearGpsErr();
  if (bad.length) {
    bad.forEach((i) => $(GPS[i][0]).classList.add("invalid"));
    $("gps-err").textContent = t("gps.bad");
    toast(t("gps.bad"), "err");
    return;
  }
  const [lat, lon, alt] = v;
  setStripGps(false);
  [["Latitude", lat], ["Longitude", lon], ["Altitude", alt]].forEach(([k, v]) => {
    const el = gpsField(k);
    if (!el || (v === null ? !el.value : gpsNum(el.value) === v)) return;
    el.value = v === null ? "" : String(v);
    el.dispatchEvent(new Event("input", { bubbles: true }));
  });
  closeOverlay();
});

/* ---------- XMP sidecar (RAW / TIFF) ---------- */
$("btn-sidecar").addEventListener("click", async () => {
  try {
    const dest = await backend.pickSave(S.name.replace(/\.[^.]+$/, "") + ".xmp");
    if (!dest) return;
    let applied = false;
    await busy(async () => {
      if (dirtyCount()) { await applyEdits(); applied = true; }
      await backend.invoke("cmd_export_sidecar", { workPath: S.path, dest });
      if (applied) await refresh(false);
    });
    toast(t("toast.sidecar"));
  } catch (e) { fail(e); }
});

/* ---------- MP3 cover ---------- */
const sniff = (b) => {
  const m = new Uint8Array(b);
  return m[0] === 0x89 ? "image/png" : m[0] === 0x42 && m[1] === 0x4d ? "image/bmp" : "image/jpeg";
};
function clearCover() {
  if (S.cover.url) URL.revokeObjectURL(S.cover.url);
  S.cover = { source: null, remove: false, has: false, url: null };
  $("cover").hidden = true;
}
async function loadCover() {
  if (!isTagAudio()) { clearCover(); return; }
  $("cover").hidden = false; // show at once so the page does not jump when the cover arrives
  let buf = null;
  try { buf = await backend.invoke("cmd_read_cover", { path: S.path }); } catch { /* no cover */ }
  if (S.cover.url) URL.revokeObjectURL(S.cover.url);
  S.cover = { source: null, remove: false, has: false, url: null };
  if (buf && buf.byteLength) { S.cover.has = true; S.cover.url = URL.createObjectURL(new Blob([buf], { type: sniff(buf) })); }
  renderCover();
}
function renderCover() {
  const c = S.cover, show = Boolean(c.url) && !c.remove;
  $("cover").hidden = false;
  $("cover-img").hidden = !show;
  if (show) $("cover-img").src = c.url;
  $("cover-empty").hidden = show;
  $("cover-note").textContent = c.source ? t("cover.new") : c.remove ? t("cover.willremove") : c.has ? t("cover.embedded") : t("cover.none");
  $("cover-pick").textContent = c.has || c.source ? t("cover.change") : t("cover.add");
  $("cover-remove").hidden = !(c.has || c.source);
  $("cover-remove").textContent = c.remove ? t("cover.undo") : t("cover.remove");
  updateDirty();
}
$("cover-pick").addEventListener("click", async () => {
  try {
    const src = await backend.pickImage();
    if (!src) return;
    const buf = await backend.invoke("cmd_read_source", { source: src, maxBytes: 15e6 });
    const m = new Uint8Array(buf);
    if (!(m[0] === 0xff && m[1] === 0xd8) && m[0] !== 0x89) throw new Error(t("cover.badtype"));
    if (S.cover.source && S.cover.url) URL.revokeObjectURL(S.cover.url);
    else if (S.cover.url) S.cover.old = S.cover.url;
    S.cover.source = src; S.cover.remove = false;
    S.cover.url = URL.createObjectURL(new Blob([buf], { type: sniff(buf) }));
    renderCover();
  } catch (e) { fail(e); }
});
$("cover-remove").addEventListener("click", () => {
  if (S.cover.source) { S.cover.source = null; URL.revokeObjectURL(S.cover.url); S.cover.url = S.cover.old || null; S.cover.remove = false; }
  else S.cover.remove = !S.cover.remove;
  renderCover();
});

/* ---------- save ---------- */
function collectEdits() {
  const edits = changedEls().map((el) => [keyOf(el), el.dataset.kind === "Date" ? fromLocalDt(el.value) : el.value]).filter(([k]) => k);
  // Latitude and Longitude are only valid as a pair.
  if (edits.some(([k]) => k === "Latitude" || k === "Longitude")) {
    ["Latitude", "Longitude"].forEach((k) => {
      if (!edits.some(([x]) => x === k)) edits.push([k, (document.querySelector(`#groups .f[data-key="${k}"]`) || {}).value || ""]);
    });
  }
  // the backend wants a decimal point and no unit
  return edits.map(([k, v]) => (GPS.some(([, g]) => g === k) && v ? [k, String(gpsNum(v))] : [k, v]));
}
async function applyEdits() {
  commitTags();
  if (!checkFieldGps()) throw new Error(t("gps.bad"));
  const path = S.path, fmt = fmtName(), common = { makeBackup: false, saveMode: "replace" };
  const inv = (c, a) => backend.invoke(c, { path, ...a });
  if (S.clear) {
    if (isTagAudio()) await inv("cmd_strip_mp3_tags", common); // any audio format (command name kept for compatibility)
    else await inv("cmd_clear_metadata", common);
  } else if (isTagAudio()) {
    if (changedEls().length || S.cover.source || S.cover.remove) {
      const edits = changedEls().map((el) => [el.dataset.key, el.value]);
      await inv("cmd_save_mp3_tags", { edits, cover: S.cover.source, removeCover: S.cover.remove && !S.cover.source, ...common });
    }
  } else if (changedEls().length) {
    if (!S.info.writable) throw new Error(t("ro.note"));
    await inv("cmd_save_metadata", { edits: collectEdits(), ...common });
  }
  if (!S.clear && rawDiff()) {
    const tags = rawCurrent(), seen = new Set();
    tags.forEach(([k]) => { const l = k.toLowerCase(); if (seen.has(l)) throw new Error(t("raw.dup", { k })); seen.add(l); });
    await inv("cmd_save_raw_tags", { tags, ...common });
  }
  if (S.stripGps && !S.clear) await inv("cmd_strip_gps", { makeBackup: false }); // queued "Remove location"
  if (S.safe && !S.clear) await inv("cmd_safe_share", {});
  if (propsChanged()) await inv("cmd_update_properties", { modifiedIso: localToIso($("in-mtime").value), accessedIso: localToIso($("in-atime").value), readonly: $("in-ro").checked, saveMode: "replace" });
}
/* ---------- export folder, change summary, done sheet ---------- */
const canFolder = () => Boolean(AB() && AB().saveToFolder);
const folderName = () => (canFolder() && AB().exportFolder()) || "Documents/Metra";
/** Saves a working copy to the export folder; null when the bridge can't (desktop preview, Android < 10 without a chosen folder). */
function saveToFolder(path, name, format) {
  if (!canFolder()) return null;
  const r = AB().saveToFolder(path, name, mimeFor(format));
  if (!r) return null;
  const o = JSON.parse(r);
  if (o.fallback) toast(t("save.fallback"), "err");
  return o;
}
function changeList() {
  const out = [];
  if (S.clear) out.push(t("ch.clear"));
  if (S.safe) out.push(t("ch.safe"));
  if (S.stripGps) out.push(t("ch.gps"));
  if (!S.clear) changedEls().forEach((el) => out.push(`${tf(keyOf(el))}: ${el.value ? el.value.slice(0, 80) : t("ch.removed")}`));
  if (S.cover.source || S.cover.remove) out.push(t("ch.cover"));
  if (propsChanged()) out.push(t("ch.times"));
  if (rawDiff()) out.push(t("ch.raw", { n: rawDiff() }));
  return out;
}
function renderPattern() {
  $$(".pattern-seg button").forEach((b) => { b.classList.toggle("on", b.dataset.pat === pattern()); b.setAttribute("aria-pressed", b.dataset.pat === pattern()); });
  if (!S.info) return;
  const name = suggestName();
  const lines = [canFolder() ? t("save.dest", { name, folder: folderName() }) : t("save.destpick", { name })];
  if (!S.incoming) lines.push(t("save.destover", { name: S.name }));
  $("save-dest").textContent = lines.join("\n");
}
$$(".pattern-seg").forEach((seg) => seg.addEventListener("click", (e) => {
  const b = e.target.closest("button"); if (!b) return;
  localStorage.setItem("metra_pattern", b.dataset.pat);
  renderPattern(); updateBatchUi();
}));
let done = null;
function showDone(name, folder, share, safe = false) {
  $("done-title").textContent = t(safe ? "done.safe" : "done.title");
  done = { text: folder ? `${name}\n${folder}` : name, share };
  $("done-sub").textContent = done.text;
  $("done-share").hidden = !(share && AB());
  showOverlay("sheet-done");
}
$("done-share").addEventListener("click", () => done.share());
$("done-copy").addEventListener("click", () => copyText(done.text.replace("\n", " — ")));
$("done-ok").addEventListener("click", closeOverlay);

async function doSave(mode) {
  closeOverlay();
  const safe = S.safe || S.clear;
  await sleep(60); // let the history entry of the closing sheet pop before another sheet opens
  try {
    let saved = null;
    await busy(async () => {
      const name = suggestName(), format = fmtName();
      let dest = S.source;
      if (mode === "copy" && !canFolder()) {
        dest = await backend.pickSave(name);
        if (!dest) { toast(t("save.cancel")); return; }
      }
      await applyEdits();
      const exportTo = (d, backup) => backend.invoke("cmd_export_file", { workPath: S.path, dest: d, makeBackup: backup });
      const shareWork = () => AB().share(S.path, mimeFor(format));
      if (mode === "copy" && canFolder()) {
        const o = saveToFolder(S.path, name, format);
        if (o) saved = [o.name, o.folder, () => AB().shareSaved(o.uri, mimeFor(format))];
        else {
          const d = await backend.pickSave(name); // Android < 10, or the folder could not be written
          if (!d) { await refresh(false); return; }
          await exportTo(d, false);
          saved = [name, "", shareWork];
        }
      } else {
        try {
          await exportTo(dest, mode === "overwrite" && backupOn());
          saved = [mode === "copy" ? name : S.name, "", shareWork];
        } catch (e) {
          if (mode !== "overwrite" || !String(S.source).startsWith("content://")) throw e;
          toast(t("save.readonlyuri"), "err");
          const d2 = await backend.pickSave(name);
          if (!d2) { await refresh(false); return; }
          await exportTo(d2, false);
          saved = [name, "", shareWork];
        }
      }
      await refresh(false);
      saveSession(true);
      log(`Saved (${mode})`);
    });
    if (saved) showDone(...saved, safe);
  } catch (e) { fail(e); }
}
function openSave() {
  commitTags();
  if (!checkFieldGps()) return toast(t("gps.bad"), "err");
  const n = dirtyCount();
  $("save-sub").textContent = n ? plural("save.n", n) : t("save.none");
  $("save-over").hidden = S.incoming;
  if (S.incoming) $("save-sub").textContent += ` ${t("save.incoming")}`;
  $("save-changes").innerHTML = changeList().map((c) => `<li>${esc(c)}</li>`).join("");
  renderPattern();
  showOverlay("sheet-save");
}
$("fab").addEventListener("click", openSave);
$("btn-save").addEventListener("click", openSave);
$("save-copy").addEventListener("click", () => doSave("copy"));
$("save-over").addEventListener("click", () => doSave("overwrite"));
$("discard-no").addEventListener("click", closeOverlay);
function setClear(v) { S.clear = v; $("clear-banner").hidden = !v; $("groups").classList.toggle("cleared", v); updateDirty(); }
$("btn-clear").addEventListener("click", () => setClear(true));
$("btn-clear-undo").addEventListener("click", () => setClear(false));
function setSafe(v) { S.safe = v; $("safe-banner").hidden = !v; updateDirty(); }
$("btn-safe").addEventListener("click", () => { setSafe(true); toast(t("safe.queued"), "ok"); });
$("btn-safe-undo").addEventListener("click", () => setSafe(false));

/* ---------- presets (stored locally) ---------- */
const PRESET_FIELDS = {
  All: ["Title", "Authors", "Subject", "Comments", "Tags", "Copyright", "Genre", "Year"],
  Image: ["Title", "Authors", "Subject", "Comments", "Tags", "Copyright", "Program name"],
  Audio: ["Title", "Authors", "Album", "Album artist", "Genre", "Year", "Conductor", "Mood", "Tags", "Comments", "Copyright"],
  Video: ["Title", "Authors", "Subject", "Comments", "Genre", "Year", "Copyright", "Program name"],
  Document: ["Title", "Authors", "Subject", "Comments", "Tags", "Company", "Manager", "Program name"],
};
const ALIAS = { authors: ["author", "artist"], comments: ["comment"], "program name": ["software", "encoded by"], subject: ["description"], tags: ["keywords"] };
/* Preset categories. "All" presets fit every file type. */
const PRESET_CATS = ["All", "Image", "Audio", "Video", "Document"];
const MEDIA_CAT = { image: "Image", audio: "Audio", video: "Video", document: "Document" };
const PSTORE = "metra_presets_v2";
const fileCat = () => MEDIA_CAT[mediaKind()] || "All";
function loadPresets() {
  try {
    const r = localStorage.getItem(PSTORE);
    if (r) return JSON.parse(r).filter((p) => p && p.id && p.values);
    const old = localStorage.getItem("metra_presets_v1"); // 0.4.x presets: keep them, as "All"
    if (old) return JSON.parse(old).map((p) => ({ ...p, cat: "All", pinned: false }));
  } catch {}
  return [{ id: "default", name: "Copyright", cat: "All", pinned: false, values: { Copyright: "© 2026 Your Name", Authors: "Your Name" } }];
}
const savePresets = (l) => { try { localStorage.setItem(PSTORE, JSON.stringify(l)); } catch {} };
const presetCat = (p) => (PRESET_CATS.includes(p.cat) ? p.cat : "All");
const catLabel = (c) => (c === "All" ? t("presets.all") : t(`presets.cat.${c}`));
const presetCount = (category) => loadPresets().filter((p) => presetCat(p) === category).length;
/** Presets shown under a filter: pinned first, then the rest in saved order. A category also lists the all-type presets. */
function presetsFor(filter, presets = loadPresets()) {
  const l = presets.filter((p) => filter === "All" || presetCat(p) === filter || presetCat(p) === "All");
  return [...l.filter((p) => p.pinned), ...l.filter((p) => !p.pinned)];
}
const PF = { sheet: "All", batch: "All" }; // active category filters
let EDITING_PRESET_ID = null;
const catChips = (cur) => PRESET_CATS.map((c) => `<button type="button" class="pcat${c === cur ? " on" : ""}" data-cat="${esc(c)}" aria-pressed="${c === cur}">${esc(catLabel(c))}<small>${presetCount(c)}</small></button>`).join("");
function updatePresetModeUi() {
  $("preset-save").textContent = t(EDITING_PRESET_ID ? "presets.update" : "presets.save");
  $("preset-cancel").hidden = !EDITING_PRESET_ID;
}
function presetFieldValues() {
  return Object.fromEntries($$(".pf").map((i) => [i.dataset.k, i.value]));
}
function renderPresetFields(values = presetFieldValues()) {
  const cat = PRESET_CATS.includes($("preset-cat").value) ? $("preset-cat").value : "All";
  $("preset-fields").innerHTML = PRESET_FIELDS[cat].map((k) => `<input class="in pf" data-k="${esc(k)}" placeholder="${esc(tf(k))}" value="${esc(values[k] || "")}" />`).join("");
}
function clearPresetForm() {
  $("preset-name").value = "";
  $("preset-cat").value = "All";
  renderPresetFields({});
}
function renderPresets() {
  const values = presetFieldValues();
  $("preset-cats").innerHTML = catChips(PF.sheet);
  const list = presetsFor(PF.sheet);
  $("preset-list").innerHTML = list.length ? list.map((p) => {
    const sum = Object.entries(p.values).map(([k, v]) => `${tf(k)}: ${v}`).join(" · ");
    const pin = Boolean(p.pinned), label = t(pin ? "presets.unpin" : "presets.pin");
    return `<div class="preset${pin ? " pinned" : ""}"><button type="button" class="pin${pin ? " on" : ""}" data-pin="${esc(p.id)}" aria-pressed="${pin}" aria-label="${esc(label)}" title="${esc(label)}">${STAR}</button><div><b>${esc(p.name)}</b><small>${esc(catLabel(presetCat(p)))} · ${esc(sum)}</small></div><span class="preset-actions"><button type="button" class="btn small primary" data-apply="${esc(p.id)}">${esc(t("presets.apply"))}</button><button type="button" class="btn small" data-edit="${esc(p.id)}" aria-label="${esc(t("presets.editAria"))}">${esc(t("presets.edit"))}</button><button type="button" class="icon-btn" data-del="${esc(p.id)}" aria-label="${esc(t("presets.del"))}">✕</button></span></div>`;
  }).join("") : `<p class="note">${t("presets.empty")}</p>`;
  const keep = $("preset-cat").value || PF.sheet;
  $("preset-cat").innerHTML = PRESET_CATS.map((c) => `<option value="${esc(c)}"${c === keep ? " selected" : ""}>${esc(catLabel(c))}</option>`).join("");
  renderPresetFields(values);
  updatePresetModeUi();
}
function openPresetSheet(filter) {
  PF.sheet = filter;
  if (!EDITING_PRESET_ID) $("preset-cat").value = "";
  renderPresets();
  showOverlay("sheet-presets");
}
$("btn-presets").addEventListener("click", () => openPresetSheet(S.info ? fileCat() : "All"));
$("batch-manage-presets").addEventListener("click", () => openPresetSheet(PF.batch));
$("preset-cats").addEventListener("click", (e) => {
  const c = e.target.closest("[data-cat]");
  if (c) { PF.sheet = c.dataset.cat; if (!EDITING_PRESET_ID) $("preset-cat").value = PF.sheet; renderPresets(); }
});
$("preset-cat").addEventListener("change", () => renderPresetFields());
$("preset-list").addEventListener("click", (e) => {
  const a = e.target.closest("[data-apply]"), d = e.target.closest("[data-del]"), pn = e.target.closest("[data-pin]"), ed = e.target.closest("[data-edit]");
  if (pn) { savePresets(loadPresets().map((p) => (p.id === pn.dataset.pin ? { ...p, pinned: !p.pinned } : p))); renderPresets(); renderBatchPresets(); return; }
  if (d) {
    savePresets(loadPresets().filter((p) => p.id !== d.dataset.del));
    if (EDITING_PRESET_ID === d.dataset.del) { EDITING_PRESET_ID = null; clearPresetForm(); $("preset-form").open = false; }
    renderPresets(); renderBatchPresets(); return;
  }
  if (ed) {
    const p = loadPresets().find((x) => x.id === ed.dataset.edit);
    if (!p) return;
    EDITING_PRESET_ID = p.id;
    $("preset-name").value = p.name;
    $("preset-cat").value = presetCat(p);
    renderPresetFields(p.values);
    updatePresetModeUi();
    $("preset-form").open = true;
    $("preset-form").scrollIntoView({ behavior: "smooth", block: "nearest" });
    return;
  }
  if (!a) return;
  const p = loadPresets().find((x) => x.id === a.dataset.apply);
  const inputs = $$("#groups .f").filter((el) => el.dataset.key);
  let ok = 0, total = 0;
  Object.entries(p.values).forEach(([k, v]) => {
    if (!String(v).trim()) return;
    total++;
    const el = findInput(inputs, k);
    if (el) { setField(el, el.dataset.kind === "Tags" ? [...tagList(el.value), ...tagList(v)].join(";") : v); ok++; }
  });
  closeOverlay();
  toast(ok ? plural("presets.applied", ok) + (total > ok ? t("presets.skipped", { n: total - ok }) : "") : t("presets.none"));
});
$("preset-save").addEventListener("click", () => {
  const name = $("preset-name").value.trim(), values = {};
  $$(".pf").forEach((i) => { if (i.value.trim()) values[i.dataset.k] = i.value.trim(); });
  if (!name || !Object.keys(values).length) return toast(t("presets.need"), "err");
  const cat = PRESET_CATS.includes($("preset-cat").value) ? $("preset-cat").value : "All";
  const l = loadPresets();
  if (EDITING_PRESET_ID) {
    savePresets(l.map((p) => p.id === EDITING_PRESET_ID ? { ...p, name, cat, values } : p));
    EDITING_PRESET_ID = null;
    $("preset-form").open = false;
    clearPresetForm(); renderPresets(); renderBatchPresets(); toast(t("presets.updated"));
    return;
  }
  l.push({ id: `p${Date.now()}`, name, cat, pinned: false, values }); savePresets(l);
  clearPresetForm(); renderPresets(); renderBatchPresets(); toast(t("presets.saved"));
});
$("preset-cancel").addEventListener("click", () => {
  EDITING_PRESET_ID = null;
  clearPresetForm();
  $("preset-form").open = false;
  renderPresets();
});

/* ---------- Raw Tag Editor: TXXX (ID3), Vorbis comments, MP4 freeform atoms, PNG text chunks ---------- */
const rawOrig = () => (S.info && S.info.raw_kind ? S.info.raw_tags || [] : []);
const rawRowHtml = (k, v) => `<div class="rrow"><input class="in rk" maxlength="${S.info && S.info.raw_kind === "PNG text" ? 79 : 120}" placeholder="${esc(t("raw.key"))}" aria-label="${esc(t("raw.key"))}" value="${esc(k)}" autocapitalize="off" autocomplete="off" spellcheck="false" /><textarea class="in rv" rows="1" placeholder="${esc(t("raw.value"))}" aria-label="${esc(t("raw.value"))}">${esc(v)}</textarea><span class="rbtns"><button type="button" class="btn small rcopy">${esc(t("done.copy"))}</button><button type="button" class="icon-btn rdel" aria-label="${esc(t("raw.del"))}">✕</button></span></div>`;
function renderRaw() {
  const on = Boolean(S.info && S.info.raw_kind);
  $("raw-card").hidden = !on;
  if (!on) { $("raw-rows").textContent = ""; return; }
  const kind = S.info.raw_kind, label = t(`raw.k.${kind}`);
  $("raw-kind").textContent = label === `raw.k.${kind}` ? kind : label;
  const l = rawOrig();
  $("raw-rows").innerHTML = l.map((r) => rawRowHtml(r.key, r.value)).join("");
  $("raw-empty").hidden = l.length > 0;
}
/** Rows as [name, value]; rows with an empty name or value count as deleted. */
const rawCurrent = () => $$("#raw-rows .rrow").map((r) => [r.querySelector(".rk").value.trim(), r.querySelector(".rv").value]).filter(([k, v]) => k && v.trim());
function rawDiff() {
  if (!S.info || !S.info.raw_kind || S.clear || !$("raw-rows").children.length && !rawOrig().length) return 0;
  const orig = new Map(rawOrig().map((r) => [r.key, r.value])), cur = new Map(rawCurrent());
  let n = 0;
  cur.forEach((v, k) => { if (orig.get(k) !== v) n++; });
  orig.forEach((_, k) => { if (!cur.has(k)) n++; });
  return n;
}
$("raw-add").addEventListener("click", () => {
  $("raw-rows").insertAdjacentHTML("beforeend", rawRowHtml("", ""));
  $("raw-empty").hidden = true;
  $("raw-rows").lastElementChild.querySelector(".rk").focus();
});
$("raw-copyall").addEventListener("click", () => copyText(rawCurrent().map(([k, v]) => `${k}: ${v}`).join("\n")));
$("raw-rows").addEventListener("input", updateDirty);
$("raw-rows").addEventListener("click", (e) => {
  const c = e.target.closest(".rcopy");
  if (c) { const r = c.closest(".rrow"); copyText(`${r.querySelector(".rk").value}: ${r.querySelector(".rv").value}`); return; }
  const d = e.target.closest(".rdel");
  if (!d) return;
  d.closest(".rrow").remove();
  $("raw-empty").hidden = $("raw-rows").children.length > 0;
  updateDirty();
});

/* ---------- batch edit (last tab of the dock) ---------- */
const B = { files: [], preset: null, clear: false, keep: new Set(), out: "files" };
const KEEPS = ["gps", "serial", "date", "camera", "copyright", "rating"];
const baseName = (p) => { const raw = String(p).split(/[\\/]/).pop().split("%2F").pop(); try { return decodeURIComponent(raw); } catch { return raw; } };
const MIME = { "JPEG Image": "image/jpeg", "PNG Image": "image/png", "MP3 Audio": "audio/mpeg", "M4A Audio": "audio/mp4", "FLAC Audio": "audio/flac", "Opus Audio": "audio/opus", "Ogg Vorbis Audio": "audio/ogg", "WAV Audio": "audio/wav", "AIFF Audio": "audio/aiff", "AAC Audio": "audio/aac", "WMA Audio": "audio/x-ms-wma", "MP4 Video": "video/mp4", "M4V Video": "video/x-m4v", "QuickTime Video": "video/quicktime", "3GP Video": "video/3gpp", "AVI Video": "video/x-msvideo", "WMV Video": "video/x-ms-wmv", "ASF Media": "video/x-ms-asf", "PDF Document": "application/pdf", "Word Document": "application/vnd.openxmlformats-officedocument.wordprocessingml.document", "Excel Spreadsheet": "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", "PowerPoint Presentation": "application/vnd.openxmlformats-officedocument.presentationml.presentation", "OpenDocument Text": "application/vnd.oasis.opendocument.text", "OpenDocument Spreadsheet": "application/vnd.oasis.opendocument.spreadsheet", "OpenDocument Presentation": "application/vnd.oasis.opendocument.presentation", "GIF Image": "image/gif", "WebP Image": "image/webp", "TIFF / RAW Image": "image/tiff", "HEIC Image": "image/heic", "AVIF Image": "image/avif", "JPEG XL Image": "image/jxl" };
const mimeFor = (format) => MIME[format] || ""; // "" lets the Android bridge guess from the file name
function batchZipName() {
  const d = new Date(), z = (n) => String(n).padStart(2, "0");
  return `Metra-batch-${d.getFullYear()}${z(d.getMonth() + 1)}${z(d.getDate())}-${z(d.getHours())}${z(d.getMinutes())}.zip`;
}
/** One live line above the button: what will happen -> where it goes. */
function batchSummary() {
  const over = $("batch-over").checked && !isAndroid && B.out !== "zip";
  const dest = B.out === "zip" ? t("batch.out.zip.s") : over ? t("batch.out.over.s") : t("batch.out.files.s");
  const edits = batchEdits();
  const p = B.preset ? loadPresets().find((x) => x.id === B.preset) : null;
  const fieldsOnly = edits.length && !p ? t("batch.sum.fields") : "";
  let what;
  if (B.clear) {
    const k = KEEPS.filter((x) => B.keep.has(x)).map((x) => t(`keep.${x}.s`));
    what = (k.length ? t("batch.sum.keep", { list: k.join(", ") }) : t("batch.sum.clearall")) + (edits.length ? t("batch.sum.then") : "");
  } else what = p ? t("batch.sum.preset", { name: p.name }) : fieldsOnly || t("batch.sum.none");
  return `${what} → ${dest}`;
}
function updateBatchUi() {
  $("batch-count").textContent = B.files.length ? plural("batch.count", B.files.length) : "";
  renderBatchFiles();
  $("batch-clear").checked = B.clear;
  $("batch-keep").hidden = !B.clear;
  $$("[data-keep]").forEach((c) => { c.checked = B.keep.has(c.dataset.keep); });
  $$("#batch-out-seg button").forEach((b) => { b.classList.toggle("on", b.dataset.o === B.out); b.setAttribute("aria-pressed", b.dataset.o === B.out); });
  $("batch-over").disabled = B.out === "zip";
  if (B.out === "zip") $("batch-over").checked = false;
  $("batch-sum").textContent = batchSummary();
  $("batch-run").disabled = !B.files.length;
  const over = $("batch-over").checked && !isAndroid;
  $("batch-run").textContent = over ? t("batch.applyover") : B.out === "zip" ? t("batch.applyzip") : B.preset ? t("batch.applypreset") : t("batch.apply");
}
/* ---------- list / tiles (Recent and Batch) ---------- */
const viewOf = (where) => (localStorage.getItem(`metra_view_${where}`) === "tiles" ? "tiles" : "list");
function syncViewSeg(where) {
  $$(`#${where}-view button`).forEach((b) => { const on = b.dataset.v === viewOf(where); b.classList.toggle("on", on); b.setAttribute("aria-pressed", on); });
}
["recent", "batch"].forEach((where) => $(`${where}-view`).addEventListener("click", (e) => {
  const b = e.target.closest("button"); if (!b) return;
  try { localStorage.setItem(`metra_view_${where}`, b.dataset.v); } catch { /* preference only */ }
  if (where === "batch") renderBatchFiles(); else renderRecent();
}));
const ICONS = {
  image: '<path d="M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4M15.5 9h.01"/>',
  audio: '<path d="M9 18V6l10-2v12M9 18a3 2.5 0 1 1-6 0 3 2.5 0 0 1 6 0zm10-2a3 2.5 0 1 1-6 0 3 2.5 0 0 1 6 0z"/>',
  video: '<path d="M3 6h13v12H3zM16 10l5-3v10l-5-3"/>',
  file: '<path d="M6 3h8l4 4v14H6zM14 3v4h4"/>',
};
const RAW_EXT = /^(dng|cr2|cr3|nef|arw|orf|rw2|pef|srw|raf)$/i;
const extOf = (name) => (/\.([A-Za-z0-9]{1,5})$/.exec(name) || [])[1] || "";
/** Square art of a tile: the thumbnail when there is one, else an icon with a format badge. */
function tileArt(name, thumb, fmt = "") {
  const ext = (extOf(name) || EXT[fmt] || "file").toLowerCase();
  const kind = /^(jpe?g|png|gif|webp|heic|heif|avif|jxl|tiff?)$/.test(ext) || RAW_EXT.test(ext) ? "image"
    : /^(mp3|m4a|flac|ogg|opus|wav|aiff?|aac|wma)$/.test(ext) ? "audio" : /^(mp4|m4v|mov|3gp|avi|wmv|asf|mkv|webm)$/.test(ext) ? "video" : "file";
  const badge = RAW_EXT.test(ext) ? "RAW" : ext.toUpperCase();
  return `<span class="art">${thumb ? `<img src="${esc(thumb)}" alt="" />` : `<svg viewBox="0 0 24 24" aria-hidden="true">${ICONS[kind]}</svg><b>${esc(badge)}</b>`}</span>`;
}
/* Batch thumbnails: made one at a time, only for tiles on screen, kept in memory (never in localStorage). */
const THUMBS = new Map(); // source -> data URL, "" when there is none
const thumbQueue = [];
let thumbBusy = false;
const thumbSeen = new IntersectionObserver((entries) => entries.forEach((en) => {
  if (!en.isIntersecting) return;
  thumbSeen.unobserve(en.target);
  const src = en.target.dataset.src;
  if (!THUMBS.has(src) && !thumbQueue.includes(src)) thumbQueue.push(src);
  pumpThumbs();
}));
async function makeThumb(src) {
  const ext = extOf(baseName(src));
  if (/^(heic|heif)$/i.test(ext) || RAW_EXT.test(ext) || /^tiff?$/i.test(ext)) {
    const imp = await backend.invoke("cmd_peek_import", { source: src });
    const native = await nativePreview(imp.path, 160);
    if (native) {
      const bytes = await (await fetch(native)).arrayBuffer();
      return smallThumb(new Blob([bytes], { type: "image/jpeg" }));
    }
  }
  if (RAW_EXT.test(ext) || /^tiff?$/i.test(ext)) {
    const imp = await backend.invoke("cmd_peek_import", { source: src });
    const buf = await backend.invoke("cmd_read_preview", { path: imp.path });
    if (!buf || !buf.byteLength) return "";
    const info = await backend.invoke("cmd_inspect_file", { path: imp.path });
    return smallThumb(await uprightBlob(buf, orientOf(info)));
  }
  if (ext && !/^(jpe?g|png|gif|webp)$/i.test(ext)) return "";
  return smallThumb(new Blob([await backend.invoke("cmd_read_source", { source: src, maxBytes: 15e6 })])); // a non-image fails to decode
}
async function pumpThumbs() {
  if (thumbBusy || PV.i >= 0) return; // the lightbox owns the preview copy while it is open
  thumbBusy = true;
  while (thumbQueue.length && PV.i < 0) {
    const src = thumbQueue.shift();
    let url = "";
    try { url = await makeThumb(src); } catch { /* badge only */ }
    THUMBS.set(src, url);
    const el = $$("#batch-chips [data-src]").find((n) => n.dataset.src === src);
    if (el && url) el.querySelector(".art").outerHTML = tileArt(baseName(src), url);
  }
  thumbBusy = false;
}
function renderBatchFiles() {
  const tiles = viewOf("batch") === "tiles", box = $("batch-chips");
  syncViewSeg("batch");
  $("batch-view-row").hidden = box.hidden = !B.files.length;
  box.classList.toggle("grid", tiles);
  thumbSeen.disconnect();
  // name = preview, × = remove (separate, roomy touch targets)
  box.innerHTML = B.files.map((f, i) => {
    const name = baseName(f), label = `${esc(t("batch.preview"))}: ${esc(name)}`, rm = `data-rm="${i}" aria-label="${esc(t("batch.remove"))}"`;
    return tiles
      ? `<div class="tile" data-src="${esc(f)}"><button type="button" class="tile-main" data-pv="${i}" aria-label="${label}">${tileArt(name, THUMBS.get(f))}<span class="tile-name">${esc(name)}</span></button><button type="button" class="tile-x" ${rm}><span>×</span></button></div>`
      : `<span class="bchip"><button type="button" class="bname" data-pv="${i}" aria-label="${label}">${esc(name)}</button><button type="button" class="bx" ${rm}>×</button></span>`;
  }).join("");
  if (tiles) box.querySelectorAll("[data-src]").forEach((n) => thumbSeen.observe(n));
}
/** Preset picker of the Batch tab: tap a preset to apply it to every chosen file (typed fields override it). */
function renderBatchPresets() {
  const presets = loadPresets();
  let selected = B.preset ? presets.find((p) => p.id === B.preset) : null;
  if (B.preset && !selected) B.preset = null;
  if (selected && PF.batch !== "All" && presetCat(selected) !== "All" && presetCat(selected) !== PF.batch) {
    PF.batch = presetCat(selected);
  }
  $("batch-pcats").innerHTML = catChips(PF.batch);
  const l = presetsFor(PF.batch, presets);
  $("batch-pchips").innerHTML = l.length ? l.map((p) => `<button type="button" class="pchip${B.preset === p.id ? " on" : ""}" data-pid="${esc(p.id)}" aria-pressed="${B.preset === p.id}">${p.pinned ? "★ " : ""}${esc(p.name)}</button>`).join("") : `<span class="note">${esc(t("presets.empty"))}</span>`;
  const values = selected ? Object.entries(selected.values).filter(([, v]) => String(v).trim()).map(([k, v]) => `${esc(tf(k))}: ${esc(v)}`).join(" · ") : "";
  $("batch-psel").innerHTML = selected ? t("presets.batchsel", { name: esc(selected.name), values }) : "";
  updateBatchUi();
}
$("batch-pcats").addEventListener("click", (e) => { const c = e.target.closest("[data-cat]"); if (c) { PF.batch = c.dataset.cat; renderBatchPresets(); } });
$("batch-pchips").addEventListener("click", (e) => { const c = e.target.closest("[data-pid]"); if (c) { B.preset = B.preset === c.dataset.pid ? null : c.dataset.pid; renderBatchPresets(); } });
/** Selected preset first, then typed fields on top (Tags are merged). */
function batchEdits() {
  const m = new Map(), p = loadPresets().find((x) => x.id === B.preset);
  if (p) Object.entries(p.values).forEach(([k, v]) => { if (String(v).trim()) m.set(k, String(v).trim()); });
  $$(".bf").forEach((i) => { const v = i.value.trim(), k = i.dataset.k; if (v) m.set(k, k === "Tags" && m.has(k) ? `${m.get(k)};${v}` : v); });
  return [...m.entries()];
}
$("btn-batch-big").addEventListener("click", () => setTab("batch"));
$("batch-over-row").hidden = isAndroid;
$("batch-over").addEventListener("change", updateBatchUi);
$("batch-chips").addEventListener("click", (e) => {
  const x = e.target.closest("[data-rm]");
  if (x) { B.files.splice(Number(x.dataset.rm), 1); updateBatchUi(); return; }
  const v = e.target.closest("[data-pv]");
  if (v) openBatchPreview(Number(v.dataset.pv));
});
/** Adds files to the queue: duplicates are skipped, 500 at most. Returns the number of duplicates skipped. */
function addBatchFiles(list) {
  const have = new Set(B.files);
  let dup = 0, full = false;
  for (const f of list) {
    if (have.has(f)) { dup++; continue; }
    if (B.files.length >= 500) { full = true; break; }
    have.add(f); B.files.push(f);
  }
  updateBatchUi();
  if (full) toast(t("batch.full"), "err");
  return dup;
}
$("batch-pick").addEventListener("click", async () => {
  try {
    const r = await backend.pickMany();
    if (!r || (Array.isArray(r) && !r.length)) return;
    const dup = addBatchFiles(Array.isArray(r) ? r : [r]);
    if (dup) toast(t("batch.dupes", { n: dup }));
  } catch (e) { fail(e); }
});
$("batch-clear").addEventListener("change", (e) => { B.clear = e.target.checked; updateBatchUi(); });
$("batch-keep").addEventListener("change", (e) => {
  const c = e.target.closest("[data-keep]"); if (!c) return;
  if (c.checked) B.keep.add(c.dataset.keep); else B.keep.delete(c.dataset.keep);
  updateBatchUi();
});
$("batch-out-seg").addEventListener("click", (e) => { const b = e.target.closest("button"); if (b) { B.out = b.dataset.o; updateBatchUi(); } });
$("batch-fields").addEventListener("input", () => { $("batch-sum").textContent = batchSummary(); });

/* ---------- batch preview: the existing Lightbox, one queued file at a time ----------
   Rust copies the queued file to work/pv (replacing the previous one); the usual read commands then serve it. */
const PV = { i: -1, tok: 0, url: null };
function pvRevoke() {
  if (PV.url) { URL.revokeObjectURL(PV.url); PV.url = null; }
  $("lb-img").removeAttribute("src");
}
function pvClose() {
  PV.tok++; PV.i = -1; pvRevoke();
  $("lightbox").classList.remove("lb-batch", "lb-noimg", "lb-clean");
  $("lb-panel").hidden = true; $("lb-tile").hidden = true; $("lb-img").hidden = false;
  backend.invoke("cmd_peek_clear").catch(() => {});
  pumpThumbs();
}
const pvSize = () => { $("lightbox").style.setProperty("--lb-panel", `${$("lb-panel").offsetHeight + 24}px`); };
function pvTile(info, i) {
  const p = info && info.properties, name = baseName(B.files[i]);
  const ext = (/\.([A-Za-z0-9]{1,5})$/.exec(name) || [])[1] || (p && EXT[p.detected_format]) || "FILE";
  const kind = (info && info.media) || "other";
  $("lb-tile").innerHTML = `<b>${esc(ext.toUpperCase())}</b><span>${esc(t(`lb.kind.${["image", "audio", "video", "document"].includes(kind) ? kind : "other"}`))}</span>`;
  $("lb-img").hidden = true; $("lb-tile").hidden = false;
  $("lightbox").classList.add("lb-noimg");
}
function pvMeta(info) {
  const p = info.properties, f = (k) => (info.fields.find((x) => x.key === k) || {}).value || "";
  const date = f("Date taken") || f("Media created") || f("Date acquired") || (p.created_iso ? p.created_iso.replace("T", " ").slice(0, 19) : "");
  const cam = [f("Camera maker"), f("Camera model")].filter(Boolean).join(" ");
  const art = f("Artist") || f("Authors");
  const row = (k, v) => `<div>${esc(k)}: <b>${esc(v)}</b></div>`;
  return `<div><b>${esc(p.detected_format)}</b> · ${esc(formatBytes(p.size_bytes))}</div>`
    + row(t("lb.date"), date || "—")
    + (cam ? row(t("lb.camera"), cam) : "") + (art ? row(t("lb.artist"), art) : "")
    + row(t("lb.gps"), info.gps ? t("lb.gps.yes") : t("lb.gps.no"));
}
async function pvImage(info, path, tok, i) {
  const mime = info.properties.mime_type, fmt = info.properties.detected_format, kind = info.media;
  const rawLike = fmt === "TIFF / RAW Image" || fmt.startsWith("RAW (");
  let buf = null, type = mime;
  if (/^image\/(heic|heif)$/i.test(mime) || rawLike) {
    const native = await nativePreview(path, 1600);
    if (native) {
      if (tok !== PV.tok) return;
      PV.url = native;
      const im = $("lb-img");
      im.src = native;
      try { await im.decode(); } catch { if (tok === PV.tok) pvTile(info, i); return; }
      if (tok !== PV.tok) return;
      $("lb-tile").hidden = true; im.hidden = false;
      $("lightbox").classList.remove("lb-noimg");
      LB.s = 1; lbApply();
      return;
    }
  }
  if (rawLike) buf = await backend.invoke("cmd_read_preview", { path });
  else if (/^image\/(jpeg|png|gif|webp)$/.test(mime)) buf = await backend.invoke("cmd_read_bytes", { path, maxBytes: 25e6 });
  else if (kind === "audio" || kind === "video") { try { buf = await backend.invoke("cmd_read_cover", { path }); } catch { buf = null; } }
  if (tok !== PV.tok) return;
  if (!buf || !buf.byteLength) return pvTile(info, i);
  if (kind === "audio" || kind === "video") type = sniff(buf);
  const blob = rawLike ? await uprightBlob(buf, orientOf(info)) : new Blob([buf], { type });
  if (tok !== PV.tok) return;
  const url = URL.createObjectURL(blob);
  PV.url = url; // a newer call revokes it through pvRevoke()
  const im = $("lb-img");
  im.src = url;
  try { await im.decode(); } catch { if (tok === PV.tok) pvTile(info, i); return; }
  if (tok !== PV.tok) return;
  $("lb-tile").hidden = true; im.hidden = false;
  $("lightbox").classList.remove("lb-noimg");
  LB.s = 1; lbApply();
}
async function openBatchPreview(i) {
  if (i < 0 || i >= B.files.length) return;
  const tok = ++PV.tok, first = PV.i < 0;
  PV.i = i;
  lbCancelPendingTap();
  pvRevoke(); // every move to another file releases the previous image
  const lb = $("lightbox");
  lb.classList.add("lb-batch"); lb.classList.remove("lb-noimg", "lb-clean");
  $("lb-img").hidden = true; $("lb-tile").hidden = true;
  $("lb-name").textContent = baseName(B.files[i]);
  $("lb-meta").innerHTML = `<div>${i + 1} / ${B.files.length}</div><div>${esc(t("lb.loading"))}</div>`;
  $("lb-prev").disabled = i === 0; $("lb-next").disabled = i === B.files.length - 1;
  $("lb-panel").hidden = false; pvSize();
  if (first) showOverlay("lightbox");
  try {
    const imp = await backend.invoke("cmd_peek_import", { source: B.files[i] });
    if (tok !== PV.tok) return;
    const info = await backend.invoke("cmd_inspect_file", { path: imp.path });
    if (tok !== PV.tok) return;
    $("lb-meta").innerHTML = `<div>${i + 1} / ${B.files.length}</div>${pvMeta(info)}`;
    pvSize();
    await pvImage(info, imp.path, tok, i);
  } catch (e) {
    if (tok !== PV.tok) return;
    $("lb-meta").innerHTML = `<div>${i + 1} / ${B.files.length}</div><div>${esc(t("lb.unreadable"))}</div>`;
    pvTile(null, i); pvSize();
  }
}
$("lb-prev").addEventListener("click", () => openBatchPreview(PV.i - 1));
$("lb-next").addEventListener("click", () => openBatchPreview(PV.i + 1));
$("lb-del").addEventListener("click", () => {
  if (PV.i < 0) return;
  B.files.splice(PV.i, 1);
  updateBatchUi();
  toast(t("batch.removed"));
  if (!B.files.length) closeOverlay(); else openBatchPreview(Math.min(PV.i, B.files.length - 1));
});
// Applies the chosen name pattern; the original extension is kept (or added from the format when the source has none).
function outName(name, format) {
  let n = name || "file";
  const ext = EXT[format];
  if (!/\.[A-Za-z0-9]{1,5}$/.test(n) && ext) n += `.${ext}`;
  const [, base, dot = ""] = /^(.*?)(\.[^.]*)?$/.exec(n);
  const d = new Date(), date = `${d.getFullYear()}${p2(d.getMonth() + 1)}${p2(d.getDate())}`;
  return pattern().replace("{name}", () => base).replace("{date}", date) + dot;
}
const joinPath = (d, n) => `${d}${/\\/.test(d) ? "\\" : "/"}${n}`;
$("batch-run").addEventListener("click", () => {
  const edits = batchEdits();
  if (!edits.length && !B.clear) return toast(t("batch.nothing"), "err");
  // Importing the batch replaces the working folder, so an open file (and its unsaved edits) has to go first.
  guarded(async () => {
    if (S.info) { resetFile(); S.tab = "batch"; showTab(); }
    const names = B.files.slice(0, 3).map(baseName).join(", ") + (B.files.length > 3 ? ", …" : "");
    const dest = B.out === "zip" ? batchZipName() : pattern();
    $("confirm-sub").textContent = `${t("confirm.batch", { n: B.files.length, what: batchSummary() })}\n${names}\n${dest} → ${canFolder() ? folderName() : "…"}`;
    $("confirm-yes").onclick = async () => { closeOverlay(); await sleep(60); runBatch(edits); };
    showOverlay("sheet-confirm");
  });
});
$("confirm-no").addEventListener("click", closeOverlay);
async function runBatch(edits) {
  const zip = B.out === "zip";
  const over = $("batch-over").checked && !isAndroid && !zip;
  try {
    let dir = null, zipDest = null;
    const zipName = batchZipName();
    if (zip) { if (!canFolder()) { zipDest = await backend.pickSave(zipName); if (!zipDest) return; } }
    else if (!over && !canFolder()) { dir = await backend.pickDir(); if (!dir) return; }
    const lines = [], shareLater = [];
    let zipSaved = null;
    let okCount = 0, total = B.files.length;
    await busy(async () => {
      const imps = await backend.invoke("cmd_batch_import", { sources: B.files });
      const res = await backend.invoke("cmd_batch_apply", { paths: imps.map((i) => i.path), edits, clear: B.clear, keep: [...B.keep] });
      const good = [];
      res.forEach((r, i) => { if (r.ok) good.push({ ...r, source: B.files[i] }); else lines.push([r.name, friendly(r.message), false]); });
      const label = $("busy").querySelector("span");
      if (zip) {
        // The archive is written by Rust straight to disk (streamed), then saved once like any other file.
        if (good.length) {
          label.textContent = t("batch.zipping");
          try {
            const zp = await backend.invoke("cmd_batch_zip", { items: good.map((g) => ({ path: g.path, name: outName(g.name, g.format) })), zipName });
            if (canFolder()) {
              zipSaved = saveToFolder(zp, zipName, "");
              if (!zipSaved) {
                if (!AB().shareMany) throw new Error(t("batch.failed"));
                shareLater.push(zp); // Android < 10
              }
            } else if (zipDest) await backend.invoke("cmd_export_file", { workPath: zp, dest: zipDest, makeBackup: false });
            else throw new Error(t("batch.failed"));
            okCount = good.length;
            good.forEach((g) => lines.push([g.name, g.message || "✓", true]));
            lines.push([zipName, t("batch.zipok", { n: good.length }), true]);
          } catch (e) { lines.push([zipName, String((e && e.message) || e), false]); }
        }
      } else for (let i = 0; i < good.length; i++) {
        const g = good[i], target = outName(g.name, g.format);
        label.textContent = t("batch.running", { i: i + 1, n: good.length });
        try {
          if (over) {
            if (String(g.source).startsWith("content://")) throw new Error(t("save.readonlyuri"));
            await backend.invoke("cmd_export_file", { workPath: g.path, dest: g.source, makeBackup: backupOn() });
          } else if (canFolder()) {
            if (!saveToFolder(g.path, target, g.format)) {
              if (!AB().shareMany) throw new Error(t("batch.failed"));
              shareLater.push(g.path); // Android < 10: hand the edited copy to the share sheet instead
            }
          } else if (dir) {
            await backend.invoke("cmd_export_file", { workPath: g.path, dest: joinPath(dir, target), makeBackup: false });
          } else throw new Error(t("batch.failed"));
          okCount++; lines.push([g.name, g.message || "✓", true]);
        } catch (e) { lines.push([g.name, String((e && e.message) || e), false]); }
      }
      label.textContent = t("busy");
      if (shareLater.length) { AB().shareMany(JSON.stringify(shareLater)); toast(t("batch.shared")); }
    });
    const box = $("batch-log");
    box.hidden = false;
    box.innerHTML = lines.map(([n, m, ok]) => `<div class="batch-item${ok ? "" : " bad"}"><span>${esc(n)}</span><span>${esc(m)}</span></div>`).join("");
    toast(`${t("batch.done", { ok: okCount, n: total })}`, okCount === total ? "" : "err");
    log(`Batch: ${okCount}/${total}`);
    if (okCount && !shareLater.length) {
      const where = over ? "" : canFolder() ? (zipSaved ? zipSaved.folder : folderName()) : "";
      showDone(zipSaved ? zipSaved.name : t("batch.done", { ok: okCount, n: total }), where, zipSaved ? () => AB().shareSaved(zipSaved.uri, "application/zip") : null);
    }
  } catch (e) { fail(e); }
}

/* ---------- Open with / Share to Metra (Android intents) ---------- */
let incomingBusy = false;
async function checkIncoming() {
  const b = AB();
  if (!b || !b.takeIncoming || incomingBusy) return false;
  incomingBusy = true;
  try {
    let r = b.takeIncoming(), n = 0;
    while (r === "pending" && n++ < 200) { await sleep(300); r = b.takeIncoming(); }
    if (!r || r === "pending") return false;
    const o = JSON.parse(r);
    const list = Array.isArray(o.files) && o.files.length ? o.files.map((f) => f.path) : o.path ? [o.path] : [];
    if (!list.length && !o.skipped) return false;
    const names = new Map((o.files || []).map((f) => [f.path, f.name]));
    if (o.reload) { // same cache paths, now with the original location
      if (S.incoming && list.includes(S.source)) guarded(async () => { try { await openSource(S.source, true, names.get(S.source), true); toast(t("perm.reloaded")); } catch (e) { fail(e); } });
      return true;
    }
    if (overlay) await new Promise((r) => { addEventListener("popstate", r, { once: true }); closeOverlay(); });
    // The bridge empties its incoming folder on every share, so queue entries from an earlier share are gone.
    B.files = B.files.filter((f) => !/[\\/]incoming[\\/]/.test(f));
    if (o.skipped) toast(t("batch.skipped", { n: o.skipped }), "err");
    if (!list.length) return true;
    if (list.length === 1) {
      guarded(async () => { try { await openSource(list[0], true, names.get(list[0]) || o.name); setTab("details"); } catch (e) { fail(e); } });
    } else {
      // 2+ files shared to Metra: straight into Batch
      guarded(async () => {
        if (S.info) resetFile();
        const dup = addBatchFiles(list);
        setTab("batch");
        if (!o.skipped) toast(dup ? t("batch.dupes", { n: dup }) : t("batch.incoming", { n: list.length }));
      });
    }
    return true;
  } catch (e) { fail(e); return false; } finally { incomingBusy = false; }
}
window.__metraIncoming = () => checkIncoming(); // pushed by the bridge once the copy is done

/* ---------- resume an unfinished edit ---------- */
function restoreEdits(sess) {
  (sess.edits || []).forEach(([k, v]) => {
    const el = $$("#groups .f").find((e) => e.dataset.key === k);
    if (el) setField(el, v);
    else { const row = addFieldRow(k, v); row.querySelector(".f").dispatchEvent(new Event("input", { bubbles: true })); }
  });
  if (sess.props) {
    $("in-mtime").value = sess.props.m; $("in-atime").value = sess.props.a; $("in-ro").checked = sess.props.ro;
  }
  if (sess.clear) setClear(true);
  if (sess.stripGps) setStripGps(true);
  if (sess.safe) setSafe(true);
  if (sess.tab && sess.tab !== "batch") setTab(sess.tab === "raw" ? "info" : sess.tab);
  updateDirty();
}
/** Shows the resume sheet; returns true when it did. `onlyUnsaved` skips sessions with nothing to lose. */
async function offerResume(onlyUnsaved = false) {
  if (S.info) return;
  let sess;
  try { const j = await backend.invoke("cmd_session_load"); if (!j) return; sess = JSON.parse(j); } catch { return; }
  if (!sess || !sess.path) return;
  const unsaved = (sess.edits && sess.edits.length) || sess.clear || sess.stripGps || sess.safe || sess.props;
  if (onlyUnsaved && !unsaved) return;
  $("resume-sub").textContent = t("resume.sub", { name: sess.name }) + (unsaved ? ` ${t("resume.unsaved")}` : "");
  $("resume-yes").onclick = async () => {
    closeOverlay();
    try {
      await busy(async () => {
        S.source = sess.source; S.name = sess.name; S.path = sess.path; S.incoming = Boolean(sess.incoming); S.scroll = {};
        $("groups").textContent = "";
        await refresh(true);
        restoreEdits(sess);
      });
      toast(t("resume.restored"));
    } catch (e) { fail(e); await clearSession(); }
  };
  $("resume-no").onclick = () => { closeOverlay(); clearSession(); };
  showOverlay("sheet-resume");
  return true;
}

/* ---------- recent files (local only) ---------- */
const RSTORE = "metra_recent";
const recentOn = () => localStorage.getItem("metra_recent_on") !== "0";
function loadRecent() {
  try { return JSON.parse(localStorage.getItem(RSTORE) || "[]").filter((r) => r && r.src && r.name).slice(0, 8); } catch { return []; }
}
// Android caps how many grants an app may keep: release the ones no longer listed.
const keepGrants = (l) => AB()?.keepDocuments?.(JSON.stringify(l.map((r) => r.src)));
const saveRecent = (l) => { try { localStorage.setItem(RSTORE, JSON.stringify(l.slice(0, 8))); keepGrants(l.slice(0, 8)); } catch {} };
const openedNow = new Set(); // content:// grants are only certain for the session that picked them
function addRecent(src, name) {
  openedNow.add(src);
  const persist = src.startsWith("content:") && Boolean(recentOn() && AB()?.persistUri?.(src));
  if (recentOn()) saveRecent([{ src, name, persist, fmt: fmtName(), size: S.info.properties.size_bytes, gps: ["image", "video"].includes(mediaKind()) ? (S.info.gps ? "yes" : permMissing() ? "unknown" : "no") : null }, ...loadRecent().filter((r) => r.src !== src)]);
}
function patchRecent(src, patch, tok) {
  if (tok === previewTok) saveRecent(loadRecent().map((r) => (r.src === src ? { ...r, ...patch } : r)));
}
async function smallThumb(blob) {
  const b = await createImageBitmap(blob), k = Math.min(1, 160 / Math.max(b.width, b.height));
  const c = document.createElement("canvas"); c.width = Math.round(b.width * k) || 1; c.height = Math.round(b.height * k) || 1;
  c.getContext("2d").drawImage(b, 0, 0, c.width, c.height); b.close();
  return c.toDataURL("image/jpeg", 0.7);
}
function renderRecent() {
  const l = recentOn() ? loadRecent() : [];
  $("recent").hidden = !l.length;
  const tiles = viewOf("recent") === "tiles", box = $("recent-list");
  syncViewSeg("recent");
  box.classList.toggle("grid", tiles);
  box.innerHTML = l.map((r, i) => {
    const temp = r.src.startsWith("content:") && !r.persist && !openedNow.has(r.src) ? `<small>${esc(t("recent.temp"))}</small>` : "";
    return tiles
      ? `<div class="tile"><button type="button" class="tile-main" data-recent="${i}">${tileArt(r.name, r.thumb, r.fmt)}<span class="tile-name">${esc(r.name)}</span>${temp}</button></div>`
      : `<button type="button" class="btn small" data-recent="${i}"><span>${esc(r.name)}</span>${temp}</button>`;
  }).join("");
}
let pressTimer, pressAt, longPressed = false;
const cancelPress = () => clearTimeout(pressTimer);
function quickLook(r) {
  $("look-img").hidden = !r.thumb;
  if (r.thumb) $("look-img").src = r.thumb; else $("look-img").removeAttribute("src");
  $("look-name").textContent = r.name;
  const rows = [[t("info.type"), r.fmt || "—"], [t("info.size"), r.size != null ? formatBytes(r.size) : "—"], ["GPS", r.gps ? t(`look.gps.${r.gps}`) : "—"]];
  $("look-rows").innerHTML = rows.map(([k, v]) => `<div class="kvs"><span>${esc(k)}</span><b>${esc(v)}</b></div>`).join("");
  showOverlay("sheet-look");
}
$("recent-list").addEventListener("pointerdown", (e) => {
  longPressed = false; cancelPress();
  const b = e.target.closest("[data-recent]"), r = b && loadRecent()[Number(b.dataset.recent)];
  if (!r) return;
  pressAt = [e.clientX, e.clientY];
  pressTimer = setTimeout(() => { longPressed = true; quickLook(r); }, 450);
});
$("recent-list").addEventListener("pointermove", (e) => { if (pressAt && Math.hypot(e.clientX - pressAt[0], e.clientY - pressAt[1]) > 10) cancelPress(); });
["pointerup", "pointercancel", "pointerleave"].forEach((n) => $("recent-list").addEventListener(n, cancelPress));
$("look-close").addEventListener("click", closeOverlay);
$("recent-list").addEventListener("click", async (e) => {
  if (longPressed) { longPressed = false; return; }
  const b = e.target.closest("[data-recent]"); if (!b) return;
  const r = loadRecent()[Number(b.dataset.recent)]; if (!r) return;
  try { await openSource(r.src); } catch (err) {
    log(`Error: ${err}`);
    ask("recent.gone.title", "recent.remove", `${r.name}: ${t("recent.gone")}`, () => {
      saveRecent(loadRecent().filter((x) => x.src !== r.src));
      renderRecent();
    }, "recent.keep");
  }
});
$("opt-recent").checked = recentOn();
$("opt-recent").addEventListener("change", (e) => {
  localStorage.setItem("metra_recent_on", e.target.checked ? "1" : "0");
  if (!e.target.checked) { localStorage.removeItem(RSTORE); keepGrants([]); }
  renderRecent();
});
$("recent-clear").addEventListener("click", () => { localStorage.removeItem(RSTORE); keepGrants([]); renderRecent(); });

/* ---------- export folder setting ---------- */
function renderFolder() {
  $("folder-set").hidden = !canFolder();
  if (canFolder()) $("folder-name").textContent = folderName();
}
$("folder-pick").addEventListener("click", () => AB().pickExportFolder());
$("folder-reset").addEventListener("click", () => { AB().resetExportFolder(); renderFolder(); });
window.__metraFolder = renderFolder;

/* ---------- ACCESS_MEDIA_LOCATION: asked only when a photo or video is opened, never at launch ---------- */
let permPermanent = false;
const permMissing = () => { const b = AB(); return Boolean(b && b.hasMediaLocationPermission && !b.hasMediaLocationPermission()); };
function renderPermBanner() {
  const gpsRead = Boolean(S.info && S.info.gps);
  if (gpsRead && overlay === "sheet-perm") closeOverlay();
  $("perm-banner").hidden = gpsRead || !(permMissing() && ["image", "video"].includes(mediaKind()));
}
let permAsked = false; // at most one prompt per session
function offerPermission() {
  if (permAsked || !permMissing() || (S.info && S.info.gps) || localStorage.getItem("metra_perm_never") || overlay) return;
  if (["image", "video"].includes(mediaKind())) { permAsked = true; showOverlay("sheet-perm"); }
}
function enablePermission() {
  if (permPermanent) AB().openAppSettings(); else AB().requestMediaLocationPermission();
}
$("perm-enable").addEventListener("click", () => { closeOverlay(); enablePermission(); });
$("perm-later").addEventListener("click", closeOverlay);
$("perm-never").addEventListener("click", () => {
  try { localStorage.setItem("metra_perm_never", "1"); } catch {}
  closeOverlay();
  toast(t("perm.neverhint"), "err"); // "err" only for the longer display time
});
$("perm-banner-btn").addEventListener("click", enablePermission);
function renderPermSetting() {
  const has = Boolean(AB()?.hasMediaLocationPermission), off = permMissing();
  $("perm-set").hidden = !has;
  $("perm-state").textContent = t(off ? "perm.off" : "perm.on");
  $("perm-set-btn").textContent = t(off ? "perm.enable" : "perm.manage");
}
$("perm-set-btn").addEventListener("click", () => (permMissing() ? enablePermission() : AB().openAppSettings()));
let permWasMissing = permMissing();
function syncPermission() {
  const off = permMissing(), gained = permWasMissing && !off;
  permWasMissing = off;
  renderPermBanner(); renderPermSetting();
  if (!gained) return;
  if (AB()?.reloadIncoming?.()) checkIncoming(); else toast(t("perm.granted"));
}
window.__metraPerm = (granted, permanent) => {
  permPermanent = Boolean(permanent);
  syncPermission();
  if (!granted) { toast(t("perm.denied"), "err"); if (permPermanent) AB().openAppSettings(); }
};
// also covers a grant made in the system settings screen
document.addEventListener("visibilitychange", () => { if (document.visibilityState === "visible") syncPermission(); });

/* ---------- settings, wiring ---------- */
$("btn-settings").addEventListener("click", () => { $("log").innerHTML = logLines.map(esc).join("<br>") || t("set.nothing"); renderFolder(); renderPattern(); renderPermSetting(); showOverlay("sheet-settings"); });
$("opt-backup").checked = localStorage.getItem("metra_backup") !== "0";
$("opt-backup").addEventListener("change", (e) => { try { localStorage.setItem("metra_backup", e.target.checked ? "1" : "0"); } catch {} });
$("backup-row").hidden = isAndroid;
function resetFile() {
  if (S.full) URL.revokeObjectURL(S.full);
  setPhotoBackground("");
  Object.assign(S, { source: null, name: "", path: null, info: null, full: null, clear: false, stripGps: false, safe: false, scroll: {}, tab: "details", incoming: false });
  clearCover();
  $("preview").hidden = true;
  VIEW.key = "";
  clearSession();
  render();
}
function closeFile() { guarded(() => { resetFile(); toast(t("toast.closed")); }, "exit.dirty", "exit.discard"); }
$("btn-close").addEventListener("click", closeFile);
$("btn-open").addEventListener("click", openFlow);
$("btn-open-big").addEventListener("click", openFlow);
$$("#dock button").forEach((b) => b.addEventListener("click", () => setTab(b.dataset.tab)));

function applyTheme(th) {
  if (th === "auto") document.documentElement.removeAttribute("data-theme"); else document.documentElement.dataset.theme = th;
  $$("#theme-seg button").forEach((b) => { b.classList.toggle("on", b.dataset.t === th); b.setAttribute("aria-pressed", b.dataset.t === th); });
  syncBars();
  MAPS.forEach((m) => m.draw());
}
// system bar icons must follow the in-app theme, not only the phone's
function syncBars() {
  const th = document.documentElement.dataset.theme;
  AB()?.setBars?.(th ? th === "dark" : matchMedia("(prefers-color-scheme: dark)").matches);
}
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", syncBars);
function applyFx(l) { document.documentElement.dataset.fx = l ? "lite" : "full"; }
let lite = (navigator.deviceMemory || 8) <= 2; // low-RAM phones start in smooth mode
try { const v = localStorage.getItem("metra_lite"); if (v !== null) lite = v === "1"; } catch {}
$("opt-lite").checked = lite; applyFx(lite);
$("opt-lite").addEventListener("change", (e) => { applyFx(e.target.checked); try { localStorage.setItem("metra_lite", e.target.checked ? "1" : "0"); } catch {} });
function applyAppearance() {
  let dock = "docked", glass = false, bg = false;
  try {
    dock = localStorage.getItem("metra_dock") === "floating" ? "floating" : "docked";
    glass = localStorage.getItem("metra_glass") === "on";
    bg = glass && localStorage.getItem("metra_bg_image") === "on";
  } catch {}
  document.documentElement.dataset.dock = dock;
  document.documentElement.dataset.glass = glass ? "on" : "off";
  document.documentElement.dataset.bgImage = bg ? "on" : "off";
  $$("#dock-seg button").forEach((b) => { b.classList.toggle("on", b.dataset.dock === dock); b.setAttribute("aria-pressed", b.dataset.dock === dock); });
  $("opt-glass").checked = glass;
  $("opt-bg-image").checked = bg;
  $("opt-bg-image").disabled = !glass;
  $("bg-image-note").hidden = glass;
}
$("dock-seg").addEventListener("click", (e) => {
  const b = e.target.closest("button"); if (!b) return;
  try { localStorage.setItem("metra_dock", b.dataset.dock); } catch {}
  applyAppearance();
});
$("opt-glass").addEventListener("change", (e) => {
  try { localStorage.setItem("metra_glass", e.target.checked ? "on" : "off"); if (!e.target.checked) localStorage.setItem("metra_bg_image", "off"); } catch {}
  applyAppearance();
});
$("opt-bg-image").addEventListener("change", (e) => {
  try { localStorage.setItem("metra_bg_image", e.target.checked ? "on" : "off"); } catch {}
  applyAppearance();
});
applyAppearance();
let theme = "auto";
try { theme = localStorage.getItem("metra_theme") || "auto"; } catch {}
applyTheme(theme);
$("theme-seg").addEventListener("click", (e) => {
  const b = e.target.closest("button"); if (!b) return;
  applyTheme(b.dataset.t);
  try { localStorage.setItem("metra_theme", b.dataset.t); } catch {}
});

/* language: auto-detects the phone language, Settings can override it (same pattern as the theme) */
function applyLangUi() {
  const pref = langPref();
  $$("#lang-seg button").forEach((b) => { b.classList.toggle("on", b.dataset.l === pref); b.setAttribute("aria-pressed", b.dataset.l === pref); });
  applyStatic();
  $("footer-note").textContent = t("set.footer", { v: VERSION });
  renderPresets();
  render();
  if (isTagAudio()) renderCover();
  updateBatchUi();
  renderPattern();
  renderFolder();
  renderPermSetting();
}
$("lang-seg").addEventListener("click", (e) => {
  const b = e.target.closest("button"); if (!b) return;
  setLang(b.dataset.l);
  applyLangUi();
});

(async function boot() {
  if (!isTauri) { await import("./preview.js"); backend = window.__mock; }
  applyLangUi();
  if (await checkIncoming()) return;
  const sc = AB()?.takeShortcut?.() || "";
  if (sc === "batch" || sc === "settings") return runShortcut(sc);
  // unsaved edits from last time come first: opening another file would discard them
  if (!(await offerResume(sc === "open")) && sc === "open") runShortcut(sc);
})();
function runShortcut(sc) {
  if (overlay) hideNow();
  if (sc === "open") openFlow();
  else if (sc === "batch") setTab("batch");
  else if (sc === "settings") $("btn-settings").click();
}
window.__metraShortcut = () => { const sc = AB()?.takeShortcut?.(); if (sc) runShortcut(sc); };

document.addEventListener("contextmenu", (e) => {
  const tag = e.target.tagName;
  if (tag === "INPUT" || tag === "TEXTAREA") return;
  e.preventDefault();
});

/* ---------- 0.8.0 motion: dock pill, accordions, sheet swipe ---------- */
const calm = () => document.documentElement.dataset.fx === "lite" || matchMedia("(prefers-reduced-motion: reduce)").matches;
/* every <details> body lives in .acc from the start, so the first tap never re-parents anything */
$$("details").forEach((d) => {
  const acc = document.createElement("div"), inner = document.createElement("div");
  acc.className = "acc";
  inner.append(...[...d.children].filter((c) => c.tagName !== "SUMMARY"));
  acc.append(inner); d.append(acc);
});
function toggleAcc(d) {
  const acc = d.querySelector(":scope > .acc");
  if (!acc) return void (d.open = !d.open);
  const closing = d.open && !d.classList.contains("closing");
  const from = d.open ? acc.getBoundingClientRect().height : 0; // read before cancel: reverses from mid-way
  const opacity = d.open ? getComputedStyle(acc).opacity : 0;
  acc.anim?.cancel();
  d.open = true;
  d.classList.toggle("closing", closing);
  const done = () => { d.open = !closing; d.classList.remove("closing"); acc.anim?.cancel(); acc.anim = null; };
  if (matchMedia("(prefers-reduced-motion: reduce)").matches || !acc.animate) return done();
  acc.anim = acc.animate(
    [{ height: `${from}px`, opacity }, { height: `${closing ? 0 : acc.scrollHeight}px`, opacity: closing ? 0 : 1 }],
    { duration: calm() ? 140 : 280, easing: "cubic-bezier(.22,1,.36,1)", fill: "forwards" },
  );
  acc.anim.onfinish = done;
}
document.addEventListener("click", (e) => {
  const sum = e.target.closest("summary");
  if (!sum) return;
  e.preventDefault();
  toggleAcc(sum.parentElement);
});

let drag = null;
const dragY = (s, y) => (s.classList.contains("look") ? `translateY(calc(-50% + ${y}px))` : `translateY(${y}px)`);
document.addEventListener("pointerdown", (e) => {
  const handle = e.target.closest(".sheet > .grab, .sheet > h2");
  if (!handle || drag || !e.isPrimary) return;
  drag = { s: handle.parentElement, id: e.pointerId, y0: e.clientY, y: e.clientY, t: e.timeStamp, v: 0 };
  handle.setPointerCapture(e.pointerId);
  drag.s.style.transition = "none";
});
document.addEventListener("pointermove", (e) => {
  if (!drag || e.pointerId !== drag.id) return;
  drag.v = (e.clientY - drag.y) / Math.max(1, e.timeStamp - drag.t);
  drag.y = e.clientY; drag.t = e.timeStamp;
  drag.s.style.transform = dragY(drag.s, Math.max(0, e.clientY - drag.y0));
});
function endDrag(e) {
  if (!drag || e.pointerId !== drag.id) return;
  const { s, y0, y, v, t: last } = drag;
  drag = null;
  const dy = y - y0, flick = v > 0.6 && dy > 24 && e.timeStamp - last < 100;
  const close = e.type === "pointerup" && overlay === s.id && (dy > s.offsetHeight * 0.28 || flick);
  s.style.transition = s.style.transform = "";
  if (close) { s.classList.remove("show"); closeOverlay(); }
}
document.addEventListener("pointerup", endDrag);
document.addEventListener("pointercancel", endDrag);

/* ---------- 0.8.1: sliding thumb + hold-and-drag on .seg, .pcats and the dock ---------- */
function setupRail(rail) {
  let thumb = rail.querySelector(":scope > .thumb");
  if (!thumb) { thumb = document.createElement("i"); thumb.className = "thumb"; thumb.setAttribute("aria-hidden", "true"); rail.prepend(thumb); }
  const buttons = () => [...rail.querySelectorAll(":scope > button")];
  const set = (x, y, w, h) => Object.assign(thumb.style, { transform: `translate(${x}px,${y}px) scale(var(--lift,1))`, width: `${w}px`, height: `${h}px` });
  let drag = null, mute = false;
  const place = () => {
    if (drag?.live) return;
    // .pcats is re-rendered with innerHTML: put the same thumb back and flush, so it still slides from the old spot
    if (thumb.parentNode !== rail) { rail.prepend(thumb); void thumb.offsetWidth; }
    const b = rail.querySelector(":scope > button.on");
    if (b && b.offsetWidth) set(b.offsetLeft, b.offsetTop, b.offsetWidth, b.offsetHeight);
  };
  new MutationObserver(place).observe(rail, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ["class"] });
  new ResizeObserver(place).observe(rail); // window resize, sheet or tab becoming visible
  document.fonts?.ready.then(place);

  const nearest = (x) => {
    const d = (b) => { const r = b.getBoundingClientRect(); return Math.abs(x - (r.left + r.width / 2)); };
    return buttons().sort((a, b) => d(a) - d(b))[0];
  };
  const follow = (x) => {
    const b = nearest(x), list = buttons();
    if (!b) return;
    const r = rail.getBoundingClientRect(), first = list[0], last = list[list.length - 1];
    const left = clamp(x - r.left - rail.clientLeft - b.offsetWidth / 2, first.offsetLeft, last.offsetLeft + last.offsetWidth - b.offsetWidth);
    set(left, b.offsetTop, b.offsetWidth, b.offsetHeight);
    list.forEach((n) => n.classList.toggle("hover", n === b));
  };
  const lift = () => {
    if (!drag || drag.live) return;
    drag.live = true;
    try { rail.setPointerCapture(drag.id); } catch { /* pointer already gone */ }
    rail.classList.add("drag"); thumb.classList.add("lift");
    follow(drag.x);
  };
  rail.addEventListener("pointerdown", (e) => {
    if (drag || !e.isPrimary) return;
    drag = { id: e.pointerId, x: e.clientX, x0: e.clientX, y0: e.clientY, live: false, moved: false, timer: setTimeout(lift, 220) };
  });
  rail.addEventListener("pointermove", (e) => {
    if (!drag || e.pointerId !== drag.id) return;
    drag.x = e.clientX;
    const dx = Math.abs(e.clientX - drag.x0);
    if (dx > 8) { drag.moved = true; lift(); }
    else if (!drag.live && Math.abs(e.clientY - drag.y0) > 8) clearTimeout(drag.timer); // vertical scroll
    if (drag.live) follow(e.clientX);
  });
  const end = (e) => {
    if (!drag || e.pointerId !== drag.id) return;
    const { live, moved, timer, x } = drag;
    clearTimeout(timer); drag = null;
    if (!live) return;
    rail.classList.remove("drag"); thumb.classList.remove("lift");
    buttons().forEach((n) => n.classList.remove("hover"));
    // a cancel without horizontal movement is the page scrolling, not a choice
    const b = e.type === "pointerup" || moved ? nearest(e.type === "pointerup" ? e.clientX : x) : null;
    mute = true; setTimeout(() => (mute = false), 60); // swallow the native click that follows
    if (b && !b.classList.contains("on")) b.click();
    place();
  };
  rail.addEventListener("pointerup", end);
  rail.addEventListener("pointercancel", end);
  rail.addEventListener("click", (e) => { if (mute && e.isTrusted) { e.stopPropagation(); e.preventDefault(); } }, true);
}
$$(".seg, .pcats, .dock").forEach(setupRail);

/* ---------- 0.8.1: field search ---------- */
function filterFields() {
  const q = $("q").value.trim().toLowerCase();
  let hits = 0;
  $$("#groups details.grp").forEach((d) => {
    if (q && !d.dataset.was) d.dataset.was = d.open ? "1" : "0";
    let n = 0;
    d.querySelectorAll(".row").forEach((row) => {
      const text = [row.querySelector(".k")?.textContent, row.querySelector(".v")?.textContent, ...[...row.querySelectorAll(".f, .fk")].map((i) => `${i.dataset.key || ""} ${i.value}`)].join(" ").toLowerCase();
      const ok = !q || text.includes(q);
      row.classList.toggle("qhide", !ok);
      if (ok) n++;
    });
    d.classList.toggle("qhide", Boolean(q) && !n);
    if (q && n) d.open = true;
    if (!q && d.dataset.was) { d.open = d.dataset.was === "1"; delete d.dataset.was; }
    hits += n;
  });
  $("q-none").hidden = !q || hits > 0;
}
$("q").addEventListener("input", filterFields);

/* ---------- 0.8.1: copy / paste metadata (memory only, gone when the app closes) ---------- */
function findInput(inputs, k) {
  const names = [k.toLowerCase(), ...(ALIAS[k.toLowerCase()] || [])];
  return inputs.find((i) => names.includes(i.dataset.key.toLowerCase()));
}
const fieldInputs = () => $$("#groups .f").filter((el) => el.dataset.key);
let clip = [];
$("md-copy").addEventListener("click", () => {
  commitTags();
  const m = new Map((S.info?.fields || []).filter((f) => !f.custom && f.value).map((f) => [f.key, { kind: f.kind, v: f.kind === "Date" ? toLocalDt(f.value) : f.value }]));
  fieldInputs().forEach((el) => (el.value ? m.set(el.dataset.key, { kind: el.dataset.kind, v: el.value }) : m.delete(el.dataset.key)));
  if (!m.size) return toast(t("md.empty"), "err");
  clip = [...m].map(([k, o]) => ({ k, ...o }));
  $("md-paste").disabled = false;
  toast(t("md.copied", { n: clip.length }));
});
/** Copied fields this file can take. Dates only go into date fields, or the input would silently clear itself. */
function pasteTargets() {
  const inputs = fieldInputs();
  return clip.map((c) => ({ ...c, el: findInput(inputs, c.k) })).filter((c) => c.el && (c.kind === "Date") === (c.el.dataset.kind === "Date"));
}
$("md-paste").addEventListener("click", () => {
  const list = pasteTargets();
  if (!list.length || S.clear) return toast(t("md.nofit"), "err");
  $("paste-sub").textContent = t("md.sub", { n: list.length, total: clip.length });
  $("paste-list").innerHTML = list.map((c) => `<label class="keep"><input type="checkbox" checked value="${esc(c.k)}" /><span>${esc(tf(c.k))}: ${esc(c.v.slice(0, 60))}</span></label>`).join("");
  showOverlay("sheet-paste");
});
$("paste-yes").addEventListener("click", () => {
  const picked = new Set($$("#paste-list input:checked").map((i) => i.value));
  const list = pasteTargets().filter((c) => picked.has(c.k));
  list.forEach((c) => setField(c.el, c.v));
  closeOverlay();
  toast(plural("presets.applied", list.length));
});

/* ---------- 0.8.1: strip templates (queued like any edit, written on Save) ---------- */
const TPL = {
  social: ["authors", "author", "artist", "comments", "comment", "company", "manager", "last modified by"],
  work: ["authors", "author", "last modified by", "company", "manager", "comments", "comment", "program name", "software", "encoded by"],
  gps: [],
};
$("strip-tpl").addEventListener("click", (e) => {
  const name = e.target.closest("[data-tpl]")?.dataset.tpl;
  if (!name || !S.info || S.clear) return;
  let n = 0;
  if (name !== "work") {
    if (name === "social" && !$("btn-safe").hidden) { setSafe(true); n++; }
    else if (S.info.gps && S.info.can_strip_gps) { setStripGps(true); n++; }
  }
  fieldInputs().forEach((el) => { if (el.value && TPL[name].includes(el.dataset.key.toLowerCase())) { setField(el, ""); n++; } });
  toast(t(n ? "tpl.queued" : "tpl.none"), n ? "" : "err");
});

/* ---------- 0.8.1: preset export / import ---------- */
/** Validates an exported file. Throws on anything unexpected; unknown fields are dropped. */
function parsePresets(text) {
  const data = JSON.parse(text);
  if (!data || data.type !== "metra-presets" || !Array.isArray(data.presets)) throw new Error("format");
  const known = new Set(Object.values(PRESET_FIELDS).flat());
  const out = data.presets.slice(0, 200).flatMap((p) => {
    if (!p || typeof p.name !== "string" || !p.name.trim() || !p.values || typeof p.values !== "object") return [];
    const values = Object.fromEntries(Object.entries(p.values).filter(([k, v]) => known.has(k) && typeof v === "string" && v.trim()).map(([k, v]) => [k, v.slice(0, 2000)]));
    return Object.keys(values).length ? [{ name: p.name.trim().slice(0, 80), cat: PRESET_CATS.includes(p.cat) ? p.cat : "All", pinned: Boolean(p.pinned), values }] : [];
  });
  if (!out.length) throw new Error("empty");
  return out;
}
$("preset-export").addEventListener("click", () => {
  const presets = loadPresets().map(({ name, cat, pinned, values }) => ({ name, cat, pinned, values }));
  if (!presets.length) return toast(t("presets.empty"), "err");
  const json = JSON.stringify({ type: "metra-presets", version: 1, presets }, null, 2);
  const file = `Metra-presets-${new Date().toISOString().slice(0, 10)}.json`;
  if (AB()?.saveText) {
    const r = AB().saveText(file, json);
    if (!r) return toast(t("io.fail"), "err");
    if (r !== "shared") { const o = JSON.parse(r); toast(t("io.saved", { name: o.name, folder: o.folder })); }
  } else {
    const a = Object.assign(document.createElement("a"), { href: URL.createObjectURL(new Blob([json])), download: file });
    a.click(); URL.revokeObjectURL(a.href);
  }
});
$("preset-import").addEventListener("click", async () => {
  try {
    const src = await backend.pickOpen();
    if (!src) return;
    const buf = await backend.invoke("cmd_read_source", { source: src, maxBytes: 1e6 });
    const sig = (p) => JSON.stringify([p.name, p.cat, Object.entries(p.values).sort()]);
    const list = loadPresets(), have = new Set(list.map(sig));
    const added = parsePresets(new TextDecoder().decode(new Uint8Array(buf))).filter((p) => !have.has(sig(p)) && have.add(sig(p)));
    savePresets([...list, ...added.map((p, i) => ({ id: `p${Date.now()}-${i}`, ...p }))]);
    renderPresets(); renderBatchPresets();
    toast(t("io.imported", { n: added.length }));
  } catch (e) { log(`Import: ${e}`); toast(t("io.bad"), "err"); }
});

/* ---------- 0.8.1: About + manual update check (no request until the button is tapped) ---------- */
const REPO = "z4aaare/Metra-Metadata-Editor";
const newer = (a, b) => {
  const n = (v) => String(v).replace(/^v/i, "").split(/[-+]/)[0].split(".").map((x) => parseInt(x, 10) || 0);
  const x = n(a), y = n(b);
  for (let i = 0; i < 3; i++) if ((x[i] || 0) !== (y[i] || 0)) return (x[i] || 0) > (y[i] || 0);
  return false;
};
let releaseUrl = "";
$("about-v").textContent = VERSION;
$("upd-check").addEventListener("click", async () => {
  const btn = $("upd-check"), status = (k, v) => ($("upd-status").textContent = t(k, v));
  btn.disabled = true; $("upd-open").hidden = true; status("upd.checking");
  const ctl = new AbortController(), timer = setTimeout(() => ctl.abort(), 8000);
  try {
    const res = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`, { headers: { Accept: "application/vnd.github+json" }, signal: ctl.signal });
    if (res.status === 404) return status("upd.norelease");
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    const r = await res.json();
    if (!r.tag_name) throw new Error("no tag");
    if (!newer(r.tag_name, VERSION)) return status("upd.latest", { v: VERSION });
    releaseUrl = `https://github.com/${REPO}/releases/tag/${encodeURIComponent(r.tag_name)}`;
    $("upd-open").hidden = false; status("upd.new", { v: r.tag_name });
  } catch (e) { log(`Update check: ${e}`); status("upd.fail"); }
  finally { clearTimeout(timer); btn.disabled = false; }
});
$("upd-open").addEventListener("click", () => backend.openUrl(releaseUrl).catch(fail));

/* ---------- privacy check: what would leave the phone with this file ---------- */
const PRIVACY = {
  camera: ["camera maker", "camera model", "lens maker", "lens model", "camera serial number"],
  author: ["authors", "author", "artist", "creator", "copyright", "company", "manager", "last modified by"],
};
function privacyFindings() {
  const i = S.info, found = [];
  if (S.clear) return found;
  if (activeGps() && !S.stripGps && !S.safe) found.push({ id: "gps" });
  const inputs = new Map($$("#groups .f").map((el) => [el.dataset.key, el.value]));
  Object.entries(PRIVACY).forEach(([id, keys]) => {
    if (id === "camera" && S.safe) return;
    const f = (i.fields || []).find((f) => keys.includes(f.key.toLowerCase())
      && !(mediaKind() === "audio" && f.key === "Artist") // a performer credit, not the owner of the file
      && String(inputs.has(f.key) ? inputs.get(f.key) : f.value).trim());
    if (f) found.push({ id, cat: f.category });
  });
  return found;
}
function renderPrivacy() {
  const i = S.info, box = $("privacy");
  if (!i) { box.hidden = true; return; }
  const found = privacyFindings();
  // "Safe to share" is only claimed when this format's metadata was actually read.
  const parsed = (i.writable || /^(HEIC|AVIF|JPEG XL) Image$/.test(fmtName())) && !(i.notes || []).some((n) => /parser note/i.test(n));
  const pills = found.length ? found : parsed && !(i.raw_tags || []).length ? [{ id: "safe" }] : [];
  box.hidden = !pills.length;
  box.innerHTML = pills.map((p) => `<button type="button" class="pv-pill${p.id === "safe" ? " ok" : ""}" data-p="${p.id}" data-cat="${esc(p.cat || "")}">${esc(t(`privacy.${p.id}`))}</button>`).join("");
}
$("privacy").addEventListener("click", (e) => {
  const b = e.target.closest("[data-p]"); if (!b) return;
  let el = b.dataset.p === "gps" ? $("gps") : b.dataset.p === "safe" ? $("btn-safe") : $$("#groups details.grp").find((d) => d.dataset.cat === b.dataset.cat);
  if (!el || el.hidden) el = $("fmt-label");
  if (el.tagName === "DETAILS") el.open = true;
  el.scrollIntoView({ behavior: calm() ? "auto" : "smooth", block: "center" });
});

/* ---------- swipe between Details, Info and Batch ---------- */
const TABS = ["details", "info", "batch"];
const NO_SWIPE = "input, textarea, select, .seg, .pcats, .map-wrap, .hex-view, .top, .dock, .fab, .sheet, .lightbox, .scrim";
const EASE = "cubic-bezier(.22,1,.36,1)";
const tabEl = (tab) => $(tab === "batch" ? "p-batch" : S.info ? `p-${tab}` : "empty");
let swipe = null, settle = null;

/* Panels follow the finger. The neighbor is laid over #view at its own saved scroll, so nothing jumps on release. */
let swipeRaf = 0;
function swipeStart() {
  const cur = tabEl(S.tab), at = TABS.indexOf(S.tab);
  const curLeft = cur.offsetLeft, curWidth = cur.offsetWidth, curTop = cur.offsetTop;
  const pill = document.querySelector("#dock > .thumb"), btn = $$("#dock > button");
  const fromBtn = btn[at];
  swipe.cur = cur; swipe.at = at; swipe.w = innerWidth; swipe.locked = true;
  swipe.pill = pill;
  swipe.fromX = fromBtn ? fromBtn.offsetLeft : 0;
  swipe.fromY = fromBtn ? fromBtn.offsetTop : 0;
  swipe.toLeftX = btn[at - 1] ? btn[at - 1].offsetLeft : null;
  swipe.toRightX = btn[at + 1] ? btn[at + 1].offsetLeft : null;
  cur.style.willChange = "transform";
  if (pill) pill.style.willChange = "transform";
  document.documentElement.classList.add("swiping");
  swipe.sides = [-1, 1].map((dir) => {
    const tab = TABS[at + dir];
    if (!tab) return null;
    const el = tabEl(tab);
    if (el === cur) return { tab, dir, el: null };
    if (tab === "batch") renderBatchPresets();
    const top = curTop + window.scrollY - (S.scroll[tab] || 0);
    Object.assign(el.style, { position: "absolute", top: `${top}px`, left: `${curLeft}px`, width: `${curWidth}px`, willChange: "transform", transform: `translate3d(${dir * swipe.w}px,0,0)` });
    el.hidden = false;
    return { tab, dir, el };
  });
}
/* x: finger offset in px; ms: 0 while dragging, else the snap duration */
function swipePaint(s, x, ms) {
  const tr = ms ? `transform ${ms}ms ${EASE}` : "none";
  const move = (el, v) => { el.style.transition = tr; el.style.transform = `translate3d(${v}px,0,0)`; };
  move(s.cur, x);
  s.sides.forEach((n) => n?.el && move(n.el, n.dir * s.w + x));
  if (!s.pill) return;
  const toX = x < 0 ? s.toRightX : s.toLeftX;
  const p = toX !== null ? Math.min(1, Math.abs(x) / s.w) : 0;
  s.pill.style.transition = tr;
  s.pill.style.transform = `translate3d(${s.fromX + (toX !== null ? (toX - s.fromX) * p : 0)}px,${s.fromY}px,0) scale(var(--lift,1))`;
}
function swipeRelease(commit) {
  if (swipeRaf) { cancelAnimationFrame(swipeRaf); swipeRaf = 0; }
  const s = swipe;
  swipe = null;
  if (!s?.locked) return;
  const side = commit ? s.sides[s.x < 0 ? 1 : 0] : null;
  const ms = calm() ? 0 : 280;
  swipePaint(s, side ? -side.dir * s.w : 0, ms);
  const done = () => {
    clearTimeout(timer); settle = null;
    document.documentElement.classList.remove("swiping");
    [s.cur, ...s.sides.map((n) => n?.el)].forEach((el) => {
      if (!el) return;
      el.removeAttribute("style");
      if (el !== s.cur) el.hidden = true;
    });
    if (s.pill) { s.pill.style.transition = ""; s.pill.style.willChange = ""; }
    if (side) setTab(side.tab, false);
  };
  const timer = setTimeout(done, ms);
  settle = done;
}
document.addEventListener("touchstart", (e) => {
  settle?.();
  if (swipe?.locked) return swipeRelease(false); // a second finger
  const p = e.touches[0];
  swipe = e.touches.length === 1 && !overlay && !VIEW.maxed() && !e.target.closest(NO_SWIPE) ? { x0: p.clientX, y0: p.clientY, x: 0, last: p.clientX, t: e.timeStamp, v: 0 } : null;
}, { passive: true });
document.addEventListener("touchmove", (e) => {
  if (!swipe) return;
  const p = e.touches[0], dx = p.clientX - swipe.x0, dy = p.clientY - swipe.y0;
  if (!swipe.locked) {
    if (Math.abs(dx) < 6 && Math.abs(dy) < 6) return;
    if (!e.cancelable || Math.abs(dx) < 1.1 * Math.abs(dy)) return void (swipe = null); // vertical scroll
    swipeStart();
    if (e.cancelable) e.preventDefault();
    swipe.x = swipe.sides[dx < 0 ? 1 : 0] ? dx : dx * 0.22;
    swipePaint(swipe, swipe.x, 0);
    return;
  }
  if (e.cancelable) e.preventDefault();
  swipe.v = (p.clientX - swipe.last) / Math.max(1, e.timeStamp - swipe.t);
  swipe.last = p.clientX; swipe.t = e.timeStamp;
  swipe.x = swipe.sides[dx < 0 ? 1 : 0] ? dx : dx * 0.22; // rubber band at the first and last tab
  if (!swipeRaf) swipeRaf = requestAnimationFrame(() => { swipeRaf = 0; if (swipe?.locked) swipePaint(swipe, swipe.x, 0); });
}, { passive: false });
document.addEventListener("touchend", (e) => {
  if (!swipe) return;
  const { x, v, t: last, w } = swipe;
  const flick = Math.abs(v) > 0.4 && Math.sign(v) === Math.sign(x) && Math.abs(x) > 24 && e.timeStamp - last < 100;
  swipeRelease(!overlay && (Math.abs(x) > w * 0.3 || flick));
}, { passive: true });
document.addEventListener("touchcancel", () => swipeRelease(false), { passive: true });
