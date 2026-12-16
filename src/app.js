"use strict";
/* Metra UI. All file work happens in Rust; this file only renders state and sends commands.
   Edits are applied to a working copy; "Save" exports that copy (or overwrites the source). */

const T = window.__TAURI__;
const isTauri = Boolean(T && T.core);
const isAndroid = /Android/i.test(navigator.userAgent);
const $ = (id) => document.getElementById(id);
const $$ = (sel) => [...document.querySelectorAll(sel)];
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const clamp = (n, a, b) => Math.min(b, Math.max(a, n));

const native = {
  invoke: (c, a) => T.core.invoke(c, a),
  pickOpen: () => T.dialog.open({ multiple: false }),
  pickSave: (name) => T.dialog.save({ defaultPath: name }),
  pickImage: () => T.dialog.open({ multiple: false, filters: [{ name: "Images", extensions: ["jpg", "jpeg", "png"] }] }),
  openUrl: (u) => T.opener.openUrl(u),
};
let backend = native;

const S = {
  source: null, name: "", path: null, info: null, tab: "details",
  clear: false, orig: {}, full: null, scroll: {},
  cover: { source: null, remove: false, has: false, url: null },
};
const EXT = { "JPEG Image": "jpg", "PNG Image": "png", "MP3 Audio": "mp3", "PDF Document": "pdf", "GIF Image": "gif", "WebP Image": "webp" };
let OPTS = {}; // drop-down choices per field, supplied by the backend
const DATES = ["Date taken", "Date acquired"];
const toLocalDt = (v) => (v ? v.replace(/^(\d{4}):(\d\d):(\d\d)[ T]/, "$1-$2-$3T").slice(0, 19) : "");
const fromLocalDt = (v) => (v ? v.replace(/^(\d{4})-(\d\d)-(\d\d)T/, "$1:$2:$3 ").replace(/ (\d\d:\d\d)$/, " $1:00") : "");

/* ---------- feedback: toast, busy, log ---------- */
let toastTimer;
function toast(msg, kind = "") {
  const el = $("toast");
  el.textContent = msg;
  el.className = `toast glass show ${kind}`;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (el.className = "toast glass"), kind ? 4200 : 2200);
}
const logLines = [];
function log(m) {
  logLines.unshift(`${new Date().toLocaleTimeString()}  ${m}`);
  logLines.length = Math.min(logLines.length, 40);
}
function fail(e) {
  const m = String((e && e.message) || e);
  log(`Error: ${m}`);
  toast(m, "err");
}
async function busy(fn) {
  const t = setTimeout(() => $("busy").classList.add("show"), 180);
  try { return await fn(); } finally { clearTimeout(t); $("busy").classList.remove("show"); }
}

/* ---------- overlays (sheets / lightbox) with Android back-button support ---------- */
let overlay = null;
function hideNow() {
  if (!overlay) return;
  $(overlay).classList.remove("show");
  $("scrim").classList.remove("show");
  document.body.classList.remove("modal-open");
  overlay = null;
}
function showOverlay(id) {
  if (overlay) { hideNow(); history.replaceState({ o: id }, ""); } else history.pushState({ o: id }, "");
  overlay = id;
  $(id).classList.add("show");
  document.body.classList.add("modal-open");
  if (id !== "lightbox") $("scrim").classList.add("show");
}
function closeOverlay() { if (overlay) history.back(); }
window.addEventListener("popstate", hideNow);
$("scrim").addEventListener("click", closeOverlay);

/* ---------- helpers ---------- */
const fmtName = () => (S.info ? S.info.properties.detected_format : "");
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
async function copyText(t) {
  try { await navigator.clipboard.writeText(t); toast("Copied"); } catch { toast("Copy not available", "err"); }
}
function suggestName() {
  let n = S.name || "file";
  const ext = EXT[fmtName()];
  if (!/\.[A-Za-z0-9]{1,5}$/.test(n) && ext) n += `.${ext}`;
  return /\.[^.]+$/.test(n) ? n.replace(/(\.[^.]+)$/, "_edited$1") : `${n}_edited`;
}
const backupOn = () => !isAndroid && $("opt-backup").checked;

/* ---------- dirty tracking ---------- */
const propsChanged = () =>
  S.info && ($("in-mtime").value !== S.orig.m || $("in-atime").value !== S.orig.a || $("in-ro").checked !== S.orig.ro);
function dirtyCount() {
  if (!S.info) return 0;
  const c = S.cover;
  return $$("#groups .f.changed").length + (S.clear ? 1 : 0) + (propsChanged() ? 1 : 0) + (c.source || c.remove ? 1 : 0);
}
function updateDirty() {
  const n = dirtyCount();
  $("fab").hidden = n === 0;
  $("fab").textContent = `Save · ${n}`;
}

/* ---------- open / refresh ---------- */
async function guarded(fn) {
  const n = dirtyCount();
  if (!n) return fn();
  $("discard-sub").textContent = `You have ${n} unsaved change${n > 1 ? "s" : ""}.`;
  $("discard-yes").onclick = () => { closeOverlay(); S.clear = false; fn(); };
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
async function openSource(src) {
  await busy(async () => {
    const imp = await backend.invoke("cmd_import_file", { source: src });
    S.source = src; S.name = imp.name; S.path = imp.path;
    S.clear = false; S.scroll = {};
    $("groups").textContent = ""; // a new file starts with default open/closed groups
    await refresh(true);
    log(`Opened ${imp.name}`);
  });
}
async function refresh(withPreview) {
  const y = $("view").scrollTop;
  S.info = await backend.invoke("cmd_inspect_file", { path: S.path });
  S.clear = false;
  render();
  $("view").scrollTop = y;
  loadCover();
  if (withPreview) loadPreview();
}

/* ---------- rendering ---------- */
function render() {
  const has = Boolean(S.info);
  $("empty").hidden = has;
  $("dock").classList.toggle("off", !has);
  $("btn-save").hidden = !has;
  $("btn-close").hidden = !has;
  $("btn-open").hidden = has;
  if (has) {
    $("title").textContent = S.name;
    $("subtitle").textContent = `${fmtName()} · ${formatBytes(S.info.properties.size_bytes)}`;
    renderDetails(); renderInfo();
  } else {
    $("title").textContent = "Metra"; $("subtitle").textContent = "Metadata editor";
  }
  showTab();
}
function setTab(t) {
  S.scroll[S.tab] = $("view").scrollTop;
  S.tab = t;
  showTab();
  $("view").scrollTop = S.scroll[t] || 0;
}
function showTab() {
  const t = S.tab;
$$("#dock button").forEach((b) => b.classList.toggle("on", b.dataset.tab === t));
  ["details", "info"].forEach((n) => ($(`p-${n}`).hidden = !S.info || n !== t));
  updateDirty();
}
// Hide the dock and Save pill while the on-screen keyboard is open (viewport shrinks); reset on rotation.
let baseW = innerWidth, baseH = innerHeight;
addEventListener("resize", () => {
  if (innerWidth !== baseW) { baseW = innerWidth; baseH = innerHeight; }
  baseH = Math.max(baseH, innerHeight);
  document.body.classList.toggle("typing", innerHeight < baseH - 140);
});

function renderDetails() {
  const i = S.info, fmt = fmtName();
  $("fmt-label").textContent = i.metadata_format;
  $("fmt-sub").textContent = i.properties.mime_type;
  const canClear = ["JPEG Image", "PNG Image", "MP3 Audio"].includes(fmt);
  $("btn-clear").hidden = !canClear;
  $("clear-banner").hidden = !S.clear;
  $("groups").classList.toggle("cleared", S.clear);
  $("btn-add-field").hidden = fmt !== "PNG Image";
  $("notes").textContent = (i.notes || []).join(" ");

  if (i.gps) {
    const a = i.gps.altitude != null ? ` · ${i.gps.altitude.toFixed(1)} m` : "";
    $("gps-text").textContent = `${i.gps.lat.toFixed(6)}, ${i.gps.lon.toFixed(6)}${a}`;
  }
  $("gps").hidden = !i.gps;
  if (i.gps) {
    const { lat, lon } = i.gps, u = `https://www.openstreetmap.org/export/embed.html?bbox=${lon - 0.008}%2C${lat - 0.005}%2C${lon + 0.008}%2C${lat + 0.005}&layer=mapnik&marker=${lat}%2C${lon}`;
    if ($("map").dataset.u !== u) { $("map").dataset.u = u; $("map").src = u; }
  }

  const by = new Map();
  (i.fields || []).forEach((f) => { if (!by.has(f.category)) by.set(f.category, []); by.get(f.category).push(f); });
  const box = $("groups");
  const wasOpen = new Map($$("#groups details.grp").map((d) => [d.querySelector("summary span").textContent, d.open]));
  box.innerHTML = "";
  if (!by.size) {
    box.innerHTML = `<div class="card note">No editable metadata for this format. Use <b>Info</b> to see file details and change timestamps.</div>`;
    return;
  }
  let first = true;
  by.forEach((fs, cat) => {
    const d = document.createElement("details");
    d.className = "card grp";
    const filled = fs.filter((f) => f.value).length;
    d.open = wasOpen.has(cat) ? wasOpen.get(cat) : first || (filled > 0 && fs.some((f) => f.editable));
    first = false;
    d.innerHTML = `<summary><span>${esc(cat)}</span><em>${filled}/${fs.length}</em></summary><div class="rows">${fs.map(rowHtml).join("")}</div>`;
    box.appendChild(d);
  });
}
const STAR = '<svg viewBox="0 0 24 24"><path d="M12 2.5l2.9 6.1 6.6.8-4.9 4.6 1.3 6.6L12 17.3 6.1 20.6l1.3-6.6L2.5 9.4l6.6-.8z"/></svg>';
const hidden = (k, v) => `<input type="hidden" class="f" data-key="${k}" data-orig="${esc(v)}" value="${esc(v)}" />`;
function rowHtml(f) {
  const k = esc(f.key);
  if (!f.editable) return `<div class="row ro"><span class="k">${k}</span><span class="v">${esc(f.value) || "—"}</span></div>`;
  let v = f.value, ctl;
  const attrs = (val) => `class="in f" data-key="${k}" data-orig="${esc(val)}"`;
  if (f.key === "Rating") {
    const n = parseInt(v, 10) || 0;
    return `<div class="row"><span class="k">Rating</span><div class="stars">${[1, 2, 3, 4, 5].map((i) => `<button type="button" class="star${i <= n ? " on" : ""}" data-n="${i}" aria-label="${i} star${i > 1 ? "s" : ""}">${STAR}</button>`).join("")}</div>${hidden(k, n ? String(n) : "")}</div>`;
  }
  if (OPTS[f.key]) {
    const o = OPTS[f.key], list = v && !o.includes(v) ? [v, ...o] : o;
    return `<div class="row"><span class="k">${k}</span><div class="choice">${list.map((x) => `<button type="button" class="opt${x === v ? " on" : ""}" data-v="${esc(x)}">${esc(x)}</button>`).join("")}</div>${hidden(k, v)}</div>`;
  }
  if (DATES.includes(f.key)) {
    v = toLocalDt(v);
    ctl = `<input ${attrs(v)} type="datetime-local" step="1" value="${esc(v)}" />`;
  } else if (["Lyrics", "Comment"].includes(f.key)) {
    ctl = `<textarea ${attrs(v)} rows="4" placeholder="—">${esc(v)}</textarea>`;
  } else {
    const mode = ["Latitude", "Longitude", "Altitude"].includes(f.key) ? ' inputmode="decimal"' : ["BPM", "Year"].includes(f.key) ? ' inputmode="numeric"' : "";
    const list = f.key === "Genre" ? ' list="genres"' : "";
    ctl = `<input ${attrs(v)} value="${esc(v)}" placeholder="—"${mode}${list} />`;
  }
  return `<label class="row"><span class="k">${k}</span>${ctl}</label>`;
}
$("groups").addEventListener("click", (e) => {
  const st = e.target.closest(".star"), op = e.target.closest(".opt");
  if (!st && !op) return;
  const row = e.target.closest(".row"), h = row.querySelector(".f");
  if (st) {
    const n = st.dataset.n;
    h.value = h.value === n ? "" : n;
    row.querySelectorAll(".star").forEach((b) => b.classList.toggle("on", Number(b.dataset.n) <= Number(h.value || 0)));
  } else {
    h.value = h.value === op.dataset.v ? "" : op.dataset.v;
    row.querySelectorAll(".opt").forEach((b) => b.classList.toggle("on", b.dataset.v === h.value));
  }
  h.dispatchEvent(new Event("input", { bubbles: true }));
});
$("groups").addEventListener("input", (e) => {
  const el = e.target;
  if (!el.classList.contains("f") && !el.classList.contains("fk")) return;
  const row = el.closest(".row");
  const v = row.querySelector(".f");
  const ch = v.value !== (v.dataset.orig || "");
  v.classList.toggle("changed", ch);
  row.classList.toggle("changed", ch);
  updateDirty();
});
$("btn-add-field").addEventListener("click", () => {
  let grp = $("groups").querySelector(".grp.custom");
  if (!grp) {
    grp = document.createElement("details");
    grp.className = "card grp custom"; grp.open = true;
    grp.innerHTML = `<summary><span>New fields</span></summary><div class="rows"></div>`;
    $("groups").appendChild(grp);
  }
  const row = document.createElement("div");
  row.className = "row";
  row.innerHTML = `<input class="in fk" placeholder="Key (e.g. Source)" maxlength="79" /><input class="in f" data-orig="" placeholder="Value" />`;
  row.querySelector(".f").style.marginTop = "6px";
  grp.querySelector(".rows").appendChild(row);
  row.querySelector(".fk").focus();
});

function renderInfo() {
  const p = S.info.properties;
  const rows = [["Name", p.file_name], ["Type", p.detected_format], ["MIME", p.mime_type], ["Size", `${formatBytes(p.size_bytes)} (${p.size_bytes.toLocaleString()} B)`], ["Magic", p.magic_hex || "—", "mono"], ["SHA-256", p.sha256, "mono tap"]];
  $("props").innerHTML = rows.map(([k, v, c]) => `<div class="kvs"><span>${k}</span><b class="${c || ""}" ${c && c.includes("tap") ? 'data-copy="1"' : ""}>${esc(v)}</b></div>`).join("");
  S.orig = { m: isoToLocal(p.modified_iso), a: isoToLocal(p.accessed_iso), ro: p.readonly };
  $("in-mtime").value = S.orig.m; $("in-atime").value = S.orig.a; $("in-ro").checked = p.readonly;
  $("ts-note").textContent = isAndroid ? "Android may ignore timestamp changes on files from other apps." : "";
}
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
  const c2 = document.createElement("canvas"); c2.width = 48; c2.height = Math.max(1, Math.round((48 * h) / w));
  const x2 = c2.getContext("2d");
  x2.filter = "blur(1.5px) saturate(1.5) brightness(1.2)"; // baked here, so no CSS filter runs every frame
  x2.drawImage(c, 0, 0, c2.width, c2.height);
  return [c.toDataURL("image/jpeg", 0.82), c2.toDataURL("image/jpeg", 0.6)];
}
async function loadPreview() {
  if (S.full) URL.revokeObjectURL(S.full);
  S.full = null; $("bg-img").classList.remove("on");
  const mime = S.info.properties.mime_type;
  const previewable = /^image\/(jpeg|png|gif|webp)$/.test(mime);
  $("preview").hidden = !previewable; // reserve the space now: no layout jump when the image arrives
  $("preview-img").removeAttribute("src");
  if (!previewable) return;
  try {
    const buf = await backend.invoke("cmd_read_bytes", { path: S.path, maxBytes: 25e6 });
    const blob = new Blob([buf], { type: mime });
    const [thumb, tiny] = await scaled(blob);
    S.full = URL.createObjectURL(blob);
    $("preview-img").src = thumb;
    $("bg-img").src = tiny; $("bg-img").classList.add("on");
  } catch { $("preview").hidden = true; /* undecodable image: simply no preview */ }
}
const LB = { s: 1, x: 0, y: 0, pts: new Map(), d0: 0, s0: 1 };
function lbApply() {
  LB.s = clamp(LB.s, 1, 6);
  const img = $("lb-img"), stage = $("lb-stage");
  if (LB.s === 1) LB.x = LB.y = 0;
  else {
    const maxX = Math.max(0, (img.offsetWidth * LB.s - stage.clientWidth) / 2);
    const maxY = Math.max(0, (img.offsetHeight * LB.s - stage.clientHeight) / 2);
    LB.x = clamp(LB.x, -maxX, maxX);
    LB.y = clamp(LB.y, -maxY, maxY);
  }
  img.style.transform = `translate(${LB.x}px,${LB.y}px) scale(${LB.s})`;
  $("lb-zoom").textContent = `${Math.round(LB.s * 100)}%`;
}
$("preview").addEventListener("click", () => {
  if (!S.full) return;
  $("lb-img").src = S.full; LB.s = 1; lbApply(); showOverlay("lightbox");
});
$("lb-close").addEventListener("click", closeOverlay);
$("lb-in").addEventListener("click", () => { LB.s += 0.5; lbApply(); });
$("lb-out").addEventListener("click", () => { LB.s -= 0.5; lbApply(); });
$("lb-zoom").addEventListener("click", () => { LB.s = 1; lbApply(); });
const lbs = $("lb-stage");
const pd = () => { const [a, b] = [...LB.pts.values()]; return Math.hypot(a[0] - b[0], a[1] - b[1]); };
lbs.addEventListener("pointerdown", (e) => { lbs.setPointerCapture(e.pointerId); LB.pts.set(e.pointerId, [e.clientX, e.clientY]); if (LB.pts.size === 2) { LB.d0 = pd(); LB.s0 = LB.s; } });
lbs.addEventListener("pointermove", (e) => {
  const prev = LB.pts.get(e.pointerId);
  if (!prev) return;
  LB.pts.set(e.pointerId, [e.clientX, e.clientY]);
  if (LB.pts.size === 2) LB.s = LB.s0 * (pd() / LB.d0);
  else if (LB.s > 1) { LB.x += e.clientX - prev[0]; LB.y += e.clientY - prev[1]; }
  lbApply();
});
["pointerup", "pointercancel"].forEach((n) => lbs.addEventListener(n, (e) => LB.pts.delete(e.pointerId)));
lbs.addEventListener("dblclick", () => { LB.s = LB.s > 1 ? 1 : 2.5; lbApply(); });
lbs.addEventListener("wheel", (e) => { e.preventDefault(); LB.s += e.deltaY < 0 ? 0.25 : -0.25; lbApply(); }, { passive: false });
$("btn-maps").addEventListener("click", () => {
  const g = S.info.gps;
  backend.openUrl(`https://www.google.com/maps/search/?api=1&query=${g.lat},${g.lon}`).catch(fail);
});

/* ---------- MP3 cover ---------- */
const sniff = (b) => (new Uint8Array(b)[0] === 0x89 ? "image/png" : "image/jpeg");
function clearCover() {
  if (S.cover.url) URL.revokeObjectURL(S.cover.url);
  S.cover = { source: null, remove: false, has: false, url: null };
  $("cover").hidden = true;
}
async function loadCover() {
  if (fmtName() !== "MP3 Audio") { clearCover(); return; }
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
  $("cover-note").textContent = c.source ? "New cover, not saved yet." : c.remove ? "Cover will be removed when you save." : c.has ? "Embedded in the file." : "No cover yet. JPEG or PNG, up to 15 MB.";
  $("cover-pick").textContent = c.has || c.source ? "Change" : "Add cover";
  $("cover-remove").hidden = !(c.has || c.source);
  $("cover-remove").textContent = c.remove ? "Undo" : "Remove";
  updateDirty();
}
$("cover-pick").addEventListener("click", async () => {
  try {
    const src = await backend.pickImage();
    if (!src) return;
    const buf = await backend.invoke("cmd_read_source", { source: src, maxBytes: 15e6 });
    const m = new Uint8Array(buf);
    if (!(m[0] === 0xff && m[1] === 0xd8) && m[0] !== 0x89) throw new Error("Cover must be a JPEG or PNG image");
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
async function applyEdits() {
  const path = S.path, fmt = fmtName(), common = { makeBackup: false, saveMode: "replace" };
  const inv = (c, a) => backend.invoke(c, { path, ...a });
  if (S.clear) {
    if (fmt === "JPEG Image") await inv("cmd_save_jpeg_metadata", { comment: "", stripAppMetadata: true, ...common });
    else if (fmt === "PNG Image") await inv("cmd_save_png_metadata", { entries: [], ...common });
    else if (fmt === "MP3 Audio") await inv("cmd_strip_mp3_tags", common);
  } else if (fmt === "JPEG Image" && $$("#groups .f.changed").length) {
    const changed = $$("#groups .f.changed");
    const edits = changed.map((el) => [el.dataset.key, DATES.includes(el.dataset.key) ? fromLocalDt(el.value) : el.value]);
    // Latitude and Longitude are only valid as a pair.
    if (edits.some(([k]) => k === "Latitude" || k === "Longitude")) {
      ["Latitude", "Longitude"].forEach((k) => {
        if (!edits.some(([x]) => x === k)) edits.push([k, (document.querySelector(`#groups .f[data-key="${k}"]`) || {}).value || ""]);
      });
    }
    const c = changed.find((el) => el.dataset.key === "Comments");
    await inv("cmd_save_jpeg_metadata", { comment: c ? c.value : null, edits, stripAppMetadata: false, ...common });
  } else if (fmt === "MP3 Audio" && ($$("#groups .f.changed").length || S.cover.source || S.cover.remove)) {
    const edits = $$("#groups .f.changed").map((el) => [el.dataset.key, el.value]);
    await inv("cmd_save_mp3_tags", { edits, cover: S.cover.source, removeCover: S.cover.remove && !S.cover.source, ...common });
  } else if ($$("#groups .f.changed").length) {
    const kv = {}; const entries = [];
    $$("#groups .f").forEach((el) => {
      const row = el.closest(".row"), k = el.dataset.key || (row.querySelector(".fk") || {}).value;
      if (k && k.trim()) { kv[k] = el.value; entries.push([k.trim(), el.value]); }
    });
    if (fmt === "PNG Image") await inv("cmd_save_png_metadata", { entries: entries.filter(([, v]) => v !== ""), ...common });
  }
  if (propsChanged()) await inv("cmd_update_properties", { modifiedIso: localToIso($("in-mtime").value), accessedIso: localToIso($("in-atime").value), readonly: $("in-ro").checked, saveMode: "replace" });
}
async function doSave(mode) {
  closeOverlay();
  try {
    await busy(async () => {
      let dest = S.source;
      if (mode === "copy") {
        dest = await backend.pickSave(suggestName());
        if (!dest) { toast("Save cancelled"); return; }
      }
      await applyEdits();
      try {
        await backend.invoke("cmd_export_file", { workPath: S.path, dest, makeBackup: mode === "overwrite" && backupOn() });
      } catch (e) {
        if (mode !== "overwrite" || !String(S.source).startsWith("content://")) throw e;
        toast("Android only allows read access to this file. Choose where to save a copy.", "err");
        const d2 = await backend.pickSave(suggestName());
        if (!d2) { await refresh(false); return; }
        await backend.invoke("cmd_export_file", { workPath: S.path, dest: d2, makeBackup: false });
      }
      await refresh(false);
      log(`Saved (${mode})`);
      toast(mode === "copy" ? "Copy saved" : "Original updated");
    });
  } catch (e) { fail(e); }
}
function openSave() {
  const n = dirtyCount();
  $("save-sub").textContent = n ? `${n} change${n > 1 ? "s" : ""} ready to save.` : "No changes yet. You can still save an untouched copy.";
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

/* ---------- presets (stored locally) ---------- */
const PKEYS = ["Title", "Authors", "Copyright", "Comments", "Subject", "Tags", "Program name"];
const ALIAS = { authors: ["author", "artist"], comments: ["comment"], "program name": ["software"], subject: ["description"], tags: ["keywords"] };
function loadPresets() {
  try { const r = localStorage.getItem("metra_presets_v1"); if (r) return JSON.parse(r); } catch {}
  return [{ id: "default", name: "Copyright", values: { Copyright: "© 2026 Your Name", Authors: "Your Name" } }];
}
const savePresets = (l) => { try { localStorage.setItem("metra_presets_v1", JSON.stringify(l)); } catch {} };
function renderPresets() {
  const list = loadPresets();
  $("preset-list").innerHTML = list.length ? list.map((p) => {
    const sum = Object.entries(p.values).map(([k, v]) => `${k}: ${v}`).join(" · ");
    return `<div class="preset"><div><b>${esc(p.name)}</b><small>${esc(sum)}</small></div><span><button class="btn small primary" data-apply="${esc(p.id)}">Apply</button> <button class="icon-btn" data-del="${esc(p.id)}" aria-label="Delete preset">✕</button></span></div>`;
  }).join("") : '<p class="note">No presets yet.</p>';
  $("preset-fields").innerHTML = PKEYS.map((k) => `<input class="in pf" data-k="${k}" placeholder="${k}" />`).join("");
}
$("btn-presets").addEventListener("click", () => { renderPresets(); showOverlay("sheet-presets"); });
$("preset-list").addEventListener("click", (e) => {
  const a = e.target.closest("[data-apply]"), d = e.target.closest("[data-del]");
  if (d) { savePresets(loadPresets().filter((p) => p.id !== d.dataset.del)); renderPresets(); return; }
  if (!a) return;
  const p = loadPresets().find((x) => x.id === a.dataset.apply);
  const inputs = $$("#groups .f:not(.changed), #groups .f.changed").filter((el) => el.dataset.key);
  let ok = 0, total = 0;
  Object.entries(p.values).forEach(([k, v]) => {
    if (!String(v).trim()) return;
    total++;
    const names = [k.toLowerCase(), ...(ALIAS[k.toLowerCase()] || [])];
    const el = inputs.find((i) => names.includes(i.dataset.key.toLowerCase()));
    if (el) { el.value = v; el.dispatchEvent(new Event("input", { bubbles: true })); ok++; }
  });
  closeOverlay();
  toast(ok ? `Applied ${ok} field${ok > 1 ? "s" : ""}${total > ok ? ` · ${total - ok} not supported here` : ""}` : "This format can't store those fields");
});
$("preset-save").addEventListener("click", () => {
  const name = $("preset-name").value.trim(), values = {};
  $$(".pf").forEach((i) => { if (i.value.trim()) values[i.dataset.k] = i.value.trim(); });
  if (!name || !Object.keys(values).length) return toast("Add a name and at least one field", "err");
  const l = loadPresets(); l.push({ id: `p${Date.now()}`, name, values }); savePresets(l);
  $("preset-name").value = ""; renderPresets(); toast("Preset saved");
});

/* ---------- settings, samples, wiring ---------- */
$("btn-settings").addEventListener("click", () => { $("log").innerHTML = logLines.map(esc).join("<br>") || "Nothing yet."; showOverlay("sheet-settings"); });
$("opt-backup").checked = localStorage.getItem("metra_backup") !== "0";
$("opt-backup").addEventListener("change", (e) => { try { localStorage.setItem("metra_backup", e.target.checked ? "1" : "0"); } catch {} });
$("backup-row").hidden = isAndroid;
$$("[data-sample]").forEach((b) => b.addEventListener("click", () => {
  if (overlay) closeOverlay();
  guarded(async () => { try { await openSource(await backend.invoke("cmd_create_sample_file", { kind: b.dataset.sample })); setTab("details"); } catch (e) { fail(e); } });
}));
function closeFile() {
  guarded(() => {
    if (S.full) URL.revokeObjectURL(S.full);
    Object.assign(S, { source: null, name: "", path: null, info: null, full: null, clear: false, scroll: {}, tab: "details" });
    clearCover();
    $("preview").hidden = true; $("bg-img").classList.remove("on");
    $("map").removeAttribute("src"); delete $("map").dataset.u;
    render();
    toast("File closed");
  });
}
$("btn-close").addEventListener("click", closeFile);
$("btn-open").addEventListener("click", openFlow);
$("btn-open-big").addEventListener("click", openFlow);
$$("#dock button").forEach((b) => b.addEventListener("click", () => setTab(b.dataset.tab)));

function applyTheme(t) {
  if (t === "auto") document.documentElement.removeAttribute("data-theme"); else document.documentElement.dataset.theme = t;
  $$("#theme-seg button").forEach((b) => { b.classList.toggle("on", b.dataset.t === t); b.setAttribute("aria-pressed", b.dataset.t === t); });
}
function applyFx(lite) { document.documentElement.dataset.fx = lite ? "lite" : "full"; }
let lite = (navigator.deviceMemory || 8) <= 2; // low-RAM phones start in smooth mode
try { const v = localStorage.getItem("metra_lite"); if (v !== null) lite = v === "1"; } catch {}
$("opt-lite").checked = lite; applyFx(lite);
$("opt-lite").addEventListener("change", (e) => { applyFx(e.target.checked); try { localStorage.setItem("metra_lite", e.target.checked ? "1" : "0"); } catch {} });
let theme = "auto";
try { theme = localStorage.getItem("metra_theme") || "auto"; } catch {}
applyTheme(theme);
$("theme-seg").addEventListener("click", (e) => {
  const b = e.target.closest("button"); if (!b) return;
  applyTheme(b.dataset.t);
  try { localStorage.setItem("metra_theme", b.dataset.t); } catch {}
});

(async function boot() {
  if (!isTauri) { await import("./preview.js"); backend = window.__mock; }
  try { OPTS = await backend.invoke("cmd_field_options"); } catch { /* dropdowns fall back to text */ }
  render();
})();

document.addEventListener("contextmenu", (e) => {
  const tag = e.target.tagName;
  if (tag === "INPUT" || tag === "TEXTAREA") return;
  e.preventDefault();
});