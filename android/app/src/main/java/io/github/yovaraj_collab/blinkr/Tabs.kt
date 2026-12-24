package io.github.yovaraj_collab.blinkr

import android.annotation.SuppressLint
import android.app.Activity
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.media.AudioManager
import android.net.Uri
import android.net.http.SslError
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.Message
import android.util.Base64
import android.view.View
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.GeolocationPermissions
import android.webkit.HttpAuthHandler
import android.webkit.PermissionRequest
import android.webkit.RenderProcessGoneDetail
import android.webkit.ServiceWorkerClient
import android.webkit.ServiceWorkerController
import android.webkit.SslErrorHandler
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.webkit.ProfileStore
import androidx.webkit.ScriptHandler
import androidx.webkit.WebSettingsCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import java.io.ByteArrayInputStream
import java.io.File
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicInteger

enum class Kind { NORMAL, PRIVATE, BLINK }

/** Why a page could not be shown. */
class Trouble(val head: String, val body: String, val dns: Boolean = false, val proceed: String? = null)

class Tab(val kind: Kind, url: String, var title: String) {
    /** "" is Blinkr's own page. */
    var url = url
        set(v) { field = v; page = v }
    /** The same address, for the web engine's own threads. */
    @Volatile var page = url
    var web: WebView? = null
    /** Where the tab was when it was put to sleep. */
    var state: Bundle? = null
    var icon: Bitmap? = null
    var thumb: Bitmap? = null
    var progress = 100
    var trouble: Trouble? = null
    var desktop = false
    var reader = false
    var seen = System.currentTimeMillis()
    /** When a Blink tab closes. */
    var ends = 0L
    val blocked = AtomicInteger()
    /** The tab whose link opened this one. */
    var parent: Tab? = null
    val hidden get() = kind != Kind.NORMAL
    val home get() = url.isEmpty()

    /** Scripts that wait in the engine for pages of a host. */
    val scripts = LinkedHashMap<String, ScriptHandler>()
    var scriptsFrom = -1
    var blobToken = ""
}

/** All tabs, and the web engine behind them. Lives as long as the app; the activity shows it. */
class Tabs(private val app: App) {
    val all = ArrayList<Tab>()
    var current: Tab? = null
        private set
    var ui: MainActivity? = null
    private val store get() = app.store
    private val main = Handler(Looper.getMainLooper())
    private val worker = Executors.newSingleThreadExecutor()
    private val icons = File(app.cacheDir, "icons")
    private val iconCache = HashMap<String, Bitmap?>()
    private val trusted = HashSet<String>()
    @Volatile private var block = true
    @Volatile private var youtube = true
    val total = AtomicInteger()
    private val has = { f: String -> WebViewFeature.isFeatureSupported(f) }

    /** Private tabs need a cookie jar of their own, which older web engines do not have. */
    /** An engine from before 2021 has no way to run a script ahead of the page, which ad skipping needs. */
    val oldEngine by lazy { !has(WebViewFeature.DOCUMENT_START_SCRIPT) }
    val canHide by lazy { has(WebViewFeature.MULTI_PROFILE) }
    private var jar = ""

    fun settingsChanged() {
        block = store.block
        youtube = store.youtube
        all.forEach { it.scriptsFrom = -1 }
    }

    /** Once, before the first page: remove what a private tab left behind when the app was ended. */
    fun prepare() {
        settingsChanged()
        if (canHide) ProfileStore.getInstance().run {
            allProfileNames.filter { it.startsWith("private-") }.forEach { runCatching { deleteProfile(it) } }
        }
        ServiceWorkerController.getInstance().guard()
    }

    private fun ServiceWorkerController.guard() = setServiceWorkerClient(object : ServiceWorkerClient() {
        override fun shouldInterceptRequest(request: WebResourceRequest) =
            judge(request, request.requestHeaders["Referer"] ?: request.requestHeaders["Origin"] ?: "", null)
    })

    // ---- the list ----

    fun add(url: String, kind: Kind = Kind.NORMAL, show: Boolean = true, parent: Tab? = null, title: String = ""): Tab {
        val t = Tab(kind, url, title)
        t.parent = parent
        if (kind == Kind.BLINK) t.ends = System.currentTimeMillis() + store.blinkMin * 60_000L
        val at = parent?.let { all.indexOf(it) } ?: -1
        all.add(if (at >= 0) at + 1 else all.size, t)
        if (show) show(t) else ui?.refresh()
        return t
    }

    fun show(t: Tab) {
        current?.let { old -> if (old !== t) { old.seen = System.currentTimeMillis(); shoot(old) } }
        t.seen = System.currentTimeMillis()
        current = t
        wake(t)
        ui?.attach()
        save()
    }

    fun close(t: Tab) {
        val i = all.indexOf(t)
        if (i < 0) return
        all.removeAt(i)
        kill(t)
        if (t.hidden && all.none { it.hidden }) forget()
        if (current === t) {
            current = null
            val next = t.parent?.takeIf { it in all } ?: all.getOrNull(i) ?: all.getOrNull(i - 1)
            if (next != null) show(next) else add("")
        } else {
            ui?.refresh()
            save()
        }
    }

    private fun kill(t: Tab) {
        t.web?.let { w ->
            (w.parent as? ViewGroup)?.removeView(w)
            w.stopLoading()
            w.destroy()
        }
        t.web = null
        t.scripts.clear()
        t.scriptsFrom = -1
    }

    /** The last private tab is gone, and with it cookies, storage and cache. */
    private fun forget() {
        if (jar.isEmpty()) return
        val p = ProfileStore.getInstance().getProfile(jar)
        p?.cookieManager?.removeAllCookies(null)
        p?.webStorage?.deleteAllData()
        p?.geolocationPermissions?.clearAll()
        jar = ""
    }

    /** False until the tabs of last time are back. Saving before that would lose them. */
    var ready = false

    fun save() {
        if (!ready) return
        val keep = all.filter { !it.hidden && it.url.isNotEmpty() }
        store.saveTabs(keep.map { Mark(it.url, it.title) }, keep.indexOf(current).coerceAtLeast(0))
    }

    /** Free the memory of a tab. It is loaded again, at the same place, when it is opened. */
    fun sleep(t: Tab) {
        val w = t.web ?: return
        if (t.home) return kill(t)
        t.state = Bundle().also { w.saveState(it) }
        kill(t)
    }

    fun sleepOthers() = all.filter { it !== current && it.web != null }.forEach { sleep(it) }

    fun sleepAll() = all.forEach { sleep(it) }

    /** Every half minute: end Blink tabs, and drop tabs that were not used for a while. */
    fun tick() {
        val now = System.currentTimeMillis()
        all.filter { it.ends in 1..now }.forEach { close(it) }
        val music = app.getSystemService(AudioManager::class.java).isMusicActive
        if (store.sleepMin > 0 && !music) all.filter { it !== current && it.web != null && now - it.seen > store.sleepMin * 60_000L }.forEach { sleep(it) }
        app.filters.refresh()
    }

    private fun wake(t: Tab) {
        if (t.home || t.web != null) return
        val a = ui ?: return
        val w = make(t, a)
        val s = t.state
        t.state = null
        if (s != null) {
            val list = w.restoreState(s)
            if (list != null && list.size > 0) {
                for (i in 0 until list.size) scriptFor(t, list.getItemAtIndex(i).url)
                return
            }
        }
        go(t, t.url)
    }

    /** Open an address in this tab. */
    fun go(t: Tab, url: String) {
        t.trouble = null
        t.reader = false
        if (url.isEmpty()) {
            t.url = ""
            t.title = ""
            t.icon = null
            kill(t)
            if (t === current) ui?.attach()
            return
        }
        t.url = url
        val fresh = t.web == null
        val w = t.web ?: make(t, ui ?: return)
        scriptFor(t, url)
        w.loadUrl(url)
        if (fresh && t === current) ui?.attach() else ui?.refresh()
    }

    /** Remember what a page looks like, for the list of tabs. */
    fun shoot(t: Tab) {
        val w = t.web ?: return
        if (w.width == 0 || w.height == 0 || t.trouble != null) return
        val k = 360f / w.width
        runCatching {
            val b = Bitmap.createBitmap(360, minOf((w.height * k).toInt(), 480).coerceAtLeast(1), Bitmap.Config.RGB_565)
            Canvas(b).apply {
                scale(k, k)
                translate(-w.scrollX.toFloat(), -w.scrollY.toFloat())
                w.draw(this)
            }
            t.thumb = b
        }
    }

    fun iconFor(host: String): Bitmap? {
        if (host.isEmpty()) return null
        return iconCache.getOrPut(host) { File(icons, "$host.png").takeIf { it.exists() }?.let { BitmapFactory.decodeFile(it.path) } }
    }

    private fun keepIcon(host: String, b: Bitmap) {
        if (host.isEmpty() || host.contains('/') || iconCache[host]?.let { it.width >= b.width } == true) return
        iconCache[host] = b
        worker.execute { runCatching { icons.mkdirs(); File(icons, "$host.png").outputStream().use { b.compress(Bitmap.CompressFormat.PNG, 100, it) } } }
    }

    fun clearData(done: () -> Unit) {
        sleepAll()
        all.forEach { it.state = null; it.thumb = null }
        WebStorage.getInstance().deleteAllData()
        iconCache.clear()
        worker.execute { icons.deleteRecursively() }
        ui?.let { a -> WebView(a).apply { clearCache(true); clearFormData(); destroy() } }
        CookieManager.getInstance().removeAllCookies { CookieManager.getInstance().flush(); done() }
    }

    // ---- ads ----

    /** What a request is for. Android does not tell, so its headers and its address must do. */
    private fun kindOf(r: WebResourceRequest): String {
        val accept = r.requestHeaders["Accept"].orEmpty()
        val path = r.url.path.orEmpty().lowercase()
        val end = path.substringAfterLast('/').substringAfterLast('.', "")
        return when {
            r.method != "GET" -> "xmlhttprequest"
            accept.startsWith("text/html") -> "subdocument"
            accept.startsWith("image/") -> "image"
            accept.startsWith("text/css") -> "stylesheet"
            r.requestHeaders.containsKey("Range") || end in setOf("mp4", "webm", "m4a", "mp3", "ts", "m4s") -> "media"
            end in setOf("woff", "woff2", "ttf", "otf") -> "font"
            end == "js" || end == "mjs" -> "script"
            end in setOf("json", "m3u8", "mpd", "xml") -> "xmlhttprequest"
            else -> "script,xmlhttprequest"
        }
    }

    private fun judge(r: WebResourceRequest, page: String, t: Tab?): WebResourceResponse? {
        val url = r.url.toString()
        if (!block || !isWeb(url) || page.isEmpty() || !youtube && isYoutube(hostOf(page))) return null
        val v = Core.judge(url, page, kindOf(r), r.method) ?: return null
        t?.blocked?.incrementAndGet()
        total.incrementAndGet()
        val open = mapOf("Access-Control-Allow-Origin" to (r.requestHeaders["Origin"] ?: "*"), "Access-Control-Allow-Credentials" to "true")
        if (v.isEmpty()) return WebResourceResponse("text/plain", "utf-8", 403, "Blocked", open, ByteArrayInputStream(ByteArray(0)))
        val (mime, body) = v.split(';', limit = 2)
        return WebResourceResponse(mime, "utf-8", 200, "OK", open, ByteArrayInputStream(Base64.decode(body, Base64.DEFAULT)))
    }

    private fun isYoutube(host: String) = YOUTUBE.any { host == it || host.endsWith(".$it") }

    /** Give the engine the script for this site before its page opens. It keeps them, so Back and Forward work too. */
    private fun scriptFor(t: Tab, url: String) {
        val w = t.web ?: return
        if (!has(WebViewFeature.DOCUMENT_START_SCRIPT)) return
        if (t.scriptsFrom != app.filters.version) {
            t.scripts.values.forEach { it.remove() }
            t.scripts.clear()
            t.scriptsFrom = app.filters.version
            if (youtube) {
                val where = YOUTUBE.flatMap { listOf("https://$it", "https://*.$it") }.toSet()
                t.scripts[""] = WebViewCompat.addDocumentStartJavaScript(w, Core.youtubeScript(), where)
            }
        }
        if (t.desktop && "*" !in t.scripts) t.scripts["*"] = WebViewCompat.addDocumentStartJavaScript(w, WIDE, setOf("*"))
        val at = Uri.parse(url)
        val host = at.host?.lowercase() ?: return
        if (!block || !isWeb(url) || host in t.scripts || isYoutube(host)) return
        val s = Core.siteScript(host)
        if (s.isEmpty()) return
        if (t.scripts.size > 40) t.scripts.keys.first { it.length > 1 }.let { t.scripts.remove(it)?.remove() }
        val name = if (host.contains(':')) "[$host]" else host
        val port = if (at.port > 0) ":${at.port}" else ""
        runCatching { t.scripts[host] = WebViewCompat.addDocumentStartJavaScript(w, s, setOf("https://$name$port", "http://$name$port")) }
    }

    /** A page tells which classes it uses, or hands over a file it made. Anything else is ignored. */
    private fun heard(t: Tab, data: String, reply: (String) -> Unit) {
        if (data.startsWith("names\n")) {
            if (!block) return
            val page = t.page
            worker.execute {
                val hide = Core.hideMore(page, data.substring(6))
                if (hide.isNotEmpty()) main.post { runCatching { reply("hide\n$hide") } }
            }
        } else if (data.startsWith("file\n")) {
            val p = data.split('\n', limit = 5)
            if (p.size < 5 || t.blobToken.isEmpty() || p[1] != t.blobToken) return
            t.blobToken = ""
            worker.execute {
                val bytes = runCatching { Base64.decode(p[4], Base64.DEFAULT) }.getOrNull() ?: return@execute
                main.post { app.downloads.keep(Fetch.nameFor("", "filename=\"${p[2].replace("\"", "")}\"".takeIf { p[2].isNotEmpty() }, p[3]), p[3], bytes, t.hidden) }
            }
        }
    }

    // ---- the web engine ----

    @SuppressLint("SetJavaScriptEnabled")
    private fun make(t: Tab, a: Activity): WebView {
        val w = WebView(a)
        t.web = w
        if (t.hidden) {
            if (jar.isEmpty()) {
                jar = "private-${System.currentTimeMillis()}"
                ProfileStore.getInstance().getOrCreateProfile(jar).serviceWorkerController.guard()
            }
            WebViewCompat.setProfile(w, jar)
        }
        w.settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            useWideViewPort = true
            loadWithOverviewMode = true
            setSupportZoom(true)
            builtInZoomControls = true
            displayZoomControls = false
            setSupportMultipleWindows(true)
            allowFileAccess = false
            allowContentAccess = false
            mixedContentMode = WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE
            textZoom = store.textZoom
            userAgentString = agent(userAgentString, t.desktop)
            // Do not tell every site the name of the app.
            if (has(WebViewFeature.REQUESTED_WITH_HEADER_ALLOW_LIST)) WebSettingsCompat.setRequestedWithHeaderOriginAllowList(this, emptySet())
        }
        if (has(WebViewFeature.WEB_MESSAGE_LISTENER)) WebViewCompat.addWebMessageListener(w, "blinkrPort", setOf("*")) { _, msg, _, top, reply ->
            if (top) heard(t, msg.data.orEmpty()) { reply.postMessage(it) }
        }
        w.webViewClient = Client(t)
        w.webChromeClient = Chrome(t)
        w.setDownloadListener { url, agent, disposition, mime, _ -> download(t, url, agent, disposition, mime.orEmpty()) }
        w.setOnLongClickListener { ui?.held(t, w) ?: false }
        w.setFindListener { at, n, _ -> ui?.found(if (n == 0) 0 else at + 1, n) }
        w.setBackgroundColor(a.resources.getColor(R.color.page, a.theme))
        return w
    }

    /** What the engine says it is, without the mark of an embedded page. Sites then send their full pages. */
    private fun agent(now: String, desktop: Boolean): String {
        val s = now.replace("; wv)", ")").replace("Version/4.0 ", "")
        return if (desktop) s.replace(Regex("""\(Linux; Android [^)]*\)"""), "(X11; Linux x86_64)").replace(" Mobile ", " ") else s
    }

    fun setDesktop(t: Tab, on: Boolean) {
        t.desktop = on
        val w = t.web ?: return
        w.settings.userAgentString = agent(WebSettings.getDefaultUserAgent(app), on)
        if (on) scriptFor(t, t.url) else t.scripts.remove("*")?.remove()
        // Not a reload, which would keep the zoom of the other layout.
        if (isWeb(t.url)) w.loadUrl(t.url) else w.reload()
    }

    fun download(t: Tab, url: String, agent: String, disposition: String?, mime: String) {
        ui?.askForNotes()
        val w = t.web
        when {
            url.startsWith("blob:") -> {
                if (!has(WebViewFeature.WEB_MESSAGE_LISTENER)) return ui?.toast("Update Android System WebView to save this file") ?: Unit
                t.blobToken = java.util.UUID.randomUUID().toString()
                val u = org.json.JSONObject.quote(url)
                w?.evaluateJavascript("""(async()=>{const b=await(await fetch($u)).blob(),r=new FileReader();r.onload=()=>blinkrPort.postMessage(['file','${t.blobToken}',
                    ([...document.querySelectorAll('a[download]')].find(a=>a.href===$u)?.download||'').replace(/\n/g,' '),b.type,r.result.split(',')[1]||''].join('\n'));r.readAsDataURL(b)})()""", null)
            }
            url.startsWith("data:") -> {
                val head = url.substring(5).substringBefore(',')
                val body = url.substringAfter(',', "")
                val bytes = runCatching { if (head.endsWith(";base64")) Base64.decode(Uri.decode(body), Base64.DEFAULT) else Uri.decode(body).toByteArray() }.getOrNull() ?: return
                app.downloads.keep(Fetch.nameFor("", disposition, head.substringBefore(';')), head.substringBefore(';'), bytes, t.hidden)
            }
            isWeb(url) -> {
                val jar = if (w != null && canHide) WebViewCompat.getProfile(w).cookieManager else CookieManager.getInstance()
                val head = LinkedHashMap<String, String>()
                head["User-Agent"] = agent
                jar.getCookie(url)?.let { head["Cookie"] = it }
                if (isWeb(t.url) && t.url != url && !(t.url.startsWith("https:") && url.startsWith("http:"))) head["Referer"] = t.url
                app.downloads.start(Wanted(url, head, Fetch.nameFor(url, disposition, mime), mime), t.hidden)
                // A tab that was opened only for this file has nothing to show.
                if (w != null && w.copyBackForwardList().size == 0) if (all.size > 1) close(t) else go(t, "")
            }
        }
    }

    private inner class Client(val t: Tab) : WebViewClient() {
        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
            if (request.isForMainFrame) {
                t.page = request.url.toString()
                return null
            }
            return judge(request, t.page, t)
        }

        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            val url = request.url.toString()
            if (isWeb(url)) {
                if (request.isForMainFrame) scriptFor(t, url)
                return false
            }
            if (url.startsWith("about:") || url.startsWith("blob:") || url.startsWith("data:") || url.startsWith("javascript:")) return false
            if (request.isForMainFrame || request.hasGesture()) ui?.leave(t, url)
            return true
        }

        override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) {
            if (url != "about:blank" || !t.home) t.url = url
            t.icon = null
            t.reader = false
            t.blocked.set(0)
            t.progress = 5
            if (t.trouble?.proceed == null) t.trouble = null
            ui?.refresh()
        }

        override fun onPageFinished(view: WebView, url: String) {
            t.progress = 100
            if (!t.hidden) save()
            ui?.refresh()
        }

        override fun doUpdateVisitedHistory(view: WebView, url: String, isReload: Boolean) {
            t.url = url
            if (!t.hidden && isWeb(url) && t.trouble == null) store.visit(url, "")
            ui?.refresh()
        }

        override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
            if (!request.isForMainFrame) return
            val what = error.description?.toString().orEmpty()
            if (what.contains("ERR_ABORTED")) return
            val host = request.url.host.orEmpty()
            val own = store.dnsUrl.isNotEmpty() && app.dnsWorks
            t.trouble = when {
                own && app.names.broken -> Trouble("The DNS service does not answer", "${store.dns.name} could not be reached, so $host could not be looked up. Check your connection, or choose another DNS service.", dns = true)
                what.contains("INTERNET_DISCONNECTED") || what.contains("ADDRESS_UNREACHABLE") -> Trouble("You are offline", "Check Wi-Fi or mobile data, then try again.")
                what.contains("TUNNEL") || error.errorCode == ERROR_HOST_LOOKUP -> Trouble("$host was not found", if (own) "The site does not answer, does not exist, or is blocked by ${store.dns.name}." else "The site does not answer or does not exist.", dns = own)
                else -> Trouble("$host cannot be opened", what.removePrefix("net::").removePrefix("ERR_").replace('_', ' ').lowercase().replaceFirstChar { it.uppercase() })
            }
            ui?.refresh()
        }

        override fun onReceivedSslError(view: WebView, handler: SslErrorHandler, error: SslError) {
            val host = hostOf(error.url)
            if (host in trusted) return handler.proceed()
            handler.cancel()
            if (error.url != t.page && hostOf(t.page) != host) return
            val why = when (error.primaryError) {
                SslError.SSL_EXPIRED -> "Its certificate has expired."
                SslError.SSL_IDMISMATCH -> "Its certificate belongs to another site."
                SslError.SSL_NOTYETVALID -> "Its certificate is not valid yet. Check the date on your phone."
                else -> "Its certificate comes from someone this phone does not trust."
            }
            if (!isWeb(t.url)) t.url = error.url // a new window that has shown nothing yet
            t.trouble = Trouble("The connection to $host is not safe", "$why Someone may be trying to read what you send.", proceed = host)
            ui?.refresh()
        }

        override fun onReceivedHttpAuthRequest(view: WebView, handler: HttpAuthHandler, host: String, realm: String?) {
            if (handler.useHttpAuthUsernamePassword()) view.getHttpAuthUsernamePassword(host, realm)?.let { return handler.proceed(it[0], it[1]) }
            val a = ui ?: return handler.cancel()
            a.askSignIn(host, { handler.cancel() }) { name, word -> handler.proceed(name, word) }
        }

        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            // All pages of one kind share the process that ended.
            for (x in all.filter { it.web === view }) {
                kill(x)
                if (x === current) {
                    x.trouble = Trouble("This page stopped working", "It ran out of memory or crashed. Your other tabs are fine.")
                    ui?.attach()
                }
            }
            return true
        }
    }

    fun trust(host: String) = trusted.add(host)

    private inner class Chrome(val t: Tab) : WebChromeClient() {
        override fun onProgressChanged(view: WebView, n: Int) {
            t.progress = n
            ui?.refresh()
        }

        override fun onReceivedTitle(view: WebView, title: String?) {
            t.title = title.orEmpty()
            if (!t.hidden && isWeb(t.url) && t.trouble == null) store.visit(t.url, t.title)
            ui?.refresh()
        }

        override fun onReceivedIcon(view: WebView, icon: Bitmap) {
            t.icon = icon
            if (!t.hidden) keepIcon(hostOf(t.url), icon)
            ui?.refresh()
        }

        override fun onCreateWindow(view: WebView, isDialog: Boolean, isUserGesture: Boolean, resultMsg: Message): Boolean {
            // Without a touch it is a pop-up.
            val a = ui
            if (!isUserGesture || a == null) return false
            val n = add("about:blank", t.kind, show = false, parent = t)
            if (t.kind == Kind.BLINK) n.ends = t.ends
            val w = make(n, a)
            (resultMsg.obj as WebView.WebViewTransport).webView = w
            scriptFor(n, "about:blank")
            view.hitTestResult.extra?.let { if (isWeb(it)) scriptFor(n, it) }
            resultMsg.sendToTarget()
            show(n)
            return true
        }

        override fun onCloseWindow(window: WebView) = close(t)
        override fun onShowCustomView(view: View, callback: CustomViewCallback) { ui?.fullScreen(view, callback) ?: callback.onCustomViewHidden() }
        override fun onHideCustomView() { ui?.fullScreen(null, null) }
        override fun getDefaultVideoPoster(): Bitmap = Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888)

        override fun onShowFileChooser(view: WebView, done: ValueCallback<Array<Uri>>, params: FileChooserParams): Boolean {
            val a = ui ?: return false
            a.pickFiles(params, done)
            return true
        }

        override fun onPermissionRequest(request: PermissionRequest) { ui?.askPermission(request) ?: request.deny() }
        override fun onGeolocationPermissionsShowPrompt(origin: String, callback: GeolocationPermissions.Callback) {
            ui?.askPlace(origin, callback) ?: callback.invoke(origin, false, false)
        }
    }

    private companion object {
        val YOUTUBE = listOf("youtube.com", "youtube-nocookie.com", "youtubekids.com")

        /** For "Desktop site": many pages fit themselves to the phone whatever the browser says it is, so their wish is overwritten. */
        const val WIDE = """(() => {
  if (window !== top) return;
  const all = `width=1100,initial-scale=${'$'}{(screen.width / 1100).toFixed(3)}`;
  const fix = () => document.querySelectorAll('meta[name="viewport" i]').forEach(m => { if (m.content !== all) m.content = all; });
  const eye = new MutationObserver(fix);
  eye.observe(document, { childList: true, subtree: true });
  addEventListener('load', () => { fix(); eye.disconnect(); });
})()"""
    }
}

/** Everything another app may be asked to open from a web page. */
fun outside(url: String): Intent? {
    val i = runCatching { if (url.startsWith("intent:")) Intent.parseUri(url, Intent.URI_INTENT_SCHEME) else Intent(Intent.ACTION_VIEW, Uri.parse(url)) }.getOrNull() ?: return null
    // A page must not reach parts of apps that are not meant for pages.
    i.addCategory(Intent.CATEGORY_BROWSABLE)
    i.component = null
    i.selector = null
    i.flags = Intent.FLAG_ACTIVITY_NEW_TASK
    return i
}
