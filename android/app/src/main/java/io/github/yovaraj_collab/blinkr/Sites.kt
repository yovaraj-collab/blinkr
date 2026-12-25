package io.github.yovaraj_collab.blinkr

import android.annotation.SuppressLint
import android.app.AlertDialog
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ShortcutInfo
import android.content.pm.ShortcutManager
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Typeface
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PersistableBundle
import android.provider.Settings
import android.text.InputType
import android.view.inputmethod.EditorInfo
import android.webkit.ConsoleMessage
import android.webkit.CookieManager
import android.webkit.WebChromeClient
import android.webkit.WebView
import android.widget.EditText
import android.widget.ImageView
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.Request
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.security.MessageDigest
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

/** A site as it is put on the Home screen. All of it travels in the icon, so there is no list to keep in step. */
class Site(
    val id: String,
    val name: String,
    val url: String,
    /** Pages below this address belong to the site. */
    val scope: String,
    /** "standalone", "minimal-ui" or "fullscreen". */
    val display: String = "standalone",
    /** "any", "portrait", "landscape" and so on. */
    val turn: String = "any",
    /** The colour for the status bar and the one behind the first page. 0 when the site names none. */
    val color: Int = 0,
    val back: Int = 0,
) {
    fun has(address: String): Boolean {
        val a = address.toHttpUrlOrNull() ?: return false
        val s = scope.toHttpUrlOrNull() ?: return false
        return a.host.removePrefix("www.") == s.host.removePrefix("www.") && (a.port == s.port || a.isDefault && s.isDefault) && a.encodedPath.startsWith(s.encodedPath)
    }

    private val HttpUrl.isDefault get() = port == HttpUrl.defaultPort(scheme)

    fun called(other: String) = Site(id, other.trim().ifEmpty { name }, url, scope, display, turn, color, back)

    fun write() = PersistableBundle().apply {
        putString("name", name); putString("url", url); putString("scope", scope); putString("display", display); putString("turn", turn); putInt("color", color); putInt("back", back)
    }

    companion object {
        fun read(i: Intent): Site? {
            val id = i.data?.schemeSpecificPart ?: return null
            val url = i.getStringExtra("url")?.takeIf { isWeb(it) } ?: return null
            return Site(id, i.getStringExtra("name").orEmpty(), url, i.getStringExtra("scope") ?: url, i.getStringExtra("display").orEmpty(), i.getStringExtra("turn").orEmpty(), i.getIntExtra("color", 0), i.getIntExtra("back", 0))
        }
    }
}

/** A picture that a site offers as its icon. The size is 0 when the site names none. `whole` says that it may be cut to any shape. */
class Pic(val url: String, val size: Int, val whole: Boolean, val rank: Int = size)

/** What the open page says about itself, and what its web app manifest adds. */
object About {
    /** Runs in the page. Written for old web engines too. */
    const val ASK = """(() => {
  const all = (q, f) => [...document.querySelectorAll(q)].map(f), one = (q, k) => (document.querySelector(q) || {})[k] || '';
  const meta = n => one(`meta[name="${'$'}{n}" i],meta[property="${'$'}{n}" i]`, 'content');
  const icon = e => ({ src: e.href, sizes: e.getAttribute('sizes') || '', type: e.type || '', apple: /apple/i.test(e.rel) });
  return { title: document.title, manifest: one('link[rel~="manifest" i]', 'href'), icons: all('link[rel~="icon" i],link[rel^="apple-touch-icon" i]', icon),
    name: meta('application-name') || meta('apple-mobile-web-app-title') || meta('og:site_name'), color: all('meta[name="theme-color" i]', m => !m.media || matchMedia(m.media).matches ? m.content : '').find(c => c) || '' };
})()"""

    fun site(page: String, said: JSONObject, manifest: JSONObject?, manifestUrl: String): Site {
        val at = page.toHttpUrlOrNull()
        val title = said.optString("title").trim()
        val ownName = said.optString("name").trim().ifEmpty { title }.ifEmpty { hostOfUrl(page) }
        // A manifest speaks only for its own site.
        val start = manifest?.optString("start_url")?.let { manifestUrl.toHttpUrlOrNull()?.resolve(it) }?.takeIf { at != null && it.host == at.host && it.port == at.port }
        val color = color(manifest?.optString("theme_color").orEmpty()).ifZero { color(said.optString("color")) }
        val back = color(manifest?.optString("background_color").orEmpty())
        if (manifest == null || start == null) return Site(key(page), ownName, page, at?.resolve("/")?.toString() ?: page, color = color, back = back)
        val url = start.newBuilder().fragment(null).build()
        val scope = manifest.optString("scope").takeIf { it.isNotEmpty() }?.let { manifestUrl.toHttpUrlOrNull()?.resolve(it) }
            ?.takeIf { it.host == url.host && it.port == url.port && url.encodedPath.startsWith(it.encodedPath) } ?: url.resolve(".")!!
        val name = manifest.optString("short_name").trim().ifEmpty { manifest.optString("name").trim() }.ifEmpty { ownName }
        val id = manifest.optString("id").takeIf { it.isNotEmpty() }?.let { url.resolve("/")!!.resolve(it) }?.takeIf { it.host == url.host } ?: url
        // Tabs of their own are the browser's business, so such a site gets a window with a bar.
        val display = manifest.optString("display").let { if (it in setOf("fullscreen", "standalone")) it else "minimal-ui" }
        return Site(key(id.toString()), name, url.toString(), scope.newBuilder().query(null).fragment(null).build().toString(), display, manifest.optString("orientation", "any").ifEmpty { "any" }, color, back)
    }

    /**
     * The pictures worth trying, the best first: large ones, and those made to be cut to shape. Many sites, Google's among them, do not
     * say how large a picture is. Those come after the ones that are known to be large, and are measured when they are here.
     */
    fun pics(page: String, said: JSONObject, manifest: JSONObject?, manifestUrl: String): List<Pic> {
        val out = ArrayList<Pic>()
        val base = manifestUrl.toHttpUrlOrNull()
        for (p in manifest?.optJSONArray("icons").all()) {
            val url = base?.resolve(p.optString("src"))?.toString() ?: continue
            val use = p.optString("purpose", "any").lowercase().split(' ')
            if ("monochrome" in use && use.size == 1) continue
            out.add(pic(url, size(p.optString("sizes")), "maskable" in use, drawn(p.optString("type"), url)))
        }
        for (p in said.optJSONArray("icons").all()) {
            val url = p.optString("src")
            if (!isWeb(url) && !url.startsWith("data:image/")) continue
            out.add(pic(url, size(p.optString("sizes")).let { if (it == 0 && p.optBoolean("apple")) 180 else it }, false, drawn(p.optString("type"), url)))
        }
        // Places where browsers look when a page names nothing.
        page.toHttpUrlOrNull()?.let { out.add(Pic("${it.resolve("/apple-touch-icon.png")}", 0, false, 100)); out.add(Pic("${it.resolve("/favicon.ico")}", 0, false, 15)) }
        return out.distinctBy { it.url to it.whole }.filter { it.size == 0 || it.size >= 16 }.sortedWith(compareByDescending<Pic> { it.rank }.thenByDescending { it.whole }.thenBy { it.size })
    }

    private fun pic(url: String, size: Int, whole: Boolean, drawn: Boolean) = Pic(url, size, whole, when {
        drawn -> 150 // sharp at any size, but often only the mark without its background
        size > 0 -> minOf(size, 192) // above 192 a larger picture looks no better
        url.substringBefore('?').endsWith(".ico", true) -> 40
        else -> 90
    })

    private fun JSONArray?.all() = if (this == null) emptyList() else (0 until length()).mapNotNull { optJSONObject(it) }
    private fun Int.ifZero(other: () -> Int) = if (this == 0) other() else this
    private fun hostOfUrl(url: String) = url.toHttpUrlOrNull()?.host.orEmpty().removePrefix("www.")
    private fun drawn(type: String, url: String) = type.contains("svg") || url.substringBefore('?').endsWith(".svg", true)
    private fun size(s: String) = s.lowercase().split(' ').maxOf { if (it == "any") 512 else it.substringBefore('x').toIntOrNull() ?: 0 }

    fun key(s: String) = MessageDigest.getInstance("SHA-256").digest(s.toByteArray()).take(12).joinToString("") { "%02x".format(it) }

    /** A CSS colour without transparency, or 0. */
    fun color(css: String): Int {
        val s = css.trim().lowercase()
        val hex = when {
            Regex("#[0-9a-f]{3,4}").matches(s) -> s.drop(1).take(3).map { "$it$it" }.joinToString("")
            Regex("#[0-9a-f]{6}([0-9a-f]{2})?").matches(s) -> s.substring(1, 7)
            s.startsWith("rgb") -> Regex("\\d+(\\.\\d+)?").findAll(s).take(3).map { "%02x".format(it.value.toFloat().toInt().coerceIn(0, 255)) }.joinToString("").takeIf { it.length == 6 }
            else -> NAMED[s]
        } ?: return 0
        return hex.toInt(16) or (0xff shl 24)
    }

    private val NAMED = mapOf("white" to "ffffff", "black" to "000000", "red" to "ff0000", "blue" to "0000ff", "green" to "008000", "gray" to "808080", "grey" to "808080", "orange" to "ffa500",
        "yellow" to "ffff00", "purple" to "800080", "navy" to "000080", "teal" to "008080", "whitesmoke" to "f5f5f5", "snow" to "fffafa", "ivory" to "fffff0", "pink" to "ffc0cb")
}

/** Icons on the Home screen, and what is kept for them. */
object Sites {
    /** An adaptive icon is 108 units wide. A launcher shows at least the middle 66 of them, and at most 72. */
    private const val SIZE = 432
    private const val INSTALLED = "io.github.yovaraj_collab.blinkr.INSTALLED"

    /** The picture alone, for the first moment of the window and for the list of recent apps. */
    fun icon(c: Context, id: String): Bitmap? = BitmapFactory.decodeFile(File(File(c.filesDir, "sites"), "$id.png").path)

    /** What a launcher shows of it at most. */
    fun middle(b: Bitmap): Bitmap = Bitmap.createBitmap(b, b.width / 6, b.height / 6, b.width * 2 / 3, b.height * 2 / 3)

    /** Fetches the manifest and the icon of a page. Runs on its own thread. */
    fun look(app: App, page: String, agent: String, said: JSONObject, own: List<Bitmap>, ask: (String) -> ByteArray?): Pair<Site, Bitmap> {
        val get = Getter(app, page, agent, ask)
        val (manifest, where) = manifest(get, said)
        val site = About.site(page, said, manifest, where)
        return site to (best(app, get, About.pics(page, said, manifest, where), own)?.let { plate(it.first, it.second) } ?: letter(site))
    }

    /** Only the icon, as the site made it, and whether it may be cut to any shape. */
    fun picture(app: App, page: String, agent: String, said: JSONObject, own: List<Bitmap>, ask: (String) -> ByteArray?): Pair<Bitmap, Boolean>? {
        val get = Getter(app, page, agent, ask)
        val (manifest, where) = manifest(get, said)
        return best(app, get, About.pics(page, said, manifest, where), own)
    }

    private fun manifest(get: Getter, said: JSONObject): Pair<JSONObject?, String> {
        val where = said.optString("manifest").takeIf { isWeb(it) } ?: return null to ""
        return get(where, 1L shl 20)?.let { b -> runCatching { JSONObject(String(b).removePrefix("\uFEFF")) }.getOrNull() } to where
    }

    /** `own` are pictures that are here already. */
    private fun best(app: App, get: Getter, pics: List<Pic>, own: List<Bitmap>): Pair<Bitmap, Boolean>? {
        var best = own.filter { side(it) >= 16 }.maxByOrNull { side(it) }?.let { it to false }
        for (p in pics.take(12)) {
            if (p.size in 1..(best?.let { side(it.first) } ?: 0)) continue
            val raw = (if (p.url.startsWith("data:")) unpack(p.url) else get(p.url, 6L shl 20)) ?: continue
            val b = decode(raw, 1024) ?: draw(app, raw) ?: continue
            if (side(b) > (best?.let { side(it.first) } ?: 15)) best = b to p.whole
            if (side(b) >= 96) break
        }
        return best
    }

    private fun side(b: Bitmap) = minOf(b.width, b.height)

    private fun unpack(url: String) = runCatching {
        val (head, body) = url.split(',', limit = 2)
        if (head.endsWith(";base64")) android.util.Base64.decode(Uri.decode(body), android.util.Base64.DEFAULT) else Uri.decode(body).toByteArray()
    }.getOrNull()

    /** Android cannot open SVG pictures, so the web engine draws them, in a page of its own without scripts from the picture and without the network. */
    private fun draw(app: App, raw: ByteArray): Bitmap? {
        val text = String(raw)
        if (raw.size > 500_000 || !text.contains("<svg") || text.contains("<html", true)) return null
        val main = Handler(Looper.getMainLooper())
        val box = ArrayBlockingQueue<String>(1)
        var web: WebView? = null
        main.post {
            web = WebView(app).apply {
                @SuppressLint("SetJavaScriptEnabled")
                settings.javaScriptEnabled = true
                settings.blockNetworkLoads = true
                webChromeClient = object : WebChromeClient() { override fun onConsoleMessage(m: ConsoleMessage): Boolean { box.offer(m.message()); return true } }
                loadDataWithBaseURL(null, """<script>const i=new Image();i.onerror=()=>console.log('no');i.onload=()=>{const c=document.createElement('canvas'),w=i.naturalWidth||1,h=i.naturalHeight||1,k=192/Math.max(w,h);
                    c.width=c.height=192;c.getContext('2d').drawImage(i,(192-w*k)/2,(192-h*k)/2,w*k,h*k);console.log(c.toDataURL())};i.src='data:image/svg+xml;base64,${android.util.Base64.encodeToString(raw, android.util.Base64.NO_WRAP)}'</script>""", "text/html", "utf-8", null)
            }
        }
        val drawn = box.poll(6, TimeUnit.SECONDS)
        main.post { web?.destroy() }
        return drawn?.takeIf { it.startsWith("data:image/png") }?.let { unpack(it) }?.let { decode(it, 1024) }
    }

    /** Small files of a site. */
    private class Getter(app: App, page: String, val agent: String, val ask: (String) -> ByteArray?) {
        private val from = page.toHttpUrlOrNull()
        private var asks = 3
        // Cookies go to the site itself only, also when it sends the request on to another one.
        val web = app.web.newBuilder().addNetworkInterceptor { c ->
            val r = c.request()
            c.proceed(CookieManager.getInstance().getCookie(r.url.toString())?.takeIf { r.url.host == from?.host }?.let { r.newBuilder().header("Cookie", it).build() } ?: r)
        }.build()

        operator fun invoke(url: String, most: Long): ByteArray? {
            var missing = false
            val got = runCatching {
                val call = web.newCall(Request.Builder().url(url).header("User-Agent", agent).build()).apply { timeout().timeout(8, TimeUnit.SECONDS) }
                call.execute().use { a -> missing = a.code == 404 || a.code == 410; if (!a.isSuccessful) null else a.body!!.source().run { if (request(most)) null else readByteArray() } }
            }.getOrNull()
            return got ?: if (missing || asks-- <= 0) null else ask(url)
        }
    }

    fun atMost(b: Bitmap, most: Int): Bitmap {
        val k = most.toFloat() / maxOf(b.width, b.height)
        return if (k >= 1) b else Bitmap.createScaledBitmap(b, (b.width * k).toInt().coerceAtLeast(1), (b.height * k).toInt().coerceAtLeast(1), true)
    }

    /** A picture may claim any size, so it is measured first and opened small. */
    fun decode(b: ByteArray, most: Int): Bitmap? {
        val o = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(b, 0, b.size, o)
        if (o.outWidth <= 0 || o.outHeight <= 0) return null
        o.inJustDecodeBounds = false
        while (maxOf(o.outWidth, o.outHeight) / maxOf(o.inSampleSize, 1) > most) o.inSampleSize = maxOf(o.inSampleSize, 1) * 2
        return runCatching { BitmapFactory.decodeByteArray(b, 0, b.size, o) }.getOrNull()
    }

    /** The same for a tile of the given width, without the edge that launchers cut off. */
    fun tile(pic: Bitmap, px: Int) = middle(plate(pic, false, px * 3 / 2))

    /** Puts a site's picture on the square that a launcher cuts to its own shape. */
    fun plate(pic: Bitmap, whole: Boolean, all: Int = SIZE): Bitmap {
        val out = Bitmap.createBitmap(all, all, Bitmap.Config.ARGB_8888)
        val w = pic.width; val h = pic.height
        val edge = listOf(pic.getPixel(1, 1), pic.getPixel(w - 2, 1), pic.getPixel(1, h - 2), pic.getPixel(w - 2, h - 2))
        val solid = edge.all { Color.alpha(it) == 255 }
        val unit = all / 108f
        val tiny = maxOf(w, h) < 48
        // A picture made to be cut keeps its middle 80 percent safe, which becomes the 66 units that always show.
        val size = unit * if (tiny) 40 else if (whole) 82 else if (solid) 72 else 50
        val c = Canvas(out)
        c.drawColor(if (whole || solid) edge[0] or (0xff shl 24) else if (pale(pic)) 0xff10282e.toInt() else Color.WHITE)
        val k = size / maxOf(w, h)
        val at = RectF(0f, 0f, w * k, h * k).apply { offset((all - w * k) / 2, (all - h * k) / 2) }
        c.drawBitmap(pic, null, at, Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG))
        return out
    }

    /** A white mark would be lost on a white plate. */
    private fun pale(pic: Bitmap): Boolean {
        var seen = 0; var light = 0
        for (y in 0 until 24) for (x in 0 until 24) {
            val p = pic.getPixel(x * (pic.width - 1) / 23, y * (pic.height - 1) / 23)
            if (Color.alpha(p) < 128) continue
            seen++
            if (minOf(Color.red(p), Color.green(p), Color.blue(p)) > 215) light++
        }
        return seen > 0 && light > seen * 0.9
    }

    fun letter(s: Site): Bitmap {
        val out = Bitmap.createBitmap(SIZE, SIZE, Bitmap.Config.ARGB_8888)
        val back = s.color.takeIf { it != 0 && it != Color.WHITE } ?: ACCENTS[Math.floorMod(s.scope.hashCode(), ACCENTS.size)].third.or(0xff shl 24)
        Canvas(out).apply {
            drawColor(back)
            val p = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = if (Color.luminance(back) > 0.4f) 0xff10282e.toInt() else Color.WHITE; textSize = SIZE * 0.36f; textAlign = Paint.Align.CENTER; typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL) }
            val t = s.name.firstOrNull { it.isLetterOrDigit() }?.uppercase() ?: "•"
            drawText(t, SIZE / 2f, SIZE / 2f - (p.descent() + p.ascent()) / 2, p)
        }
        return out
    }

    fun open(c: Context, s: Site): Intent = Intent(Intent.ACTION_VIEW, Uri.fromParts("site", s.id, null), c, SiteActivity::class.java)

    fun pinned(c: Context) = runCatching { c.getSystemService(ShortcutManager::class.java).pinnedShortcuts }.getOrDefault(emptyList())

    /** Asks the Home screen to take the icon. `window` is false for an icon that only opens a page in the browser. */
    fun pin(a: Shell, s: Site, icon: Bitmap, window: Boolean): Boolean {
        val m = a.getSystemService(ShortcutManager::class.java)
        val id = if (window) "site-${s.id}" else "page-${s.id}"
        val i = if (window) open(a, s).also { x -> s.write().let { b -> x.putExtras(android.os.Bundle().apply { putAll(b) }) } } else Intent(Intent.ACTION_VIEW, Uri.parse(s.url), a, MainActivity::class.java).putExtra(MainActivity.KEPT, true)
        val info = ShortcutInfo.Builder(a, id).setShortLabel(s.name).setLongLabel(s.name).setIcon(android.graphics.drawable.Icon.createWithAdaptiveBitmap(icon)).setIntent(i).build()
        val dir = File(a.filesDir, "sites")
        val keep = pinned(a).mapTo(HashSet()) { it.id.substringAfter('-') } + s.id
        if (window) thread {
            runCatching {
                dir.mkdirs()
                File(dir, "${s.id}.png").outputStream().use { Bitmap.createScaledBitmap(middle(icon), 192, 192, true).compress(Bitmap.CompressFormat.PNG, 100, it) }
                // Icons of sites that are no longer on the Home screen.
                dir.listFiles()?.filter { it.nameWithoutExtension !in keep }?.forEach { it.delete() }
            }
        }
        val told = PendingIntent.getBroadcast(a, 0, Intent(INSTALLED).setPackage(a.packageName).putExtra("name", s.name), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        return runCatching {
            // One that is there already takes the new name and picture.
            if (pinned(a).any { it.id == id }) m.updateShortcuts(listOf(info))
            m.requestPinShortcut(info, told.intentSender)
        }.getOrDefault(false)
    }

    /** Android tells when the icon is there. */
    fun listen(c: Context, then: (String) -> Unit) {
        val r = object : BroadcastReceiver() { override fun onReceive(c: Context, i: Intent) = then(i.getStringExtra("name").orEmpty()) }
        if (Build.VERSION.SDK_INT >= 33) c.registerReceiver(r, IntentFilter(INSTALLED), Context.RECEIVER_NOT_EXPORTED)
        else @Suppress("UnspecifiedRegisterReceiverFlag") c.registerReceiver(r, IntentFilter(INSTALLED))
    }
}

/** The sheet behind "Install app". */
fun MainActivity.install(t: Tab) {
    val w = t.web ?: return
    if (!getSystemService(ShortcutManager::class.java).isRequestPinShortcutSupported) return toast("Your Home screen app does not take icons from other apps")
    val page = t.url
    val agent = w.settings.userAgentString
    val own = listOfNotNull(tabs.iconFor(hostOf(page)), t.icon)
    w.evaluateJavascript(About.ASK) { raw ->
        val said = runCatching { JSONObject(raw) }.getOrDefault(JSONObject())
        if (shown === t && t.url == page) installSheet(page, agent, said, own, tabs.asker(t))
    }
}

private fun MainActivity.installSheet(page: String, agent: String, said: JSONObject, own: List<Bitmap>, ask: (String) -> ByteArray?) {
    var site = About.site(page, said, null, "")
    var icon = Sites.letter(site)
    var ready = false
    val pic = ImageView(this).apply { clipToOutline = true; background = shape(look.field, dp(16).toFloat()); scaleType = ImageView.ScaleType.CENTER_CROP }
    val name = EditText(this).apply {
        setText(site.name)
        setTextColor(look.text)
        textSize = 17f
        background = null
        isSingleLine = true
        contentDescription = "Name"
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_WORDS
        imeOptions = EditorInfo.IME_ACTION_DONE
        pad(12, 0)
    }
    val first = site.name
    val where = label(hostOf(page), 13f, look.dim)
    val state = label("Getting the icon", 13f, look.dim, lines = 3)
    fun put(window: Boolean) {
        if (!ready) return toast("One moment, the icon is on its way")
        val s = site.called(name.text.toString())
        closePanel()
        if (Sites.pin(this, s, icon, window)) watchPin() else toast("Your Home screen app did not take the icon")
    }
    sheet("Install app") {
        addView(row(pic.at(60, 60, right = 14), column(name.apply { background = shape(look.field, dp(12).toFloat(), look.line, dp(1)) }.at(FILL, 46), where.at(FILL, WRAP, left = 12, top = 4)).at(0, WRAP, 1f)).apply { pad(14, 6) }, FILL, WRAP)
        addView(state.at(FILL, WRAP, left = 14, right = 14, top = 6, bottom = 10))
        addView(row(pill(look, "Install", true) { put(true) }.at(0, WRAP, 1f, right = 8), pill(look, "Add shortcut") { put(false) }.at(0, WRAP, 1f)).apply { pad(14, 4) }, FILL, WRAP)
    }
    thread(name = "site") {
        val (s, b) = runCatching { Sites.look(app, page, agent, said, own, ask) }.getOrElse { site to icon }
        runOnUiThread {
            // A name that was typed meanwhile stays.
            if (name.text.toString() == first) { name.setText(s.name); name.setSelection(name.text.length) }
            site = s
            icon = b
            pic.setImageBitmap(Sites.middle(b))
            ready = true
            state.text = (if (Sites.pinned(this).any { it.id == "site-${s.id}" }) "This site is already on your Home screen. " else "") + "Install opens it in a window of its own, without the address box. A shortcut opens it here in a tab."
        }
    }
}

/** Some phones do not let an app add icons until the person allows it, and say nothing. */
private fun MainActivity.watchPin() {
    pinning = true
    Handler(Looper.getMainLooper()).postDelayed({
        if (!pinning || isFinishing || isDestroyed) return@postDelayed
        pinning = false
        AlertDialog.Builder(this).setTitle("Is the icon there?").setMessage("Your phone did not ask about the new icon. On some phones you first have to allow \"Home screen shortcuts\" for Blinkr, under Permissions or Other permissions.")
            .setNegativeButton("Close", null).setPositiveButton("Open settings") { _, _ -> runCatching { startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null))) } }.show()
    }, 5000)
}
