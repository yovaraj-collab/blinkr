package io.github.yovaraj_collab.blinkr

import android.Manifest
import android.animation.ObjectAnimator
import android.app.Activity
import android.app.AlertDialog
import android.app.PictureInPictureParams
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.graphics.Insets
import android.net.Uri
import androidx.webkit.WebViewCompat
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.text.InputType
import android.util.Rational
import android.view.Gravity
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.view.inputmethod.InputMethodManager
import android.webkit.GeolocationPermissions
import android.webkit.PermissionRequest
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebView
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.Toast

/** What the browser's window and the windows of installed sites have in common: sheets, questions from pages, full screen, downloads. */
abstract class Shell : Activity() {
    lateinit var app: App
    val store get() = app.store
    val tabs get() = app.tabs
    lateinit var look: Look
    protected val main = Handler(Looper.getMainLooper())

    lateinit var root: Root
    protected lateinit var frame: LinearLayout
    /** Pages of our own that lie over the tab, the newest last. */
    protected val panels = ArrayList<Panel>()
    protected var full: View? = null
    private var fullDone: WebChromeClient.CustomViewCallback? = null
    protected var card: View? = null
    protected var edges = Insets.NONE
    protected var typing = false

    /** A page or a sheet over the tab. `remake` draws it again after something changed. */
    class Panel(val view: View, val name: String, val remake: (() -> Unit)?, val closed: () -> Unit)

    /** The page in this window. */
    abstract val shown: Tab?
    /** Without the bars of Android, as some installed sites wish. */
    protected open val wide get() = false
    /** Show what has changed. */
    abstract fun refresh()
    /** Put the current page on the stage. */
    abstract fun attach()
    /** Make room for the bars of Android and for the keyboard. */
    protected abstract fun fit()
    /** The room that this window keeps free at its edges. */
    abstract fun margins(): Insets
    protected abstract fun paint()
    abstract fun reload(t: Tab)
    /** Away from a page that is not to be opened. */
    protected abstract fun giveUp(t: Tab)
    abstract fun showDownloads()
    /** The person has not found a match, or this one. */
    open fun found(at: Int, of: Int) {}

    /** Every quarter of a minute while the window is in front. */
    protected open fun minute() = tabs.tick()

    private val tick = object : Runnable {
        override fun run() {
            minute()
            main.postDelayed(this, 15_000)
        }
    }

    override fun onCreate(saved: Bundle?) {
        super.onCreate(null)
        app = application as App
        if (Build.VERSION.SDK_INT >= 30) window.setDecorFitsSystemWindows(false)
    }

    private val tell = { got: Got -> showCard(got) }

    /** The window can be seen, or a small part of it in picture-in-picture. */
    private var seen = false

    override fun onStart() {
        super.onStart()
        seen = true
        app.player.shown()
    }

    override fun onStop() {
        super.onStop()
        seen = false
        app.player.hidden()
    }

    /** The small window of a video. Closing it ends the video, and making it large again does not. */
    override fun onPictureInPictureModeChanged(small: Boolean, c: Configuration) {
        super.onPictureInPictureModeChanged(small, c)
        if (!small && !seen) app.player.pause()
    }

    override fun onResume() {
        super.onResume()
        main.post(tick)
        app.downloads.ready = tell
    }

    override fun onPause() {
        super.onPause()
        main.removeCallbacks(tick)
    }

    override fun onDestroy() {
        super.onDestroy()
        main.removeCallbacksAndMessages(null)
        if (app.downloads.ready === tell) app.downloads.ready = {}
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (level == TRIM_MEMORY_RUNNING_CRITICAL || level >= TRIM_MEMORY_BACKGROUND) tabs.sleepOthers()
    }

    /** Open an address in the browser's own window. */
    fun browse(url: String) = startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url), this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))

    protected fun noHidden() = updateEngine("Not possible yet", "Private tabs need a newer web engine.")

    fun updateEngine(title: String, why: String) {
        val name = runCatching { WebViewCompat.getCurrentWebViewPackage(this)?.packageName }.getOrNull() ?: "com.google.android.webview"
        AlertDialog.Builder(this).setTitle(title).setMessage("$why\n\nUpdate Android System WebView in the Play Store, then open Blinkr again.").setNegativeButton("Later", null)
            .setPositiveButton("Open Play Store") { _, _ ->
                runCatching { startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("market://details?id=$name"))) }.onFailure { toast("The Play Store is not on this phone") }
            }.show()
    }

    override fun attachBaseContext(base: Context) {
        val mode = (base.applicationContext as? App)?.store?.mode ?: Store(base).mode
        if (mode != 0) applyOverrideConfiguration(Configuration().apply {
            uiMode = if (mode == 1) Configuration.UI_MODE_NIGHT_YES else Configuration.UI_MODE_NIGHT_NO
        })
        super.attachBaseContext(base)
    }

    protected val isDark get() = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES

    /** Colours of the status bar and the navigation bar. `light` says that what lies behind them is light. */
    protected fun paint(light: Boolean, lightBelow: Boolean = light) {
        window.statusBarColor = Color.TRANSPARENT
        window.navigationBarColor = Color.TRANSPARENT
        if (Build.VERSION.SDK_INT >= 30) {
            val up = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
            val down = WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
            window.insetsController?.setSystemBarsAppearance((if (light) up else 0) or (if (lightBelow) down else 0), up or down)
        } else {
            @Suppress("DEPRECATION")
            window.decorView.systemUiVisibility = View.SYSTEM_UI_FLAG_LAYOUT_STABLE or View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN or View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION or
                (if (light) View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR else 0) or (if (lightBelow) View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR else 0)
        }
    }

    fun insets(i: WindowInsets) {
        @Suppress("DEPRECATION")
        val e = if (Build.VERSION.SDK_INT >= 30) i.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.ime() or WindowInsets.Type.displayCutout()) else i.systemWindowInsets
        typing = if (Build.VERSION.SDK_INT >= 30) i.isVisible(WindowInsets.Type.ime()) else e.bottom > dp(120)
        edges = e
        fit()
    }

    /** Keep a page clear of the system bars. A sheet reaches behind the lower one. */
    protected fun room(v: View) {
        val sheet = v.findViewWithTag<View>("sheet")
        v.setPadding(edges.left, edges.top, edges.right, if (sheet == null) edges.bottom else 0)
        sheet?.setPadding(0, 0, 0, edges.bottom)
    }

    /** Put a page over the tab. One with the same name is replaced. */
    fun push(name: String, view: View, remake: (() -> Unit)? = null, closed: () -> Unit = {}) {
        val old = panels.indexOfFirst { it.name == name }
        if (old >= 0) root.removeView(panels.removeAt(old).view)
        view.isClickable = true
        room(view)
        panels.add(Panel(view, name, remake, closed))
        root.addView(view, FILL, FILL)
        frame.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
    }

    fun closePanel() {
        val p = panels.removeLastOrNull() ?: return
        root.removeView(p.view)
        hideKeys(p.view)
        if (panels.isEmpty()) frame.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
        p.closed()
    }

    fun closePanels() { while (panels.isNotEmpty()) closePanel() }

    fun showKeys(e: EditText) {
        e.requestFocus()
        e.postDelayed({ getSystemService(InputMethodManager::class.java).showSoftInput(e, InputMethodManager.SHOW_IMPLICIT) }, 80)
    }

    fun hideKeys(v: View) = getSystemService(InputMethodManager::class.java).hideSoftInputFromWindow(v.windowToken ?: root.windowToken, 0)

    /** A sheet that rises from the bottom. A touch beside it closes it. */
    fun sheet(title: String?, fill: LinearLayout.() -> Unit) {
        val body = column().apply { pad(8, 12) }
        title?.let { body.addView(label(it, 16f, look.text, true, 2).apply { pad(14, 8) }) }
        body.fill()
        val scroll = android.widget.ScrollView(this).apply {
            addView(body)
            background = shape(look.page, 0f).apply { cornerRadii = floatArrayOf(1f, 1f, 1f, 1f, 0f, 0f, 0f, 0f).map { it * dp(22) }.toFloatArray() }
            isClickable = true
            clipToOutline = true
            tag = "sheet"
        }
        val dim = object : FrameLayout(this) {
            override fun onMeasure(w: Int, h: Int) {
                (scroll.layoutParams as LayoutParams).width = minOf(MeasureSpec.getSize(w), dp(560))
                super.onMeasure(w, h)
            }
        }.apply {
            setBackgroundColor(0x88000000.toInt())
            clipToPadding = false
            addView(scroll, FrameLayout.LayoutParams(FILL, WRAP, Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL).apply { topMargin = dp(48) })
        }
        push("sheet", dim)
        dim.setOnClickListener { closePanel() }
        scroll.translationY = dp(240).toFloat()
        scroll.animate().translationY(0f).setDuration(160).start()
    }

    fun LinearLayout.item(icon: String, text: String, note: String? = null, on: Boolean = false, click: () -> Unit) {
        val words = column(label(text, 16f, look.text))
        note?.let { words.addView(label(it, 13f, look.dim, lines = 2)) }
        val r = row(ImageView(context).apply { setImageDrawable(Icon(icon, look.accent, dp(22))); scaleType = ImageView.ScaleType.CENTER }.at(40, 40), words.at(0, WRAP, 1f, left = 8))
        if (on) r.addView(ImageView(context).apply { setImageDrawable(Icon(Icons.CHECK, look.accent, dp(22))); scaleType = ImageView.ScaleType.CENTER }.at(40, 40))
        r.pad(8, 5)
        r.minimumHeight = dp(52)
        r.pressable(look, Color.TRANSPARENT, 12)
        r.setOnClickListener { closePanel(); click() }
        addView(r, FILL, WRAP)
    }

    fun toast(text: String) = Toast.makeText(this, text, Toast.LENGTH_SHORT).show()

    fun copy(text: String) {
        getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("address", text))
        if (Build.VERSION.SDK_INT < 33) toast("Copied")
    }

    fun share(text: String, title: String = "") = startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text).putExtra(Intent.EXTRA_SUBJECT, title), null))

    fun dnsSheet() = sheet("Choose your DNS") {
        addView(label("It turns site names into addresses, for Blinkr only. Pages reload when you change it.", 14f, look.dim, lines = 3).apply { pad(14, 0) })
        addView(servers { closePanel() }.at(FILL, WRAP, left = 6, right = 6, top = 8))
    }

    /** Use another DNS service. */
    fun useDns(name: String, own: String = store.dnsOwn) {
        if (name == store.dnsName && own == store.dnsOwn) return
        store.dnsName = name
        store.dnsOwn = own
        app.applyDns {
            tabs.all.filter { it !== shown }.forEach { tabs.sleep(it) }
            shown?.let { if (!it.home && it.web != null) reload(it) }
            refresh()
        }
    }

    /** A long press on a link or a picture. */
    fun held(t: Tab, w: WebView): Boolean {
        val hit = w.hitTestResult
        val at = hit.extra ?: return false
        when (hit.type) {
            WebView.HitTestResult.SRC_ANCHOR_TYPE -> linkSheet(t, at, null)
            WebView.HitTestResult.IMAGE_TYPE -> linkSheet(t, null, at)
            WebView.HitTestResult.SRC_IMAGE_ANCHOR_TYPE -> w.requestFocusNodeHref(Handler(Looper.getMainLooper()) { m -> linkSheet(t, m.data.getString("url"), at); true }.obtainMessage())
            else -> return false
        }
        return true
    }

    private fun linkSheet(t: Tab, link: String?, picture: String?) = sheet(link ?: picture) {
        if (isWeb(link) && t.site != null) {
            item(Icons.OPEN_IN, "Open in Blinkr") { browse(link!!) }
        } else if (isWeb(link)) {
            item(Icons.PLUS, "Open in a new tab") { tabs.add(link!!, t.kind, show = false, parent = t).also { if (t.kind == Kind.BLINK) it.ends = t.ends }; toast("Opened in the background") }
            if (!t.hidden) item(Icons.TIMER, "Open in a Blink tab") { if (tabs.canHide) tabs.add(link!!, Kind.BLINK, parent = t) else noHidden() }
        }
        if (isWeb(link)) {
            item(Icons.DOWNLOAD, "Download link") { tabs.download(t, link!!, t.web?.settings?.userAgentString.orEmpty(), null, "") }
            item(Icons.TABS, "Copy link") { copy(link!!) }
            item(Icons.SHARE, "Share link") { share(link!!) }
        }
        if (picture != null) {
            if (isWeb(picture)) item(Icons.PICTURE, "Open picture") { if (t.site != null) browse(picture) else tabs.add(picture, t.kind, parent = t) }
            item(Icons.DOWNLOAD, "Save picture") { tabs.download(t, picture, t.web?.settings?.userAgentString.orEmpty(), null, if (picture.startsWith("data:")) "" else "image/jpeg") }
        }
    }

    /** A link to another app. The person decides. */
    fun leave(t: Tab, url: String) {
        val i = outside(url) ?: return
        val instead = i.getStringExtra("browser_fallback_url")?.takeIf { isWeb(it) }
        i.removeExtra("browser_fallback_url")
        val who = packageManager.resolveActivity(i, 0)?.takeIf { it.activityInfo.packageName != "android" }?.loadLabel(packageManager)
        AlertDialog.Builder(this).setTitle(if (who != null) "Open in $who?" else "Open another app?").setMessage("${hostOf(t.url).ifEmpty { "This page" }} wants to leave Blinkr.")
            .setNegativeButton("Stay") { _, _ -> instead?.let { tabs.go(t, it) } }
            .setPositiveButton("Open") { _, _ ->
                try { startActivity(i) } catch (_: Exception) { instead?.let { tabs.go(t, it) } ?: toast("No app can open this") }
            }.show()
    }

    // ---- when a page does not open ----

    protected fun trouble(t: Tab, x: Trouble) = column(
        ImageView(this).apply { setImageDrawable(Icon(if (x.proceed != null) Icons.OPEN else Icons.GLOBE, look.dim, dp(56))) }.at(56, 56),
        label(x.head, 21f, look.text, true, 0).apply { gravity = Gravity.CENTER }.at(WRAP, WRAP, top = 16),
        label(x.body, 15f, look.dim, lines = 0).apply { gravity = Gravity.CENTER }.at(WRAP, WRAP, top = 10, bottom = 20),
        when {
            x.proceed != null -> pill(look, "Go back", true) { t.trouble = null; giveUp(t) }
            else -> pill(look, "Try again", true) { reload(t) }
        }.at(WRAP, WRAP),
        when {
            x.proceed != null -> pill(look, "Open it anyway") { tabs.trust(x.proceed); reload(t) }.at(WRAP, WRAP, top = 10)
            x.dns -> pill(look, "Change DNS") { dnsSheet() }.at(WRAP, WRAP, top = 10)
            else -> View(this).at(1, 1)
        },
    ).apply {
        gravity = Gravity.CENTER
        pad(28, 20)
        setBackgroundColor(look.page)
        isClickable = true
    }

    // ---- full screen and picture-in-picture ----

    fun fullScreen(view: View?, done: WebChromeClient.CustomViewCallback?) {
        full?.let { root.removeView(it) }
        if (view == null) {
            val d = fullDone
            full = null
            fullDone = null
            d?.onCustomViewHidden()
        } else {
            full = view
            fullDone = done
            view.setBackgroundColor(Color.BLACK)
            root.addView(view, FILL, FILL)
        }
        bars(view == null && !wide)
        if (view != null) window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) else window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        if (Build.VERSION.SDK_INT >= 31) runCatching { setPictureInPictureParams(pip().setAutoEnterEnabled(view != null).build()) }
        fit()
        root.requestApplyInsets()
    }

    private fun pip() = PictureInPictureParams.Builder().setAspectRatio(Rational(16, 9))

    protected fun bars(show: Boolean) {
        if (Build.VERSION.SDK_INT >= 30) window.insetsController?.apply {
            systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            if (show) show(WindowInsets.Type.systemBars()) else hide(WindowInsets.Type.systemBars())
        } else if (show) paint() else {
            @Suppress("DEPRECATION")
            window.decorView.systemUiVisibility = View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY or View.SYSTEM_UI_FLAG_FULLSCREEN or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION or
                View.SYSTEM_UI_FLAG_LAYOUT_STABLE or View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN or View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
        }
    }

    /** Leaving Blinkr during a full-screen video keeps it playing in a small window. */
    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        if (full != null && Build.VERSION.SDK_INT < 31) runCatching { enterPictureInPictureMode(pip().build()) }
    }

    // ---- finished downloads ----

    protected fun showCard(got: Got) {
        card?.let { root.removeView(it) }
        val c = column(
            row(ImageView(this).apply { setImageDrawable(Icon(Icons.CHECK, look.accent, dp(24))) }.at(24, 24, right = 12),
                column(label("Download complete", 15f, look.text, true), label("${got.name}, ${Downloads.size(got.bytes)}", 13f, look.dim)).at(0, WRAP, 1f),
                iconButton(look, Icons.CLOSE, "Close", look.dim) { hideCard() }.at(40, 40)),
            row(pill(look, "Open", true) { hideCard(); view(got) }.at(0, WRAP, 1f, right = 8), pill(look, "All downloads") { hideCard(); showDownloads() }.at(0, WRAP, 1f)).at(FILL, WRAP, top = 8),
        ).apply {
            pad(16, 12)
            background = shape(look.page, dp(18).toFloat(), look.line, dp(1))
            elevation = dp(10).toFloat()
            accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
        }
        card = c
        root.addView(c, FrameLayout.LayoutParams(minOf(root.width - dp(24), dp(420)), WRAP, Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL).apply { bottomMargin = edges.bottom + dp(60) })
        ObjectAnimator.ofFloat(c, View.TRANSLATION_Y, dp(80).toFloat(), 0f).setDuration(180).start()
        main.removeCallbacks(cardEnd)
        main.postDelayed(cardEnd, 7000)
    }

    private val cardEnd = Runnable { hideCard() }
    private fun hideCard() {
        card?.let { root.removeView(it) }
        card = null
    }

    fun view(got: Got) {
        // Android lets only file managers and stores install apps, so an app file is shown there.
        val i = if (got.name.endsWith(".apk", true)) Intent(android.app.DownloadManager.ACTION_VIEW_DOWNLOADS) else Downloads.viewer(got)
        try { startActivity(i) } catch (_: ActivityNotFoundException) { toast("No app on this phone can open this file. It is in Downloads") } catch (_: SecurityException) { toast("The file is no longer there") }
    }

    // ---- questions from pages ----

    private var asked = 10
    private val waiting = HashMap<Int, (Boolean) -> Unit>()
    private val files = HashMap<Int, ValueCallback<Array<Uri>>>()

    /** Ask Android for permissions, then go on. */
    private fun allow(list: List<String>, then: (Boolean) -> Unit) {
        val need = list.filter { checkSelfPermission(it) != PackageManager.PERMISSION_GRANTED }
        if (need.isEmpty()) return then(true)
        waiting[++asked] = then
        requestPermissions(need.toTypedArray(), asked)
    }

    override fun onRequestPermissionsResult(code: Int, names: Array<String>, results: IntArray) {
        super.onRequestPermissionsResult(code, names, results)
        waiting.remove(code)?.invoke(results.isNotEmpty() && results.any { it == PackageManager.PERMISSION_GRANTED })
    }

    /** Once, with the first download. Without it the card in the app still tells. */
    fun askForNotes() {
        if (Build.VERSION.SDK_INT >= 33 && !askedNotes) {
            askedNotes = true
            allow(listOf(Manifest.permission.POST_NOTIFICATIONS)) {}
        }
    }

    private fun ask(title: String, yes: () -> Unit, no: () -> Unit) {
        AlertDialog.Builder(this).setTitle(title).setPositiveButton("Allow") { _, _ -> yes() }.setNegativeButton("Block") { _, _ -> no() }.setOnCancelListener { no() }.show()
    }

    fun askPermission(r: PermissionRequest) {
        val wants = r.resources.mapNotNull { x ->
            when (x) {
                PermissionRequest.RESOURCE_VIDEO_CAPTURE -> Triple(x, "camera", Manifest.permission.CAMERA)
                PermissionRequest.RESOURCE_AUDIO_CAPTURE -> Triple(x, "microphone", Manifest.permission.RECORD_AUDIO)
                PermissionRequest.RESOURCE_PROTECTED_MEDIA_ID -> Triple(x, "player for protected video", "")
                else -> null
            }
        }
        if (wants.isEmpty() || r.origin.scheme != "https" && r.origin.host != "localhost") return r.deny()
        ask("Let ${r.origin.host} use your ${wants.joinToString(" and ") { it.second }}?", {
            allow(wants.map { it.third }.filter { it.isNotEmpty() }) {
                val ok = wants.filter { w -> w.third.isEmpty() || checkSelfPermission(w.third) == PackageManager.PERMISSION_GRANTED }.map { it.first }
                if (ok.isEmpty()) r.deny() else r.grant(ok.toTypedArray())
            }
        }, { r.deny() })
    }

    fun askPlace(origin: String, back: GeolocationPermissions.Callback) = ask("Let ${hostOf(origin)} know where you are?", {
        allow(listOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION)) { back.invoke(origin, it, false) }
    }, { back.invoke(origin, false, false) })

    fun askSignIn(host: String, no: () -> Unit, yes: (String, String) -> Unit) {
        val name = EditText(this).apply { hint = "User name"; isSingleLine = true; inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD }
        val word = EditText(this).apply { hint = "Password"; isSingleLine = true; inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD }
        AlertDialog.Builder(this).setTitle("Sign in to $host").setView(column(name.at(FILL, WRAP), word.at(FILL, WRAP)).apply { pad(22, 8) })
            .setPositiveButton("Sign in") { _, _ -> yes(name.text.toString(), word.text.toString()) }.setNegativeButton("Cancel") { _, _ -> no() }.setOnCancelListener { no() }.show().setCanceledOnTouchOutside(false)
    }

    fun pickFiles(p: WebChromeClient.FileChooserParams, done: ValueCallback<Array<Uri>>) {
        val code = ++asked
        files[code] = done
        val i = p.createIntent().apply {
            if (p.mode == WebChromeClient.FileChooserParams.MODE_OPEN_MULTIPLE) putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
            val kinds = p.acceptTypes.filter { it.contains('/') }
            if (kinds.size > 1) { type = "*/*"; putExtra(Intent.EXTRA_MIME_TYPES, kinds.toTypedArray()) } else if (kinds.isEmpty()) type = "*/*"
        }
        try { startActivityForResult(i, code) } catch (_: ActivityNotFoundException) { files.remove(code); done.onReceiveValue(null) }
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(code: Int, result: Int, data: Intent?) {
        super.onActivityResult(code, result, data)
        val done = files.remove(code) ?: return
        val many = data?.clipData
        done.onReceiveValue(if (result != RESULT_OK) null else if (many != null) Array(many.itemCount) { many.getItemAt(it).uri } else data?.data?.let { arrayOf(it) })
    }

    companion object {
        private var askedNotes = false
    }
}

/**
 * Everything in a window. While a page plays, the page is not told that the window is gone. Its engine would stop videos, and some
 * sites stop by themselves.
 */
open class Root(private val a: Shell) : FrameLayout(a) {
    private var held = false

    /**
     * What is behind the system bars and the keyboard is kept free here, so the web engine must not hear of them again. Since
     * version 144 it tells pages about them, and a page then leaves the same room a second time.
     */
    override fun onApplyWindowInsets(i: WindowInsets): WindowInsets {
        a.insets(i)
        return a.margins().let { i.inset(it.left, it.top, it.right, it.bottom) }
    }

    override fun dispatchWindowVisibilityChanged(v: Int) {
        held = v != VISIBLE && (held || a.app.tabs.of(a).any { a.app.player.holds(it) })
        super.dispatchWindowVisibilityChanged(if (held) VISIBLE else v)
    }

    /** Nothing plays any more. The page learns the truth. */
    fun settle() {
        if (!held) return
        held = false
        super.dispatchWindowVisibilityChanged(windowVisibility)
    }

    /** A page is about to play although the window cannot be seen. Gives false when the page knew nothing of that. */
    fun wake(): Boolean {
        if (held || windowVisibility == VISIBLE) return false
        held = true
        super.dispatchWindowVisibilityChanged(VISIBLE)
        return true
    }
}
