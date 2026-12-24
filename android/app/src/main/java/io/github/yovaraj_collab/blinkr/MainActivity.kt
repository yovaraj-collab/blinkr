package io.github.yovaraj_collab.blinkr

import android.Manifest
import android.animation.ObjectAnimator
import android.annotation.SuppressLint
import android.app.Activity
import android.app.AlertDialog
import android.app.PictureInPictureParams
import android.app.role.RoleManager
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
import android.provider.Settings
import android.text.InputType
import android.util.Rational
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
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
import android.widget.TextView
import android.widget.Toast

class MainActivity : Activity() {
    lateinit var app: App
    val store get() = app.store
    val tabs get() = app.tabs
    lateinit var look: Look
    private val main = Handler(Looper.getMainLooper())

    private lateinit var root: FrameLayout
    private lateinit var frame: LinearLayout
    private lateinit var top: LinearLayout
    private lateinit var bottom: LinearLayout
    private lateinit var stage: FrameLayout
    private lateinit var shield: ImageView
    private lateinit var lock: ImageView
    private lateinit var place: TextView
    private lateinit var redo: ImageView
    private lateinit var line: View
    private lateinit var count: TextView
    private lateinit var backward: ImageView
    private lateinit var forward: ImageView
    private var finder: LinearLayout? = null
    private var foundText: TextView? = null
    private var home: HomeView? = null
    private var troubleView: View? = null
    private var troubleShown: Trouble? = null
    /** Pages of our own that lie over the tab, the newest last. */
    private val panels = ArrayList<Panel>()
    private var full: View? = null
    private var fullDone: WebChromeClient.CustomViewCallback? = null
    private var card: View? = null
    private var edges = Insets.NONE
    private var typing = false

    /** A page or a sheet over the tab. `remake` draws it again after something changed. */
    class Panel(val view: View, val name: String, val remake: (() -> Unit)?, val closed: () -> Unit)

    override fun attachBaseContext(base: Context) {
        val mode = (base.applicationContext as? App)?.store?.mode ?: Store(base).mode
        if (mode != 0) applyOverrideConfiguration(Configuration().apply {
            uiMode = if (mode == 1) Configuration.UI_MODE_NIGHT_YES else Configuration.UI_MODE_NIGHT_NO
        })
        super.attachBaseContext(base)
    }

    override fun onCreate(saved: Bundle?) {
        super.onCreate(null)
        app = application as App
        tabs.ui?.let { if (it !== this) tabs.sleepAll() }
        tabs.ui = this
        app.filters.changed = { refresh(); remake("settings") }
        app.downloads.changed = { remake("downloads"); refresh() }
        app.downloads.ready = { got -> showCard(got) }
        if (Build.VERSION.SDK_INT >= 30) window.setDecorFitsSystemWindows(false)
        build()
        if (!started) {
            started = true
            refresh()
            tabs.prepare()
            app.applyDns { begin() }
        } else if (tabs.current != null) {
            tabs.show(tabs.current!!)
            if (!store.toured) tour()
        } else begin()
    }

    /** The first page waits until the web engine knows the DNS choice. */
    private fun begin() {
        if (tabs.all.isEmpty()) {
            val asked = addressIn(intent)
            intent = Intent()
            val (old, active) = if (store.restore) store.loadTabs() else emptyList<Mark>() to 0
            old.forEach { tabs.add(it.url, show = false, title = it.title) }
            when {
                asked != null -> tabs.add(asked)
                old.isNotEmpty() -> tabs.show(tabs.all[active.coerceIn(old.indices)])
                store.toured && store.homeSite && store.homeUrl.isNotEmpty() -> tabs.add(store.homeUrl)
                else -> tabs.add("")
            }
        } else tabs.current?.let { tabs.show(it) } ?: tabs.add("")
        tabs.ready = true
        tabs.save()
        if (!store.toured) tour() else checkEngine()
    }

    /** Asks once for each version of an old web engine. */
    fun checkEngine() {
        if (!tabs.oldEngine) return
        val v = engineVersion()
        if (store.toldOld == v) return
        store.toldOld = v
        updateEngine("Please update the web engine", "This phone's web engine is version ${v.substringBefore('.')}, which is too old for skipping YouTube ads and for private tabs. The rest of Blinkr works.")
    }

    private fun engineVersion() = runCatching { WebViewCompat.getCurrentWebViewPackage(this)?.versionName }.getOrNull().orEmpty().ifEmpty { "unknown" }

    fun updateEngine(title: String, why: String) {
        val name = runCatching { WebViewCompat.getCurrentWebViewPackage(this)?.packageName }.getOrNull() ?: "com.google.android.webview"
        AlertDialog.Builder(this).setTitle(title).setMessage("$why\n\nUpdate Android System WebView in the Play Store, then open Blinkr again.").setNegativeButton("Later", null)
            .setPositiveButton("Open Play Store") { _, _ ->
                runCatching { startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("market://details?id=$name"))) }.onFailure { toast("The Play Store is not on this phone") }
            }.show()
    }

    override fun onNewIntent(i: Intent) {
        super.onNewIntent(i)
        if (i.action == DOWNLOADS) return downloads()
        addressIn(i)?.let { closePanels(); tabs.add(it) }
    }

    private fun addressIn(i: Intent?): String? = when (i?.action) {
        Intent.ACTION_VIEW -> i.dataString?.takeIf { isWeb(it) }
        Intent.ACTION_WEB_SEARCH -> i.getStringExtra("query")?.let { Core.resolve(it, store.engine) }
        Intent.ACTION_SEND -> i.getStringExtra(Intent.EXTRA_TEXT)?.let { t -> Core.resolve(Regex("""https?://\S+""").find(t)?.value ?: t, store.engine) }
        else -> null
    }

    private val tick = object : Runnable {
        override fun run() {
            tabs.tick()
            home?.minute()
            main.postDelayed(this, 15_000)
        }
    }

    override fun onResume() {
        super.onResume()
        main.post(tick)
        tabs.current?.web?.onResume()
    }

    override fun onPause() {
        super.onPause()
        main.removeCallbacks(tick)
        tabs.save()
    }

    override fun onDestroy() {
        super.onDestroy()
        if (tabs.ui === this) {
            tabs.sleepAll()
            tabs.ui = null
            app.filters.changed = {}
            app.downloads.changed = {}
            app.downloads.ready = {}
        }
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (level == TRIM_MEMORY_RUNNING_CRITICAL || level >= TRIM_MEMORY_BACKGROUND) tabs.sleepOthers()
    }

    override fun onConfigurationChanged(c: Configuration) {
        super.onConfigurationChanged(c)
        // Turned or folded: our own pages are laid out again.
        root.post { home?.measured(); panels.lastOrNull()?.remake?.invoke() }
    }

    // ---- the frame around the page ----

    private val isDark get() = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES

    @SuppressLint("ClickableViewAccessibility")
    private fun build() {
        look = Look(isDark, tabs.current?.hidden == true, store.accent)
        root = object : FrameLayout(this) {
            override fun onApplyWindowInsets(i: WindowInsets): WindowInsets {
                inset(i)
                return i
            }
        }
        shield = iconButton(look, Icons.SHIELD, "DNS") { dnsSheet() }
        lock = ImageView(this).apply { scaleType = ImageView.ScaleType.CENTER }
        place = label("", 15f, look.text).apply { gravity = Gravity.CENTER_VERTICAL }
        redo = iconButton(look, Icons.RELOAD, "Reload") { tabs.current?.let { t -> if (t.progress < 100) t.web?.stopLoading().also { t.progress = 100; refresh() } else reload(t) } }
        val box = row(lock.at(34, FILL), place.at(0, FILL, 1f), redo.at(44, FILL)).apply {
            pressable(look, look.field, 14)
            contentDescription = "Address"
            setOnClickListener { edit() }
            setOnLongClickListener { addressSheet(); true }
        }
        top = row(shield.at(46, 46), box.at(0, 44, 1f), iconButton(look, Icons.MENU, "Menu") { menu() }.at(46, 46)).apply { pad(4, 5) }
        line = View(this).apply { setBackgroundColor(look.accent); pivotX = 0f }
        stage = FrameLayout(this)
        backward = iconButton(look, Icons.BACK, "Back") { goBack() }
        forward = iconButton(look, Icons.FORWARD, "Forward") { tabs.current?.web?.goForward() }
        count = label("1", 12f, look.text, true).apply {
            gravity = Gravity.CENTER
            contentDescription = "Tabs"
            setOnClickListener { grid() }
            setOnLongClickListener { newTabSheet(); true }
            background = android.graphics.drawable.LayerDrawable(arrayOf(android.graphics.drawable.InsetDrawable(shape(Color.TRANSPARENT, dp(6).toFloat(), look.text, dp(2)), dp(12))))
        }
        bottom = row(
            backward.at(0, FILL, 1f), forward.at(0, FILL, 1f),
            iconButton(look, Icons.HOME, "Home") { goHome() }.at(0, FILL, 1f),
            iconButton(look, Icons.PLUS, "New tab") { tabs.add("", if (tabs.current?.kind == Kind.PRIVATE) Kind.PRIVATE else Kind.NORMAL) }.apply { setOnLongClickListener { newTabSheet(); true } }.at(0, FILL, 1f),
            FrameLayout(this).apply { addView(count, FrameLayout.LayoutParams(dp(48), dp(48), Gravity.CENTER)) }.at(0, FILL, 1f),
        )
        frame = column(top.at(FILL, WRAP), FrameLayout(this).apply { addView(line, FILL, FILL) }.at(FILL, 2), stage.at(FILL, 0, 1f), bottom.at(FILL, 48))
        root.addView(frame, FILL, FILL)
        setContentView(root)
        paint()
    }

    /** Colours of the frame, the status bar and the navigation bar. */
    private fun paint() {
        root.setBackgroundColor(look.bar)
        window.statusBarColor = Color.TRANSPARENT
        window.navigationBarColor = Color.TRANSPARENT
        if (Build.VERSION.SDK_INT >= 30) {
            val both = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
            window.insetsController?.setSystemBarsAppearance(if (look.dark) 0 else both, both)
        } else {
            @Suppress("DEPRECATION")
            window.decorView.systemUiVisibility = View.SYSTEM_UI_FLAG_LAYOUT_STABLE or View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN or View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION or
                if (look.dark) 0 else View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR or View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR
        }
    }

    private fun inset(i: WindowInsets) {
        @Suppress("DEPRECATION")
        val e = if (Build.VERSION.SDK_INT >= 30) i.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.ime() or WindowInsets.Type.displayCutout()) else i.systemWindowInsets
        typing = if (Build.VERSION.SDK_INT >= 30) i.isVisible(WindowInsets.Type.ime()) else e.bottom > dp(120)
        edges = e
        fit()
    }

    private fun fit() {
        val e = if (full != null) Insets.NONE else edges
        frame.setPadding(e.left, e.top, e.right, e.bottom)
        panels.forEach { room(it.view) }
        bottom.visibility = if (typing || finder != null) View.GONE else View.VISIBLE
        (card?.layoutParams as? FrameLayout.LayoutParams)?.let { it.bottomMargin = edges.bottom + dp(60); card?.requestLayout() }
    }

    /** Keep a page clear of the system bars. A sheet reaches behind the lower one. */
    private fun room(v: View) {
        val sheet = v.findViewWithTag<View>("sheet")
        v.setPadding(edges.left, edges.top, edges.right, if (sheet == null) edges.bottom else 0)
        sheet?.setPadding(0, 0, 0, edges.bottom)
    }

    /** After a change of colours. */
    fun repaint() {
        val open = panels.toList()
        panels.clear()
        stage.removeAllViews()
        home = null
        troubleView = null
        troubleShown = null
        finder = null
        build()
        root.requestApplyInsets()
        attach()
        open.lastOrNull()?.let { if (it.name == "settings") settings() else if (it.name == "tour") tour() }
    }

    /** Put the current tab on the stage. */
    fun attach() {
        val t = tabs.current ?: return
        if ((look.bar != Look(isDark, t.hidden, store.accent).bar)) return repaint()
        closeFinder()
        if (t.home) {
            stage.removeAllViews()
            home = HomeView(this, t).also { stage.addView(it, FILL, FILL) }
        } else {
            home = null
            val w = t.web
            if (w == null || w.parent !== stage) {
                stage.removeAllViews()
                if (w != null) {
                    (w.parent as? ViewGroup)?.removeView(w)
                    stage.addView(w, FILL, FILL)
                }
                troubleView = null
                troubleShown = null
            }
        }
        // Private pages stay out of screenshots and the list of recent apps.
        if (t.hidden) window.addFlags(WindowManager.LayoutParams.FLAG_SECURE) else window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
        refresh()
    }

    private var shown = listOf<Any?>()

    /** How the bars look in the moment before the first tab is there. */
    private fun blank() {
        line.visibility = View.INVISIBLE
        redo.visibility = View.GONE
        place.text = "Search or type an address"
        place.setTextColor(look.dim)
        backward.alpha = 0.35f
        forward.alpha = 0.35f
    }

    fun refresh() {
        val t = tabs.current ?: return blank()
        if (t.trouble !== troubleShown) {
            troubleView?.let { stage.removeView(it) }
            troubleShown = t.trouble
            troubleView = t.trouble?.let { trouble(t, it) }?.also { stage.addView(it, FILL, FILL) }
        }
        line.scaleX = t.progress / 100f
        line.visibility = if (t.progress < 100 && !t.home) View.VISIBLE else View.INVISIBLE
        val busy = t.progress < 100 && !t.home
        val now = listOf(t, t.url, busy, tabs.all.size, t.web?.canGoBack(), t.web?.canGoForward(), t.parent, t.trouble, app.names.broken, store.dnsName, look, t.ends > 0)
        if (now == shown) return
        shown = now
        val px = dp(18)
        lock.setImageDrawable(when {
            t.home -> Icon(Icons.SEARCH, look.dim, px)
            t.trouble != null -> Icon(Icons.INFO, look.warn, px)
            t.ends > 0 -> Icon(Icons.TIMER, look.accent, px)
            t.url.startsWith("https:") -> Icon(Icons.LOCK, look.dim, px)
            else -> Icon(Icons.OPEN, look.warn, px)
        })
        place.text = if (t.home) "Search or type an address" else hostOf(t.url).ifEmpty { t.url }
        place.setTextColor(if (t.home) look.dim else look.text)
        redo.visibility = if (t.home) View.GONE else View.VISIBLE
        redo.setImageDrawable(Icon(if (busy) Icons.CLOSE else Icons.RELOAD, look.dim, dp(22)))
        redo.contentDescription = if (busy) "Stop" else "Reload"
        val own = store.dnsUrl.isNotEmpty() && app.dnsWorks
        shield.setImageDrawable(Icon(Icons.SHIELD, if (app.names.broken) look.warn else if (own) look.accent else look.dim, dp(24)))
        shield.contentDescription = "DNS: ${store.dns.name}"
        count.text = if (tabs.all.size > 99) "99" else tabs.all.size.toString()
        backward.alpha = if (canBack(t)) 1f else 0.35f
        forward.alpha = if (t.web?.canGoForward() == true) 1f else 0.35f
    }

    fun remake(name: String) = panels.lastOrNull()?.takeIf { it.name == name }?.remake?.invoke()

    // ---- moving around ----

    private fun canBack(t: Tab) = t.web?.canGoBack() == true || t.parent in tabs.all

    private fun goBack(): Boolean {
        val t = tabs.current ?: return false
        val w = t.web
        when {
            w?.canGoBack() == true -> { t.trouble = null; t.reader = false; w.goBack() }
            t.parent in tabs.all -> tabs.close(t)
            else -> return false
        }
        return true
    }

    fun goHome() {
        val t = tabs.current ?: return
        tabs.go(t, if (store.homeSite && store.homeUrl.isNotEmpty()) store.homeUrl else "")
    }

    fun open(url: String) {
        closePanels()
        tabs.current?.let { tabs.go(it, url) }
    }

    fun reload(t: Tab) {
        t.trouble = null
        t.reader = false
        val w = t.web ?: return tabs.go(t, t.url)
        if (w.url.isNullOrEmpty() || w.url != t.url) tabs.go(t, t.url) else w.reload()
        refresh()
    }

    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        when {
            full != null -> fullScreen(null, null)
            panels.isNotEmpty() -> if (panels.last().name != "tour") closePanel()
            finder != null -> closeFinder()
            goBack() -> {}
            tabs.current?.let { !it.home && !(store.homeSite && it.url.startsWith(store.homeUrl)) } == true && tabs.all.size > 1 -> tabs.close(tabs.current!!)
            else -> moveTaskToBack(true)
        }
    }

    override fun onKeyShortcut(code: Int, e: KeyEvent): Boolean {
        when (code) {
            KeyEvent.KEYCODE_T -> tabs.add("")
            KeyEvent.KEYCODE_W -> tabs.current?.let { tabs.close(it) }
            KeyEvent.KEYCODE_L -> edit()
            KeyEvent.KEYCODE_R -> tabs.current?.let { reload(it) }
            KeyEvent.KEYCODE_F -> find()
            else -> return super.onKeyShortcut(code, e)
        }
        return true
    }

    // ---- pages of our own ----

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

    // ---- menus ----

    private fun menu() {
        val t = tabs.current ?: return
        val site = !t.home
        sheet(null) {
            if (site) {
                val marked = store.marked(t.url)
                val quick = row().apply { gravity = Gravity.CENTER }
                fun quick(icon: String, text: String, click: () -> Unit) {
                    val c = column(ImageView(context).apply { setImageDrawable(Icon(icon, look.accent, dp(24))); scaleType = ImageView.ScaleType.CENTER }.at(FILL, 34), label(text, 12f, look.text).apply { gravity = Gravity.CENTER }.at(FILL, WRAP))
                    c.pad(2, 8)
                    c.pressable(look, look.field, 12)
                    c.contentDescription = text
                    c.setOnClickListener { closePanel(); click() }
                    quick.addView(c.at(0, WRAP, 1f, left = 4, right = 4, bottom = 6))
                }
                quick(if (marked) Icons.STAR_FULL else Icons.STAR, if (marked) "Saved" else "Bookmark") { toast(if (store.toggleMark(t.url, t.title)) "Bookmark added" else "Bookmark removed") }
                quick(Icons.SHARE, "Share") { share(t.url, t.title) }
                quick(Icons.SEARCH, "Find") { find() }
                quick(Icons.BOOK, if (t.reader) "Page" else "Reader") { reader(t) }
                addView(quick, FILL, WRAP)
            }
            item(Icons.TIMER, "New Blink tab", "Private, and closes itself after ${store.blinkMin} minutes") { addHidden(Kind.BLINK) }
            item(Icons.MOON, "New private tab") { addHidden(Kind.PRIVATE) }
            item(Icons.MARK, "Bookmarks") { bookmarks() }
            item(Icons.CLOCK, "History") { history() }
            item(Icons.DOWNLOAD, "Downloads", app.downloads.running.size.takeIf { it > 0 }?.let { "$it in progress" }) { downloads() }
            if (site) {
                item(Icons.DESK, "Desktop site", on = t.desktop) { tabs.setDesktop(t, !t.desktop) }
                item(Icons.HOME, "Use this page as home") { store.homeUrl = t.url; store.homeSite = true; toast("The Home button opens this page now") }
                if (store.block) item(Icons.SHIELD, "${t.blocked.get()} blocked on this page", "Ads and trackers") { settings("Privacy") }
            }
            item(Icons.GEAR, "Settings") { settings() }
        }
    }

    fun addHidden(kind: Kind) {
        if (tabs.canHide) { closePanels(); tabs.add("", kind) } else updateEngine("Not possible yet", "Private tabs need a newer web engine.")
    }

    private fun newTabSheet() = sheet("New tab") {
        item(Icons.PLUS, "Tab") { closePanels(); tabs.add("") }
        item(Icons.TIMER, "Blink tab", "Private, and closes itself after ${store.blinkMin} minutes") { addHidden(Kind.BLINK) }
        item(Icons.MOON, "Private tab", "Keeps no history. Cookies go when the last one closes") { addHidden(Kind.PRIVATE) }
    }

    private fun addressSheet() {
        val t = tabs.current ?: return
        val clip = getSystemService(ClipboardManager::class.java)
        sheet(if (t.home) "Address" else t.url) {
            if (!t.home) item(Icons.TABS, "Copy address") { copy(t.url) }
            if (clip.hasPrimaryClip()) item(Icons.FORWARD, "Paste and go") {
                clip.primaryClip?.getItemAt(0)?.coerceToText(this@MainActivity)?.toString()?.takeIf { it.isNotBlank() }?.let { open(Core.resolve(it, store.engine)) }
            }
            if (!t.home) item(Icons.SHARE, "Share") { share(t.url, t.title) }
        }
    }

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
            tabs.all.filter { it !== tabs.current }.forEach { tabs.sleep(it) }
            tabs.current?.let { if (!it.home && it.web != null) reload(it) }
            refresh()
        }
    }

    private fun reader(t: Tab) {
        val js = assets.open("reader.js").bufferedReader().readText().replace("DARK", look.dark.toString())
        t.web?.evaluateJavascript(js) { t.reader = it == "\"on\"" }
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
        if (isWeb(link)) {
            item(Icons.PLUS, "Open in a new tab") { tabs.add(link!!, t.kind, show = false, parent = t).also { if (t.kind == Kind.BLINK) it.ends = t.ends }; toast("Opened in the background") }
            if (!t.hidden) item(Icons.TIMER, "Open in a Blink tab") { if (tabs.canHide) tabs.add(link!!, Kind.BLINK, parent = t) else addHidden(Kind.BLINK) }
            item(Icons.DOWNLOAD, "Download link") { tabs.download(t, link!!, t.web?.settings?.userAgentString.orEmpty(), null, "") }
            item(Icons.TABS, "Copy link") { copy(link!!) }
            item(Icons.SHARE, "Share link") { share(link!!) }
        }
        if (picture != null) {
            if (isWeb(picture)) item(Icons.PICTURE, "Open picture") { tabs.add(picture, t.kind, parent = t) }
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

    // ---- the address box ----

    private fun edit() {
        val t = tabs.current ?: return
        val field = EditText(this).apply {
            setText(t.url)
            setSelectAllOnFocus(true)
            hint = "Search or type an address"
            setHintTextColor(look.dim)
            setTextColor(look.text)
            textSize = 16f
            background = null
            isSingleLine = true
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
            imeOptions = EditorInfo.IME_ACTION_GO or if (t.hidden) EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING else 0
            pad(4, 0)
        }
        val list = column()
        val page = column(
            row(
                iconButton(look, Icons.BACK, "Close") { closePanel() }.at(46, 46),
                row(field.at(0, FILL, 1f, left = 10), iconButton(look, Icons.CLOSE, "Clear", look.dim) { field.setText(""); showKeys(field) }.at(44, FILL)).apply { background = shape(look.field, dp(14).toFloat(), look.accent, dp(2)) }.at(0, 48, 1f, right = 8),
            ).apply { pad(2, 6) }.at(FILL, WRAP),
            android.widget.ScrollView(this).apply { addView(list) }.at(FILL, 0, 1f),
        ).apply { setBackgroundColor(look.page) }
        var before = emptyList<Mark>()
        // Runs in a short pause between keys, so that typing itself stays quick.
        val fill = Runnable {
            val q = field.text.toString()
            val found = if (q == t.url) emptyList() else store.suggest(q, 8)
            if (found == before) return@Runnable
            before = found
            list.removeAllViews()
            for (m in found) list.addView(entry(m.title.ifBlank { hostOf(m.url) }, m.url, tabs.iconFor(hostOf(m.url)), if (store.marked(m.url)) Icons.STAR else Icons.CLOCK) { open(m.url) })
        }
        field.addTextChangedListener(object : android.text.TextWatcher {
            override fun beforeTextChanged(s: CharSequence, a: Int, b: Int, c: Int) {}
            override fun onTextChanged(s: CharSequence, a: Int, b: Int, c: Int) {}
            override fun afterTextChanged(s: android.text.Editable) {
                main.removeCallbacks(fill)
                main.postDelayed(fill, 90)
            }
        })
        field.setOnEditorActionListener { v, _, e ->
            if (e == null || e.action == KeyEvent.ACTION_DOWN) v.text.toString().takeIf { it.isNotBlank() }?.let { open(Core.resolve(it, store.engine)) } ?: closePanel()
            true
        }
        push("edit", page)
        showKeys(field)
    }

    fun search() = edit()

    /** A line in a list: picture, title, note. */
    fun entry(title: String, note: String, icon: android.graphics.Bitmap?, glyph: String, end: View? = null, click: () -> Unit): View {
        val pic = ImageView(this).apply {
            if (icon != null) setImageBitmap(icon) else setImageDrawable(Icon(glyph, look.dim, dp(22)))
            scaleType = if (icon != null) ImageView.ScaleType.FIT_CENTER else ImageView.ScaleType.CENTER
        }
        val r = row(pic.at(24, 24, left = 8, right = 14), column(label(title, 16f, look.text), label(note, 13f, look.dim)).at(0, WRAP, 1f))
        end?.let { r.addView(it) }
        r.pad(8, 8)
        r.minimumHeight = dp(56)
        r.pressable(look, Color.TRANSPARENT, 12)
        r.setOnClickListener { click() }
        return r
    }

    // ---- find in page ----

    private fun find() {
        val w = tabs.current?.web ?: return
        closeFinder()
        val field = EditText(this).apply {
            hint = "Find on this page"
            setHintTextColor(look.dim)
            setTextColor(look.text)
            textSize = 16f
            background = null
            isSingleLine = true
            imeOptions = EditorInfo.IME_ACTION_SEARCH
        }
        val n = label("", 13f, look.dim)
        foundText = n
        val bar = row(field.at(0, FILL, 1f, left = 14), n.at(WRAP, WRAP), iconButton(look, Icons.UP, "Previous") { w.findNext(false) }.at(46, FILL),
            iconButton(look, Icons.DOWN, "Next") { w.findNext(true) }.at(46, FILL), iconButton(look, Icons.CLOSE, "Close") { closeFinder() }.at(46, FILL))
        field.addTextChangedListener(object : android.text.TextWatcher {
            override fun beforeTextChanged(s: CharSequence, a: Int, b: Int, c: Int) {}
            override fun onTextChanged(s: CharSequence, a: Int, b: Int, c: Int) {}
            override fun afterTextChanged(s: android.text.Editable) { w.findAllAsync(s.toString()); if (s.isEmpty()) n.text = "" }
        })
        field.setOnEditorActionListener { _, _, _ -> w.findNext(true); true }
        finder = bar
        frame.addView(bar, LinearLayout.LayoutParams(FILL, dp(52)))
        fit()
        showKeys(field)
    }

    fun found(at: Int, of: Int) { foundText?.text = if (of == 0) "None" else "$at of $of" }

    private fun closeFinder() {
        val f = finder ?: return
        hideKeys(f)
        frame.removeView(f)
        finder = null
        foundText = null
        tabs.current?.web?.clearMatches()
        fit()
    }

    // ---- when a page does not open ----

    private fun trouble(t: Tab, x: Trouble) = column(
        ImageView(this).apply { setImageDrawable(Icon(if (x.proceed != null) Icons.OPEN else Icons.GLOBE, look.dim, dp(56))) }.at(56, 56),
        label(x.head, 21f, look.text, true, 0).apply { gravity = Gravity.CENTER }.at(WRAP, WRAP, top = 16),
        label(x.body, 15f, look.dim, lines = 0).apply { gravity = Gravity.CENTER }.at(WRAP, WRAP, top = 10, bottom = 20),
        when {
            x.proceed != null -> pill(look, "Go back", true) { t.trouble = null; if (!goBack()) tabs.go(t, "") }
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
        bars(view == null)
        if (Build.VERSION.SDK_INT >= 31) runCatching { setPictureInPictureParams(pip().setAutoEnterEnabled(view != null).build()) }
        fit()
    }

    private fun pip() = PictureInPictureParams.Builder().setAspectRatio(Rational(16, 9))

    private fun bars(show: Boolean) {
        if (Build.VERSION.SDK_INT >= 30) window.insetsController?.apply {
            systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            if (show) show(WindowInsets.Type.systemBars()) else hide(WindowInsets.Type.systemBars())
        } else if (show) paint() else {
            @Suppress("DEPRECATION")
            window.decorView.systemUiVisibility = View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY or View.SYSTEM_UI_FLAG_FULLSCREEN or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION or
                View.SYSTEM_UI_FLAG_LAYOUT_STABLE or View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN or View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
        }
        if (show) window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) else window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    }

    /** Leaving Blinkr during a full-screen video keeps it playing in a small window. */
    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        if (full != null && Build.VERSION.SDK_INT < 31) runCatching { enterPictureInPictureMode(pip().build()) }
    }

    // ---- finished downloads ----

    private fun showCard(got: Got) {
        card?.let { root.removeView(it) }
        val c = column(
            row(ImageView(this).apply { setImageDrawable(Icon(Icons.CHECK, look.accent, dp(24))) }.at(24, 24, right = 12),
                column(label("Download complete", 15f, look.text, true), label("${got.name}, ${Downloads.size(got.bytes)}", 13f, look.dim)).at(0, WRAP, 1f),
                iconButton(look, Icons.CLOSE, "Close", look.dim) { hideCard() }.at(40, 40)),
            row(pill(look, "Open", true) { hideCard(); view(got) }.at(0, WRAP, 1f, right = 8), pill(look, "All downloads") { hideCard(); downloads() }.at(0, WRAP, 1f)).at(FILL, WRAP, top = 8),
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
        if (code == ROLE) return remake("settings") ?: Unit
        val done = files.remove(code) ?: return
        val many = data?.clipData
        done.onReceiveValue(if (result != RESULT_OK) null else if (many != null) Array(many.itemCount) { many.getItemAt(it).uri } else data?.data?.let { arrayOf(it) })
    }

    // ---- default browser ----

    val isDefault get() = getSystemService(RoleManager::class.java).isRoleHeld(RoleManager.ROLE_BROWSER)

    fun makeDefault() {
        val roles = getSystemService(RoleManager::class.java)
        if (!isDefault && roles.isRoleAvailable(RoleManager.ROLE_BROWSER)) startActivityForResult(roles.createRequestRoleIntent(RoleManager.ROLE_BROWSER), ROLE)
        else runCatching { startActivity(Intent(Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS)) }
    }

    companion object {
        const val DOWNLOADS = "io.github.yovaraj_collab.blinkr.DOWNLOADS"
        private const val ROLE = 5
        private var started = false
        private var askedNotes = false
    }
}
