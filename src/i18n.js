/* Lightweight i18n: English + Indonesian. Auto-detects from the system language
   (navigator.language starting with "id" -> Indonesian, else English); Settings can override it, like the theme. */
const EN = {
  "app.subtitle": "Metadata editor", "app.close": "Close file", "app.open": "Open file", "app.settings": "Settings", "app.save": "Save",
  "empty.title": "Open a file", "empty.text": "Photos, RAW, audio, PDF or any file. Edits are made on a safe working copy.",
  "empty.choose": "Choose file", "empty.batch": "Edit several files",
  "empty.tip": "Tip: for full GPS &amp; EXIF, pick from <b>Files → Internal storage</b> rather than Recent/Photos.",
  "empty.sample": "or try a sample", "sample.bin": "Binary", "preview.zoom": "Tap to zoom", "preview.view": "View full image",
  "cover.title": "Album cover", "cover.change": "Change", "cover.add": "Add cover", "cover.remove": "Remove", "cover.undo": "Undo",
  "cover.new": "New cover, not saved yet.", "cover.willremove": "Cover will be removed when you save.", "cover.embedded": "Embedded in the file.",
  "cover.none": "No cover yet. JPEG or PNG, up to 15 MB.", "cover.badtype": "Cover must be a JPEG or PNG image",
  "gps.title": "Location", "gps.maps": "Open in Maps", "gps.remove": "Remove location", "gps.map": "Map",
  "map.offline": "You are offline", "map.offline2": "The map loads by itself when you are back online.",
  "bar.presets": "Presets", "bar.clear": "Remove all", "bar.sidecar": "XMP sidecar", "bar.details": "Details",
  "banner.clear": "All metadata will be removed when you save.", "undo": "Undo", "details.add": "+ Add text field",
  "details.none": "No editable metadata for this format. Use <b>Info</b> to see file details and change timestamps.",
  "field.key": "Key (e.g. Source)", "field.value": "Value", "new.fields": "New fields", "tag.add": "Add tag…", "tag.remove": "Remove tag",
  "tab.details": "Details", "tab.info": "Info", "tab.sections": "Sections",
  "info.file": "File", "info.ts": "Timestamps", "info.now": "Set to now", "info.mod": "Modified", "info.acc": "Accessed", "info.local": "(your local time)", "info.ro": "Read-only",
  "info.name": "Name", "info.type": "Type", "info.mime": "MIME", "info.size": "Size", "info.magic": "Magic", "info.sha": "SHA-256",
  "info.android": "Android may ignore timestamp changes on files from other apps.",
  "save.title": "Save changes", "save.copy": "Save a copy", "save.over": "Overwrite original", "save.note": "A copy never touches your original file.",
  "save.n": "{n} change(s) ready to save.", "save.none": "No changes yet. You can still save an untouched copy.", "save.cancel": "Save cancelled",
  "save.copydone": "Copy saved", "save.overdone": "Original updated", "save.readonlyuri": "Android only allows read access to this file. Choose where to save a copy.",
  "save.incoming": "This file was opened from another app, so it can only be saved as a copy.",
  "discard.title": "Discard changes?", "discard.n": "You have {n} unsaved change(s).", "discard.yes": "Discard & continue", "discard.no": "Keep editing",
  "presets.title": "Presets", "presets.note": "Empty fields never overwrite existing values. Only fields this file format can store are applied.",
  "presets.new": "New preset", "presets.name": "Preset name", "presets.save": "Save preset", "presets.apply": "Apply", "presets.del": "Delete preset", "presets.empty": "No presets yet.",
  "presets.saved": "Preset saved", "presets.need": "Add a name and at least one field", "presets.none": "This format can't store those fields",
  "presets.applied": "Applied {n} field(s)", "presets.skipped": " · {n} not supported here",
  "set.title": "Settings", "set.backup": "Keep a .bak when overwriting", "set.lite": "Smooth mode", "set.lite2": "(fewer blur effects, better on older phones)",
  "set.appearance": "Appearance", "set.auto": "Auto", "set.light": "Light", "set.dark": "Dark", "set.autonote": "Auto follows your phone's light/dark setting.",
  "set.language": "Language", "set.langnote": "Auto follows your phone's language.", "set.samples": "Samples", "set.activity": "Activity", "set.nothing": "Nothing yet.",
  "set.footer": "Metra {v} · edits run locally, nothing leaves your device.", "set.batch": "Batch edit…",
  "lb.close": "Close", "lb.out": "Zoom out", "lb.in": "Zoom in", "busy": "Working…",
  "loc.title": "Location removed", "loc.sub": "Only the GPS data was removed from the working copy. Everything else is unchanged. Your original is untouched until you save.",
  "loc.share": "Share", "loc.copy": "Save a copy", "loc.done": "Not now", "loc.removed": "Location removed", "loc.shareerr": "Sharing is not available here. Save a copy instead.",
  "resume.title": "Resume your edit?", "resume.sub": "Metra was closed before you finished editing {name}.", "resume.unsaved": "Your unsaved changes are kept.",
  "resume.yes": "Resume", "resume.no": "Discard", "resume.restored": "Edit restored",
  "batch.title": "Batch edit", "batch.note": "Pick several files and apply the same fields to all of them. Empty fields are left alone, and tags are added to each file's own tags.",
  "batch.choose": "Choose files", "batch.count": "{n} file(s) selected", "batch.overwrite": "Overwrite the originals", "batch.overwritenote": "Otherwise copies named *_edited are saved.",
  "batch.apply": "Apply & save copies", "batch.applyover": "Apply & overwrite", "batch.running": "Editing {i} of {n}…", "batch.done": "{ok} of {n} file(s) updated",
  "batch.saved": "Copies saved to Downloads/Metra", "batch.shared": "Pick where to save the edited copies", "batch.failed": "Could not save the copies on this device",
  "batch.nothing": "Fill in at least one field", "batch.folder": "Choose a folder for the edited copies",
  "batch.hint.tags": "Added to each file's existing tags",
  "toast.copied": "Copied", "toast.nocopy": "Copy not available", "toast.closed": "File closed", "toast.mapsfail": "Could not open Maps",
  "toast.sidecar": "XMP sidecar saved", "toast.cleared": "All metadata removed", "toast.opened": "Opened {name}",
  "side.note": "RAW files are edited without moving any image data. A sidecar .xmp is the safest way to share the same tags with other apps.",
  "ro.note": "Read-only in this version.",
  "err.generic": "Something went wrong",
  "f.Title": "Title", "f.Subject": "Subject", "f.Rating": "Rating", "f.RatingPercent": "Rating (percent)", "f.Tags": "Tags", "f.Comments": "Comments",
  "f.Authors": "Authors", "f.Copyright": "Copyright", "f.Date taken": "Date taken", "f.Date acquired": "Date acquired", "f.Program name": "Program name",
  "f.Orientation": "Orientation", "f.Dimensions": "Dimensions", "f.Width": "Width", "f.Height": "Height", "f.Bit depth": "Bit depth",
  "f.Camera maker": "Camera maker", "f.Camera model": "Camera model", "f.Latitude": "Latitude", "f.Longitude": "Longitude", "f.Altitude": "Altitude",
  "c.Image": "Image", "c.Description": "Description", "c.Origin": "Origin", "c.Camera": "Camera", "c.Advanced photo": "Advanced photo", "c.GPS": "GPS",
  "c.Text chunks": "Text chunks", "c.Song": "Song", "c.More": "More", "c.Legacy ID3v1": "Legacy ID3v1", "c.PDF Document": "PDF Document",
};
const ID = {
  "app.subtitle": "Editor metadata", "app.close": "Tutup file", "app.open": "Buka file", "app.settings": "Pengaturan", "app.save": "Simpan",
  "empty.title": "Buka file", "empty.text": "Foto, RAW, audio, PDF, atau file apa pun. Perubahan dibuat pada salinan kerja yang aman.",
  "empty.choose": "Pilih file", "empty.batch": "Edit beberapa file",
  "empty.tip": "Tips: untuk GPS &amp; EXIF lengkap, pilih dari <b>File → Penyimpanan internal</b>, bukan Terbaru/Foto.",
  "empty.sample": "atau coba contoh", "sample.bin": "Biner", "preview.zoom": "Ketuk untuk perbesar", "preview.view": "Lihat gambar penuh",
  "cover.title": "Sampul album", "cover.change": "Ganti", "cover.add": "Tambah sampul", "cover.remove": "Hapus", "cover.undo": "Urungkan",
  "cover.new": "Sampul baru, belum disimpan.", "cover.willremove": "Sampul akan dihapus saat Anda menyimpan.", "cover.embedded": "Tertanam di dalam file.",
  "cover.none": "Belum ada sampul. JPEG atau PNG, maksimal 15 MB.", "cover.badtype": "Sampul harus berupa gambar JPEG atau PNG",
  "gps.title": "Lokasi", "gps.maps": "Buka di Peta", "gps.remove": "Hapus lokasi", "gps.map": "Peta",
  "map.offline": "Anda sedang offline", "map.offline2": "Peta dimuat sendiri saat Anda kembali online.",
  "bar.presets": "Preset", "bar.clear": "Hapus semua", "bar.sidecar": "Sidecar XMP", "bar.details": "Detail",
  "banner.clear": "Semua metadata akan dihapus saat Anda menyimpan.", "undo": "Urungkan", "details.add": "+ Tambah kolom teks",
  "details.none": "Tidak ada metadata yang bisa diedit untuk format ini. Buka <b>Info</b> untuk melihat detail file dan mengubah stempel waktu.",
  "field.key": "Kunci (mis. Source)", "field.value": "Nilai", "new.fields": "Kolom baru", "tag.add": "Tambah tag…", "tag.remove": "Hapus tag",
  "tab.details": "Detail", "tab.info": "Info", "tab.sections": "Bagian",
  "info.file": "File", "info.ts": "Stempel waktu", "info.now": "Atur ke sekarang", "info.mod": "Diubah", "info.acc": "Diakses", "info.local": "(waktu lokal Anda)", "info.ro": "Hanya-baca",
  "info.name": "Nama", "info.type": "Jenis", "info.mime": "MIME", "info.size": "Ukuran", "info.magic": "Magic", "info.sha": "SHA-256",
  "info.android": "Android mungkin mengabaikan perubahan stempel waktu pada file dari aplikasi lain.",
  "save.title": "Simpan perubahan", "save.copy": "Simpan salinan", "save.over": "Timpa file asli", "save.note": "Salinan tidak pernah menyentuh file asli Anda.",
  "save.n": "{n} perubahan siap disimpan.", "save.none": "Belum ada perubahan. Anda tetap bisa menyimpan salinan apa adanya.", "save.cancel": "Penyimpanan dibatalkan",
  "save.copydone": "Salinan disimpan", "save.overdone": "File asli diperbarui", "save.readonlyuri": "Android hanya mengizinkan akses baca ke file ini. Pilih tempat untuk menyimpan salinan.",
  "save.incoming": "File ini dibuka dari aplikasi lain, jadi hanya bisa disimpan sebagai salinan.",
  "discard.title": "Buang perubahan?", "discard.n": "Ada {n} perubahan yang belum disimpan.", "discard.yes": "Buang & lanjut", "discard.no": "Lanjut mengedit",
  "presets.title": "Preset", "presets.note": "Kolom kosong tidak pernah menimpa nilai yang ada. Hanya kolom yang bisa disimpan format file ini yang diterapkan.",
  "presets.new": "Preset baru", "presets.name": "Nama preset", "presets.save": "Simpan preset", "presets.apply": "Terapkan", "presets.del": "Hapus preset", "presets.empty": "Belum ada preset.",
  "presets.saved": "Preset disimpan", "presets.need": "Isi nama dan minimal satu kolom", "presets.none": "Format ini tidak bisa menyimpan kolom tersebut",
  "presets.applied": "{n} kolom diterapkan", "presets.skipped": " · {n} tidak didukung di sini",
  "set.title": "Pengaturan", "set.backup": "Simpan .bak saat menimpa", "set.lite": "Mode halus", "set.lite2": "(efek blur lebih sedikit, lebih lancar di HP lama)",
  "set.appearance": "Tampilan", "set.auto": "Otomatis", "set.light": "Terang", "set.dark": "Gelap", "set.autonote": "Otomatis mengikuti mode terang/gelap ponsel Anda.",
  "set.language": "Bahasa", "set.langnote": "Otomatis mengikuti bahasa ponsel Anda.", "set.samples": "Contoh", "set.activity": "Aktivitas", "set.nothing": "Belum ada.",
  "set.footer": "Metra {v} · edit berjalan di perangkat, tidak ada yang dikirim keluar.", "set.batch": "Edit massal…",
  "lb.close": "Tutup", "lb.out": "Perkecil", "lb.in": "Perbesar", "busy": "Memproses…",
  "loc.title": "Lokasi dihapus", "loc.sub": "Hanya data GPS yang dihapus dari salinan kerja. Yang lain tidak berubah. File asli Anda tidak tersentuh sampai Anda menyimpan.",
  "loc.share": "Bagikan", "loc.copy": "Simpan salinan", "loc.done": "Nanti saja", "loc.removed": "Lokasi dihapus", "loc.shareerr": "Berbagi tidak tersedia di sini. Simpan salinan saja.",
  "resume.title": "Lanjutkan editan?", "resume.sub": "Metra tertutup sebelum Anda selesai mengedit {name}.", "resume.unsaved": "Perubahan Anda yang belum disimpan masih tersimpan.",
  "resume.yes": "Lanjutkan", "resume.no": "Buang", "resume.restored": "Editan dipulihkan",
  "batch.title": "Edit massal", "batch.note": "Pilih beberapa file dan terapkan kolom yang sama ke semuanya. Kolom kosong dibiarkan, dan tag ditambahkan ke tag masing-masing file.",
  "batch.choose": "Pilih file", "batch.count": "{n} file dipilih", "batch.overwrite": "Timpa file asli", "batch.overwritenote": "Jika tidak, salinan bernama *_edited yang disimpan.",
  "batch.apply": "Terapkan & simpan salinan", "batch.applyover": "Terapkan & timpa", "batch.running": "Mengedit {i} dari {n}…", "batch.done": "{ok} dari {n} file diperbarui",
  "batch.saved": "Salinan disimpan di Downloads/Metra", "batch.shared": "Pilih tempat menyimpan salinan hasil edit", "batch.failed": "Tidak bisa menyimpan salinan di perangkat ini",
  "batch.nothing": "Isi minimal satu kolom", "batch.folder": "Pilih folder untuk salinan hasil edit",
  "batch.hint.tags": "Ditambahkan ke tag yang sudah ada di tiap file",
  "toast.copied": "Disalin", "toast.nocopy": "Salin tidak tersedia", "toast.closed": "File ditutup", "toast.mapsfail": "Tidak bisa membuka Peta",
  "toast.sidecar": "Sidecar XMP disimpan", "toast.cleared": "Semua metadata dihapus", "toast.opened": "{name} dibuka",
  "side.note": "File RAW diedit tanpa memindahkan data gambar. Sidecar .xmp adalah cara teraman membagikan tag yang sama ke aplikasi lain.",
  "ro.note": "Hanya-baca di versi ini.",
  "err.generic": "Terjadi kesalahan",
  "f.Title": "Judul", "f.Subject": "Subjek", "f.Rating": "Peringkat", "f.RatingPercent": "Peringkat (persen)", "f.Tags": "Tag", "f.Comments": "Komentar",
  "f.Authors": "Penulis", "f.Copyright": "Hak cipta", "f.Date taken": "Tanggal pengambilan", "f.Date acquired": "Tanggal diperoleh", "f.Program name": "Nama program",
  "f.Orientation": "Orientasi", "f.Dimensions": "Dimensi", "f.Width": "Lebar", "f.Height": "Tinggi", "f.Bit depth": "Kedalaman bit",
  "f.Camera maker": "Pembuat kamera", "f.Camera model": "Model kamera", "f.Latitude": "Lintang", "f.Longitude": "Bujur", "f.Altitude": "Ketinggian",
  "f.F-stop": "Bukaan (f)", "f.Exposure time": "Waktu eksposur", "f.ISO speed": "Kecepatan ISO", "f.Exposure bias": "Kompensasi eksposur", "f.Focal length": "Panjang fokus",
  "f.Max aperture": "Bukaan maks", "f.Subject distance": "Jarak subjek", "f.35mm focal length": "Panjang fokus 35mm", "f.Flash mode": "Mode lampu kilat",
  "f.Metering mode": "Mode pengukuran", "f.White balance": "Keseimbangan putih", "f.Lens maker": "Pembuat lensa", "f.Lens model": "Model lensa",
  "f.Camera serial number": "Nomor seri kamera", "f.Horizontal resolution": "Resolusi horizontal", "f.Vertical resolution": "Resolusi vertikal", "f.Resolution unit": "Satuan resolusi",
  "f.Exposure program": "Program eksposur", "f.Contrast": "Kontras", "f.Saturation": "Saturasi", "f.Sharpness": "Ketajaman", "f.Brightness": "Kecerahan",
  "f.Digital zoom": "Zoom digital", "f.Light source": "Sumber cahaya", "f.Color representation": "Representasi warna", "f.Flash energy": "Energi lampu kilat",
  "f.Artist": "Artis", "f.Album": "Album", "f.Album artist": "Artis album", "f.Year": "Tahun", "f.Track": "Trek", "f.Disc": "Cakram", "f.Genre": "Genre",
  "f.Composer": "Komposer", "f.Comment": "Komentar", "f.Lyrics": "Lirik", "f.Publisher": "Penerbit", "f.BPM": "BPM", "f.Key": "Kunci nada", "f.Encoded by": "Dikodekan oleh",
  "f.Subtitle": "Subjudul", "f.Grouping": "Pengelompokan", "f.Original artist": "Artis asli",
  "c.Image": "Gambar", "c.Description": "Deskripsi", "c.Origin": "Asal", "c.Camera": "Kamera", "c.Advanced photo": "Foto lanjutan", "c.GPS": "GPS",
  "c.Text chunks": "Teks kustom", "c.Song": "Lagu", "c.More": "Lainnya", "c.Legacy ID3v1": "ID3v1 lama", "c.PDF Document": "Dokumen PDF",
};
const DICT = { en: EN, id: ID };
let cur = "en";

export const langPref = () => { try { return localStorage.getItem("metra_lang") || "auto"; } catch { return "auto"; } };
export const resolveLang = (pref) => (pref === "auto" ? (String(navigator.language || "").toLowerCase().startsWith("id") ? "id" : "en") : pref === "id" ? "id" : "en");
export const lang = () => cur;
export function t(key, vars) {
  let s = (DICT[cur] && DICT[cur][key]) ?? EN[key] ?? key;
  if (vars) s = s.replace(/\{(\w+)\}/g, (_, k) => (vars[k] ?? ""));
  return s;
}
/** "{n} change(s)" -> singular/plural for English, same word for Indonesian. */
export const plural = (key, n) => t(key, { n }).replace(/\(s\)/g, cur === "en" && n !== 1 ? "s" : "");
export const tf = (k) => (DICT[cur] && DICT[cur][`f.${k}`]) || k; // field label
export const tc = (k) => (DICT[cur] && DICT[cur][`c.${k}`]) || k; // category label

export function applyStatic(root = document) {
  document.documentElement.lang = cur;
  root.querySelectorAll("[data-i]").forEach((e) => { e.textContent = t(e.dataset.i); });
  root.querySelectorAll("[data-i-html]").forEach((e) => { e.innerHTML = t(e.dataset.iHtml); });
  root.querySelectorAll("[data-i-ph]").forEach((e) => { e.placeholder = t(e.dataset.iPh); });
  root.querySelectorAll("[data-i-aria]").forEach((e) => { e.setAttribute("aria-label", t(e.dataset.iAria)); });
}
export function setLang(pref) {
  try { localStorage.setItem("metra_lang", pref); } catch {}
  cur = resolveLang(pref);
  applyStatic();
}
cur = resolveLang(langPref());
