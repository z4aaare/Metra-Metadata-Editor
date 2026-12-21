#!/usr/bin/env python3
"""CI patch for the generated Tauri Android project (src-tauri/gen/android).

Adds, idempotently:
  * VIEW / SEND / SEND_MULTIPLE intent filters for image/* and audio/*  ("Open with Metra", "Share to Metra", multi-file share -> Batch)
  * MetraBridge.kt   - copies the incoming URI into the app cache while the grant is valid, saves/shares files
  * MetraFileProvider.kt + res/xml/metra_share_paths.xml - lets the share sheet read working copies
  * MainActivity.kt  - hands intents to the bridge and exposes it to the WebView as window.MetraAndroid
  * ACCESS_NETWORK_STATE permission + a connectivity callback, so the Location map can tell real internet from none

Usage: patch_android.py <gen/android dir> [wry-sources-glob-root]
It never fails the build: if the project does not look as expected it prints a ::warning:: and leaves it alone.
"""
import glob
import os
import re
import sys

root = sys.argv[1] if len(sys.argv) > 1 else "src-tauri/gen/android"
MARK = "metra-intents"
MARK_MULTI = "metra-multi"  # 0.6.0: separate marker so projects patched by 0.5.x get the new filter too


def warn(msg):
    print(f"::warning::Metra Android patch skipped: {msg}")
    sys.exit(0)


manifests = glob.glob(os.path.join(root, "app/src/main/AndroidManifest.xml"))
mains = glob.glob(os.path.join(root, "app/src/main/java/**/MainActivity.kt"), recursive=True)
if not manifests or not mains:
    warn("AndroidManifest.xml or MainActivity.kt not found")
manifest_path, main_path = manifests[0], mains[0]
main_src = open(main_path, encoding="utf-8").read()
m = re.search(r"^package\s+([\w.]+)", main_src, re.M)
if not m:
    warn("no package line in MainActivity.kt")
pkg = m.group(1)
kt_dir = os.path.dirname(main_path)

# The bridge needs TauriActivity.onWebViewCreate. Check the wry sources Cargo fetched; if it is missing, do nothing.
cands = glob.glob(os.path.expanduser("~/.cargo/registry/src/*/wry-*/**/WryActivity.kt"), recursive=True)
if cands and not any("onWebViewCreate" in open(c, encoding="utf-8", errors="ignore").read() for c in cands):
    warn("this Tauri/wry version has no onWebViewCreate hook")

# ---- manifest ----
mf = open(manifest_path, encoding="utf-8").read()
if MARK not in mf:
    filters = f"""
            <!-- {MARK} -->
            <intent-filter>
                <action android:name="android.intent.action.VIEW" />
                <category android:name="android.intent.category.DEFAULT" />
                <data android:mimeType="image/*" />
                <data android:mimeType="audio/*" />
            </intent-filter>
            <intent-filter>
                <action android:name="android.intent.action.SEND" />
                <category android:name="android.intent.category.DEFAULT" />
                <data android:mimeType="image/*" />
                <data android:mimeType="audio/*" />
            </intent-filter>
"""
    provider = f"""
        <provider
            android:name="{pkg}.MetraFileProvider"
            android:authorities="${{applicationId}}.metra.share"
            android:exported="false"
            android:grantUriPermissions="true">
            <meta-data android:name="android.support.FILE_PROVIDER_PATHS" android:resource="@xml/metra_share_paths" />
        </provider>
"""
    # first </activity> that follows the MainActivity declaration
    i = mf.find("MainActivity")
    j = mf.find("</activity>", i if i >= 0 else 0)
    k = mf.rfind("</application>")
    if i < 0 or j < 0 or k < 0:
        warn("unexpected AndroidManifest.xml layout")
    mf = mf[:j] + filters + "        " + mf[j:k] + provider + "    " + mf[k:]
    open(manifest_path, "w", encoding="utf-8").write(mf)
    print("patched AndroidManifest.xml")

mf = open(manifest_path, encoding="utf-8").read()
if MARK_MULTI not in mf:
    multi = f"""
            <!-- {MARK_MULTI} -->
            <intent-filter>
                <action android:name="android.intent.action.SEND_MULTIPLE" />
                <category android:name="android.intent.category.DEFAULT" />
                <data android:mimeType="image/*" />
                <data android:mimeType="audio/*" />
            </intent-filter>
"""
    i = mf.find("MainActivity")
    j = mf.find("</activity>", i if i >= 0 else 0)
    if i < 0 or j < 0:
        warn("unexpected AndroidManifest.xml layout")
    mf = mf[:j] + multi + "        " + mf[j:]
    open(manifest_path, "w", encoding="utf-8").write(mf)
    print("added SEND_MULTIPLE intent filter")

mf = open(manifest_path, encoding="utf-8").read()
if "ACCESS_NETWORK_STATE" not in mf:
    i = mf.find("<application")
    if i >= 0:
        mf = mf[:i] + '<uses-permission android:name="android.permission.ACCESS_NETWORK_STATE" />\n    ' + mf[i:]
        open(manifest_path, "w", encoding="utf-8").write(mf)
        print("added ACCESS_NETWORK_STATE")

xml_dir = os.path.join(root, "app/src/main/res/xml")
os.makedirs(xml_dir, exist_ok=True)
with open(os.path.join(xml_dir, "metra_share_paths.xml"), "w", encoding="utf-8") as f:
    f.write('<?xml version="1.0" encoding="utf-8"?>\n<paths>\n    <cache-path name="metra_cache" path="." />\n    <files-path name="metra_files" path="." />\n</paths>\n')

BRIDGE = r'''package __PKG__

import android.app.Activity
import android.content.ClipData
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.webkit.JavascriptInterface
import android.webkit.WebView
import android.webkit.MimeTypeMap
import androidx.core.content.FileProvider
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.net.URLConnection

/** Exposed to the WebView as window.MetraAndroid. Everything here is best effort and never throws into JS. */
class MetraBridge(private val activity: Activity) {
    @Volatile private var state = "none" // none | pending | ready
    @Volatile private var ready: String? = null
    @Volatile private var web: WebView? = null
    private var netCallback: ConnectivityManager.NetworkCallback? = null
    private val netPing = Runnable { web?.evaluateJavascript("window.__metraNet&&window.__metraNet()", null) }

    /** Real internet check. WebView's navigator.onLine stays true on Wi-Fi/mobile without connectivity. */
    @JavascriptInterface
    fun isOnline(): Boolean {
        try {
            val cm = activity.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager ?: return true
            val net = cm.activeNetwork ?: return false
            val caps = cm.getNetworkCapabilities(net) ?: return false
            return caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) &&
                caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)
        } catch (e: Exception) {
            return true // permission missing or API failure: let the page fall back to navigator.onLine
        }
    }

    /** Tells the page (window.__metraNet) whenever connectivity changes so the map hides or loads at once. */
    fun attach(webView: WebView) {
        web = webView
        try {
            val cm = activity.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager ?: return
            val cb = object : ConnectivityManager.NetworkCallback() {
                override fun onAvailable(network: Network) = notifyNet()
                override fun onLost(network: Network) = notifyNet()
                override fun onCapabilitiesChanged(network: Network, caps: NetworkCapabilities) = notifyNet()
            }
            cm.registerDefaultNetworkCallback(cb)
            netCallback = cb
        } catch (e: Exception) { }
    }

    fun detach() {
        try {
            val cb = netCallback ?: return
            (activity.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager)?.unregisterNetworkCallback(cb)
        } catch (e: Exception) { }
        netCallback = null
    }

    private fun notifyNet() {
        val w = web ?: return
        w.removeCallbacks(netPing)
        w.postDelayed(netPing, 400) // coalesce bursts of capability updates
    }

    /**
     * Open with / Share to Metra: copy the incoming stream(s) into the cache while the URI grants are still valid.
     * VIEW, SEND (one file) and SEND_MULTIPLE (several files) all end up as the same JSON for the page.
     */
    fun handle(intent: Intent?) {
        if (intent == null) return
        val uris: List<Uri> = when (intent.action) {
            Intent.ACTION_VIEW -> listOfNotNull(intent.data)
            Intent.ACTION_SEND -> listOfNotNull(streamExtra(intent))
            Intent.ACTION_SEND_MULTIPLE -> streamList(intent)
            else -> emptyList()
        }.distinctBy { it.toString() }.take(500)
        if (uris.isEmpty()) return
        state = "pending"
        ready = null
        Thread {
            try {
                val dir = File(activity.cacheDir, "incoming")
                dir.deleteRecursively()
                dir.mkdirs()
                val files = JSONArray()
                var skipped = 0
                uris.forEachIndexed { i, uri ->
                    val sub = File(dir, i.toString()) // one folder per file: equal display names never overwrite each other
                    try {
                        sub.mkdirs()
                        val name = safeName(displayName(uri))
                        val out = File(sub, name)
                        val input = activity.contentResolver.openInputStream(uri) ?: throw IllegalStateException("no stream")
                        input.use { inp -> out.outputStream().use { o -> inp.copyTo(o) } }
                        files.put(JSONObject().put("path", out.absolutePath).put("name", name))
                    } catch (e: Exception) {
                        sub.deleteRecursively()
                        skipped++
                    }
                }
                val first = if (files.length() > 0) files.getJSONObject(0) else null
                ready = JSONObject()
                    .put("path", first?.getString("path") ?: "")
                    .put("name", first?.getString("name") ?: "")
                    .put("files", files)
                    .put("skipped", skipped)
                    .toString()
                state = "ready"
            } catch (e: Exception) {
                ready = null
                state = "none"
            }
        }.start()
    }

    @Suppress("DEPRECATION")
    private fun streamExtra(i: Intent): Uri? =
        if (Build.VERSION.SDK_INT >= 33) i.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
        else i.getParcelableExtra(Intent.EXTRA_STREAM) as? Uri

    /** ACTION_SEND_MULTIPLE: EXTRA_STREAM is an ArrayList<Uri>; some senders only fill ClipData, so fall back to it. */
    @Suppress("DEPRECATION")
    private fun streamList(i: Intent): List<Uri> {
        val extra: ArrayList<Uri>? =
            if (Build.VERSION.SDK_INT >= 33) i.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java)
            else i.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM)
        if (!extra.isNullOrEmpty()) return extra.filterNotNull()
        val clip = i.clipData ?: return emptyList()
        return (0 until clip.itemCount).mapNotNull { clip.getItemAt(it).uri }
    }

    private fun displayName(uri: Uri): String {
        var name: String? = null
        try {
            activity.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                if (c.moveToFirst()) name = c.getString(0)
            }
        } catch (e: Exception) { }
        var n = name ?: uri.lastPathSegment ?: "shared"
        if (!n.contains('.')) {
            val ext = MimeTypeMap.getSingleton().getExtensionFromMimeType(activity.contentResolver.getType(uri))
            if (ext != null) n = "$n.$ext"
        }
        return n
    }

    private fun safeName(n: String): String {
        val s = n.replace(Regex("[^A-Za-z0-9._ -]"), "_").takeLast(100).trim()
        return if (s.isEmpty()) "shared" else s
    }

    /** "" = nothing, "pending" = still copying, otherwise JSON {"path","name","files":[{"path","name"}],"skipped":n}. */
    @JavascriptInterface
    fun takeIncoming(): String {
        return when (state) {
            "pending" -> "pending"
            "ready" -> { val r = ready ?: ""; ready = null; state = "none"; r }
            else -> ""
        }
    }

    private fun inCache(f: File): Boolean = try {
        f.isFile && f.canonicalPath.startsWith(activity.cacheDir.canonicalPath)
    } catch (e: Exception) { false }

    private fun uriFor(f: File): Uri = FileProvider.getUriForFile(activity, activity.packageName + ".metra.share", f)

    private fun guess(path: String): String = URLConnection.guessContentTypeFromName(File(path).name) ?: "application/octet-stream"

    @JavascriptInterface
    fun share(path: String, mime: String) {
        val f = File(path)
        if (!inCache(f)) return
        activity.runOnUiThread {
            try {
                val send = Intent(Intent.ACTION_SEND).apply {
                    type = if (mime.isBlank()) guess(path) else mime
                    putExtra(Intent.EXTRA_STREAM, uriFor(f))
                    addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }
                activity.startActivity(Intent.createChooser(send, null).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
            } catch (e: Exception) { }
        }
    }

    @JavascriptInterface
    fun shareMany(pathsJson: String) {
        try {
            val arr = JSONArray(pathsJson)
            val uris = ArrayList<Uri>()
            for (i in 0 until arr.length()) {
                val f = File(arr.getString(i))
                if (inCache(f)) uris.add(uriFor(f))
            }
            if (uris.isEmpty()) return
            activity.runOnUiThread {
                try {
                    val send = Intent(Intent.ACTION_SEND_MULTIPLE).apply {
                        type = "*/*"
                        putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris)
                        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                        clipData = ClipData.newRawUri(null, uris[0]).also { cd -> uris.drop(1).forEach { cd.addItem(ClipData.Item(it)) } }
                    }
                    activity.startActivity(Intent.createChooser(send, null).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
                } catch (e: Exception) { }
            }
        } catch (e: Exception) { }
    }

    /** Android 10+: copy into Downloads/Metra through MediaStore (no permission needed). Returns false if unavailable. */
    @JavascriptInterface
    fun saveToDownloads(path: String, name: String, mime: String): Boolean {
        if (Build.VERSION.SDK_INT < 29) return false
        val f = File(path)
        if (!inCache(f)) return false
        return try {
            val values = ContentValues().apply {
                put(MediaStore.MediaColumns.DISPLAY_NAME, name)
                put(MediaStore.MediaColumns.MIME_TYPE, if (mime.isBlank()) guess(name) else mime)
                put(MediaStore.MediaColumns.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS + "/Metra")
                put(MediaStore.MediaColumns.IS_PENDING, 1)
            }
            val resolver = activity.contentResolver
            val uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values) ?: return false
            val out = resolver.openOutputStream(uri) ?: return false
            out.use { o -> f.inputStream().use { it.copyTo(o) } }
            values.clear()
            values.put(MediaStore.MediaColumns.IS_PENDING, 0)
            resolver.update(uri, values, null, null)
            true
        } catch (e: Exception) { false }
    }
}
'''
PROVIDER = "package __PKG__\n\nimport androidx.core.content.FileProvider\n\n/** Own subclass so it never clashes with a FileProvider the template may already declare. */\nclass MetraFileProvider : FileProvider()\n"

edge_import = "import androidx.activity.enableEdgeToEdge\n" if "enableEdgeToEdge" in main_src else ""
edge_call = "enableEdgeToEdge()\n        " if "enableEdgeToEdge" in main_src else ""
MAIN = f'''package {pkg}

import android.content.Intent
import android.os.Bundle
import android.webkit.WebView
{edge_import}
class MainActivity : TauriActivity() {{
    private val metra by lazy {{ MetraBridge(this) }}

    override fun onCreate(savedInstanceState: Bundle?) {{
        {edge_call}super.onCreate(savedInstanceState)
        if (savedInstanceState == null) metra.handle(intent)
    }}

    override fun onNewIntent(intent: Intent) {{
        super.onNewIntent(intent)
        setIntent(intent)
        metra.handle(intent)
    }}

    override fun onWebViewCreate(webView: WebView) {{
        webView.addJavascriptInterface(metra, "MetraAndroid")
        webView.setOverScrollMode(android.view.View.OVER_SCROLL_IF_CONTENT_SCROLLS)
        webView.isVerticalScrollBarEnabled = false
        // EXPERIMENT (0.5.0): drop leftover fling velocity on touch-down so a double flick does not stack speed.
        // Self-contained on purpose: delete this listener to revert if it does not help on real devices.
        webView.setOnTouchListener {{ _, ev ->
            if (ev.actionMasked == android.view.MotionEvent.ACTION_DOWN) webView.flingScroll(0, 0)
            false
        }}
        metra.attach(webView)
    }}

    override fun onDestroy() {{
        metra.detach()
        super.onDestroy()
    }}
}}
'''
for name, body in (("MetraBridge.kt", BRIDGE), ("MetraFileProvider.kt", PROVIDER)):
    with open(os.path.join(kt_dir, name), "w", encoding="utf-8") as f:
        f.write(body.replace("__PKG__", pkg))
if "metra.attach" not in main_src or "flingScroll" not in main_src:
    open(main_path, "w", encoding="utf-8").write(MAIN)
    print("patched MainActivity.kt")
print(f"Metra Android patch done for package {pkg}")
