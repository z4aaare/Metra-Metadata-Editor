/* Browser-only stand-in for the Rust backend, used to preview the UI without Tauri. Not used in the app. */
const files = new Map();
const images = new Map(); // picked cover images
const nowIso = () => new Date().toISOString().slice(0, 19);
const KIND = { Rating: "Rating", Tags: "Tags", "Date taken": "Date", "Date acquired": "Date", Latitude: "Coordinate", Longitude: "Coordinate", Altitude: "Coordinate", "ISO speed": "Number", "Focal length": "Number", "F-stop": "Number", Year: "Number", BPM: "Number", "Metering mode": "Enum", "Flash mode": "Enum", "White balance": "Enum", Orientation: "Enum" };
const OPTS = { "Metering mode": ["Average", "Center Weighted Average", "Spot", "Pattern"], "Flash mode": ["No flash, compulsory", "Flash fired"], "White balance": ["Auto", "Manual"], Orientation: ["Normal", "Rotate 90 CW", "Rotate 180", "Rotate 270 CW"] };
const F = (key, value, category, editable = false, custom = false) => ({ key, value, category, editable, kind: editable ? KIND[key] || "Text" : "Text", options: OPTS[key] || [], multiline: ["Lyrics", "Comment", "Comments"].includes(key), custom, id: "" });
const ascii = (s) => [...s].map((c) => c.charCodeAt(0));

function sampleBytes(kind) {
  if (kind === "png") return new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, ...ascii("IHDR"), 0, 0, 0, 128, 0, 0, 0, 128, 8, 2, 0, 0, 0, ...ascii("tEXtTitle\0Sample PNG"), ...ascii("IEND")]);
  if (kind === "mp3") return new Uint8Array([0xff, 0xfb, 0x90, 0, ...ascii("Demo Track padding"), ...ascii("TAG"), ...Array(125).fill(0)]);
  if (kind === "jpg") return new Uint8Array([0xff, 0xd8, 0xff, 0xe1, 1, 0x83, ...ascii("Exif\0\0II*\0"), ...Array(300).fill(0x11), 0xff, 0xd9]);
  return new Uint8Array([...ascii("METRA_UNIVERSAL_BINARY_SAMPLE_2026"), 0, 1, 2, 3]);
}
function inspectOf(f) {
  const b = f.bytes, t = nowIso();
  const fmt = f.kind === "png" ? ["PNG Image", "image/png"] : f.kind === "jpg" ? ["JPEG Image", "image/jpeg"] : f.kind === "mp3" ? ["MP3 Audio", "audio/mpeg"] : ["Binary / Unknown", "application/octet-stream"];
  let fields = [], gps = null, mf = "Windows-Style File Properties", notes = [];
  if (f.kind === "jpg") {
    mf = "JPEG EXIF / Camera / GPS / COM";
    const x = f.exif;
    const E = (cat, keys) => keys.map((k) => F(k, x[k] || "", cat, true));
    fields = [F("Dimensions", "9000 x 12000", "Image"), F("Bit depth", "24", "Image"),
      ...E("Description", ["Title", "Subject", "Rating", "Tags", "Comments"]),
      ...E("Origin", ["Authors", "Copyright", "Date taken", "Program name"]),
      ...E("Camera", ["Camera maker", "Camera model", "F-stop", "Exposure time", "ISO speed", "Focal length", "Metering mode", "Flash mode", "White balance"]),
      ...E("GPS", ["Latitude", "Longitude", "Altitude"]), F("Orientation", x.Orientation || "", "Image", true)];
    gps = x.Latitude ? { lat: parseFloat(x.Latitude), lon: parseFloat(x.Longitude), altitude: 5, label: "" } : null;
    notes = ["GPS coordinates found."];
  } else if (f.kind === "png") {
    mf = "PNG Chunks (IHDR / tEXt)";
    fields = [F("Dimensions", "128 x 128", "Image"), F("Bit depth", "8", "Image"), ...f.text.map(([k, v]) => F(k, v, ["Title", "Author", "Copyright", "Comment"].includes(k) ? "Description" : "Text chunks", true, !["Title", "Author", "Copyright", "Comment"].includes(k)))];
  } else if (f.kind === "mp3") {
    mf = "MP3 ID3v2 Tags";
    const x = f.id3, E = (cat, keys) => keys.map((k) => F(k, x[k] || "", cat, true));
    fields = [...E("Song", ["Title", "Artist", "Album", "Album artist", "Year", "Track", "Disc", "Genre"]),
      ...E("More", ["Composer", "Comment", "Lyrics", "Copyright", "Publisher", "BPM", "Key", "ISRC", "Encoded by", "Subtitle", "Grouping", "Original artist"]),
      F("Title (ID3v1)", "Demo Track", "Legacy ID3v1")];
    notes = ["ID3v2.3 tag found."];
  }
  const media = f.kind === "mp3" ? "audio" : f.kind === "jpg" || f.kind === "png" ? "image" : "other";
  const raw_kind = f.kind === "mp3" ? "TXXX" : f.kind === "png" ? "PNG text" : "";
  const raw_tags = f.kind === "mp3" ? (f.raw || []).map(([key, value]) => ({ key, value })) : f.kind === "png" ? f.text.filter(([k]) => !["Title", "Author", "Copyright", "Comment"].includes(k)).map(([key, value]) => ({ key, value })) : [];
  const caps = f.kind === "jpg" || f.kind === "png" ? { writable: true, can_strip_gps: true, can_clear: true } : f.kind === "mp3" ? { writable: true, can_strip_gps: false, can_clear: true } : { writable: false, can_strip_gps: false, can_clear: false };
  const headerHex = [...b.slice(0, 64)].map((x) => x.toString(16).padStart(2, "0").toUpperCase()).join("");
  return { ...caps, properties: { path: f.path, file_name: f.name, extension: "", size_bytes: b.length, detected_format: fmt[0], mime_type: fmt[1], magic_hex: headerHex.slice(0, 32), header_hex: headerHex, sha256: "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08", readonly: f.ro, created_iso: t, modified_iso: f.m, accessed_iso: f.a }, metadata_format: mf, fields, gps, notes, media, raw_kind, raw_tags };
}
function canvasPng() {
  const c = document.createElement("canvas"); c.width = 640; c.height = 420;
  const x = c.getContext("2d"), g = x.createLinearGradient(0, 0, 640, 420);
  g.addColorStop(0, "#0ea5e9"); g.addColorStop(.5, "#6366f1"); g.addColorStop(1, "#ec4899");
  x.fillStyle = g; x.fillRect(0, 0, 640, 420); x.fillStyle = "rgba(255,255,255,.25)";
  x.beginPath(); x.arc(180, 150, 110, 0, 7); x.fill(); x.beginPath(); x.arc(450, 270, 130, 0, 7); x.fill();
  return new Promise((r) => c.toBlob((b) => b.arrayBuffer().then(r), "image/png"));
}
const cmds = {
  async cmd_create_sample_file({ kind }) {
    const path = `mock://sample.${kind}`;
    files.set(path, { path, name: `sample.${kind}`, kind, bytes: sampleBytes(kind), m: nowIso(), a: nowIso(), ro: false, text: [["Title", "Sample PNG"], ["Author", "Metra"]], exif: { "Camera maker": "Xiaomi", "Camera model": "Metra Test Camera", "F-stop": "f/1.7", "Exposure time": "1/250 sec.", "ISO speed": "ISO-50", "Focal length": "5 mm", "Program name": "MediaTek Camera Application", "Date taken": "2026:12:09 09:00:00", "Metering mode": "Pattern", Latitude: "-6.328000", Longitude: "106.400000", Altitude: "5.0 m" }, id3: { Title: "Demo Track", Artist: "Metra", Album: "Test Suite", Year: "2026", Track: "1/10", Genre: "Electronic" }, cover: kind === "mp3" ? null : undefined });
    return path;
  },
  async cmd_import_file({ source }) { const f = files.get(source); return { path: source, name: f.name }; },
  async cmd_inspect_file({ path }) { return inspectOf(files.get(path)); },
  async cmd_read_bytes() { return canvasPng(); },
  async cmd_save_jpeg_metadata({ path, edits }) { (edits || []).forEach(([k, v]) => (files.get(path).exif[k] = v)); return inspectOf(files.get(path)); },
  async cmd_save_metadata({ path, edits }) {
    const f = files.get(path);
    (edits || []).forEach(([k, v]) => { if (f.kind === "png" && !(k in KIND) && !["Title", "Authors", "Copyright", "Comments"].includes(k)) { f.text = f.text.filter(([x]) => x !== k); if (v) f.text.push([k, v]); } else f.exif[k] = v; });
    return inspectOf(f);
  },
  async cmd_strip_gps({ path }) { const f = files.get(path); delete f.exif.Latitude; delete f.exif.Longitude; delete f.exif.Altitude; return inspectOf(f); },
  async cmd_safe_share({ path }) { const f = files.get(path); ["Latitude", "Longitude", "Altitude", "Camera maker", "Camera model", "Program name"].forEach((k) => delete f.exif[k]); return inspectOf(f); },
  async cmd_clear_metadata({ path }) { const f = files.get(path); f.exif = {}; f.text = []; return inspectOf(f); },
  async cmd_session_save({ json }) { window.__session = json; },
  async cmd_session_load() { return window.__session || null; },
  async cmd_session_clear() { window.__session = null; },
  async cmd_export_sidecar({ dest }) { window.__lastSidecar = dest; },
  async cmd_field_options() { return { Rating: ["1", "2", "3", "4", "5"], "Metering mode": ["Average", "Center Weighted Average", "Spot", "Pattern"], "Flash mode": ["No flash, compulsory", "Flash fired"], "White balance": ["Auto", "Manual"] }; },
  async cmd_save_png_metadata({ path, entries }) { files.get(path).text = entries; return inspectOf(files.get(path)); },
  async cmd_save_mp3_tags({ path, edits, cover, removeCover }) {
    const f = files.get(path); (edits || []).forEach(([k, v]) => (f.id3[k] = v));
    if (cover) f.cover = images.get(cover); else if (removeCover) f.cover = null;
    return inspectOf(f);
  },
  async cmd_read_preview() { return new ArrayBuffer(0); }, // mock files have no embedded RAW preview
  async cmd_peek_clear() { return null; },
  async cmd_read_cover({ path }) { const c = files.get(path).cover; return c ? c.slice(0) : new ArrayBuffer(0); },
  async cmd_read_source({ source }) { return images.get(source).slice(0); },
  async cmd_save_raw_tags({ path, tags }) { const f = files.get(path); if (f.kind === "mp3") f.raw = tags; else f.text = [...f.text.filter(([k]) => ["Title", "Author", "Copyright", "Comment"].includes(k)), ...tags]; return inspectOf(f); },
  async cmd_strip_mp3_tags({ path }) { files.get(path).id3 = {}; return inspectOf(files.get(path)); },
  async cmd_update_properties({ path, modifiedIso, accessedIso, readonly }) { const f = files.get(path); if (modifiedIso) f.m = modifiedIso; if (accessedIso) f.a = accessedIso; f.ro = readonly; return inspectOf(f); },
  async cmd_export_file({ workPath, dest }) { window.__lastExport = { workPath, dest }; },
};
window.__mock = {
  invoke: (c, a) => (cmds[c] ? cmds[c](a || {}) : Promise.reject(new Error(`Unknown command ${c}`))),
  pickOpen: () => new Promise((res) => {
    const i = document.createElement("input"); i.type = "file";
    i.onchange = async () => {
      const f = i.files[0]; if (!f) return res(null);
      const bytes = new Uint8Array(await f.slice(0, 8e6).arrayBuffer()), path = `mock://${f.name}`;
      const kind = bytes[0] === 0xff && bytes[1] === 0xd8 ? "jpg" : bytes[0] === 0x89 ? "png" : "bin";
      files.set(path, { path, name: f.name, kind, bytes, m: nowIso(), a: nowIso(), ro: false, text: [], id3: {}, exif: {} });
      res(path);
    };
    i.click();
  }),
  pickImage: () => new Promise((res) => {
    const i = document.createElement("input"); i.type = "file"; i.accept = "image/png,image/jpeg";
    i.onchange = async () => { const f = i.files[0]; if (!f) return res(null); const k = `mock://img/${f.name}`; images.set(k, await f.arrayBuffer()); res(k); };
    i.click();
  }),
  pickMany: async () => null,
  pickDir: async () => null,
  pickSave: async (name) => `mock://saved/${name}`,
  openUrl: async (u) => { window.__lastUrl = u; },
};
