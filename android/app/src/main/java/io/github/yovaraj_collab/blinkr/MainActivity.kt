package io.github.yovaraj_collab.blinkr

import android.annotation.SuppressLint
import android.app.role.RoleManager
import android.content.ClipboardManager
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Color
import android.graphics.Insets
import androidx.webkit.WebViewCompat
import android.os.Bundle
import android.provider.Settings
import android.text.InputType
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast

class MainActivity : Shell() {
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

    override fun onCreate(saved: Bundle?) {
        super.onCreate(null)
        tabs.ui?.let { if (it !== this) tabs.sleepAll() }
        tabs.ui = this
        app.filters.changed = { refresh(); remake("settings") }
        app.downloads.changed = { remake("downloads"); refresh() }
        build()
        if (!started) Sites.listen(app) { tabs.ui?.pinning = false; android.widget.Toast.makeText(app, "$it is on your Home screen", android.widget.Toast.LENGTH_LONG).show() }
        if (!started) {
            started = true
            refresh()
            app.start { begin() }
        } else if (tabs.current != null) {
            tabs.show(tabs.current!!)
            if (!store.toured) tour()
        } else begin()
    }

    /** The first page waits until the web engine knows the DNS choice. */
    private fun begin() {
        var called = false
        if (tabs.all.isEmpty()) {
            val asked = addressIn(intent)
            called = asked != null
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
        if (!store.toured) return tour()
        checkEngine()
        // Not on the way to a page that another app has opened.
        if (!called) main.postDelayed({ if (panels.isEmpty() && full == null && !typing && finder == null && hasWindowFocus()) askDefault() }, 1200)
    }

    /** Asks once for each version of an old web engine. */
    fun checkEngine() {
        if (!tabs.oldEngine) return
        val v = engineVersion()
        if (store.toldOld == v) return
        store.toldOld = v
        updateEngine("Please update the web engine", "This phone's web engine is version ${v.substringBefore('.')}, which is too old for skipping ads and for private tabs. The rest of Blinkr works.")
    }

    private fun engineVersion() = runCatching { WebViewCompat.getCurrentWebViewPackage(this)?.versionName }.getOrNull().orEmpty().ifEmpty { "unknown" }

    override fun onNewIntent(i: Intent) {
        super.onNewIntent(i)
        if (i.action == DOWNLOADS) return downloads()
        if (i.action == PLAYING) return tabs.all.firstOrNull { it.id == i.getIntExtra(PLAYING, 0) }?.let { closePanels(); if (it !== tabs.current) tabs.show(it) } ?: Unit
        val url = addressIn(i) ?: return
        closePanels()
        // A shortcut goes back to its tab when that is still open.
        tabs.all.firstOrNull { i.hasExtra(KEPT) && !it.hidden && it.url == url }?.let { tabs.show(it) } ?: tabs.add(url)
    }

    private fun addressIn(i: Intent?): String? = when (i?.action) {
        Intent.ACTION_VIEW -> i.dataString?.takeIf { isWeb(it) }
        Intent.ACTION_WEB_SEARCH -> i.getStringExtra("query")?.let { Core.resolve(it, store.engine) }
        Intent.ACTION_SEND -> i.getStringExtra(Intent.EXTRA_TEXT)?.let { t -> Core.resolve(Regex("""https?://\S+""").find(t)?.value ?: t, store.engine) }
        else -> null
    }

    override fun minute() {
        super.minute()
        home?.minute()
    }

    override val shown get() = tabs.current

    override fun onResume() {
        super.onResume()
        // The window of an installed site may have put the tabs to sleep.
        tabs.current?.let { if (it.web != null) it.web!!.onResume() else if (started && !it.home) tabs.show(it) }
    }

    /** Android was asked to put an icon on the Home screen, and has not answered yet. */
    var pinning = false

    override fun onPause() {
        super.onPause()
        pinning = false // its question covers this window
        tabs.save()
    }

    override fun onDestroy() {
        super.onDestroy()
        if (tabs.ui === this) {
            tabs.sleepAll()
            tabs.ui = null
            app.filters.changed = {}
            app.downloads.changed = {}
        }
    }

    override fun onConfigurationChanged(c: Configuration) {
        super.onConfigurationChanged(c)
        // Turned or folded: our own pages are laid out again.
        root.post { home?.measured(); panels.lastOrNull()?.remake?.invoke() }
    }

    // ---- the frame around the page ----

    @SuppressLint("ClickableViewAccessibility")
    private fun build() {
        look = Look(isDark, tabs.current?.hidden == true, store.accent)
        root = Root(this)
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

    override fun paint() {
        root.setBackgroundColor(look.bar)
        paint(!look.dark)
    }

    override fun margins(): Insets = if (full != null) Insets.NONE else edges

    override fun fit() {
        val e = margins()
        frame.setPadding(e.left, e.top, e.right, e.bottom)
        panels.forEach { room(it.view) }
        bottom.visibility = if (typing || finder != null) View.GONE else View.VISIBLE
        (card?.layoutParams as? FrameLayout.LayoutParams)?.let { it.bottomMargin = edges.bottom + dp(60); card?.requestLayout() }
    }

    /** After a change of colours. */
    fun repaint() {
        val open = panels.toList()
        panels.clear()
        stage.removeAllViews()
        front = null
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
    override fun attach() {
        val t = tabs.current ?: return
        if ((look.bar != Look(isDark, t.hidden, store.accent).bar)) return repaint()
        closeFinder()
        home = if (t.home) HomeView(this, t) else null
        val v = home ?: t.web
        if (v == null || stage.childCount == 0 || v !== front) {
            // A video in full screen would lie over the other tab.
            if (full != null) fullScreen(null, null)
            troubleView?.let { stage.removeView(it) }
            troubleView = null
            troubleShown = null
            stand(v)
        }
        // Private pages stay out of screenshots and the list of recent apps.
        if (t.hidden) window.addFlags(WindowManager.LayoutParams.FLAG_SECURE) else window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
        refresh()
    }

    private var front: View? = null

    /** One view on the stage. Pages that play stay under it, because the engine stops the video of a page that is in no window. */
    private fun stand(v: View?) {
        front = v
        val under = tabs.all.filter { it.web != null && it.web !== v && app.player.holds(it) }.map { it.web!! }
        for (i in stage.childCount - 1 downTo 0) stage.getChildAt(i).let { if (it !== v && it !== troubleView && it !in under) stage.removeViewAt(i) }
        under.forEach { carry(it) }
        if (v == null) return
        v.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
        if (v.parent !== stage) {
            (v.parent as? ViewGroup)?.removeView(v)
            stage.addView(v, FILL, FILL)
        } else v.bringToFront()
        troubleView?.bringToFront()
    }

    /** Puts a page that plays, or is about to, under the one that is seen. */
    fun carry(w: View) {
        if (w === front) return
        w.clearFocus()
        w.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
        if (w.parent == null) stage.addView(w, 0, FrameLayout.LayoutParams(FILL, FILL))
    }

    /** Pages that no longer play leave the stage. */
    fun tidy() { if (front != null) stand(front) }

    private var drawn = listOf<Any?>()

    /** How the bars look in the moment before the first tab is there. */
    private fun blank() {
        line.visibility = View.INVISIBLE
        redo.visibility = View.GONE
        place.text = "Search or type an address"
        place.setTextColor(look.dim)
        backward.alpha = 0.35f
        forward.alpha = 0.35f
    }

    override fun refresh() {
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
        if (now == drawn) return
        drawn = now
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

    /** The icon of a bookmark has become better. */
    fun marksSeen() { home?.measured(); remake("bookmarks") }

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

    override fun giveUp(t: Tab) { if (!goBack()) tabs.go(t, "") }
    override fun showDownloads() = downloads()

    override fun reload(t: Tab) {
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
                quick(if (marked) Icons.STAR_FULL else Icons.STAR, if (marked) "Saved" else "Bookmark") { if (store.toggleMark(t.url, t.title)) { toast("Bookmark added"); tabs.better(t) } else toast("Bookmark removed") }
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
                if (isWeb(t.url) && !t.hidden && t.trouble == null) item(Icons.INSTALL, "Install app", "Put this site on your Home screen") { install(t) }
                item(Icons.HOME, "Use this page as home") { store.homeUrl = t.url; store.homeSite = true; toast("The Home button opens this page now") }
                if (store.block) item(Icons.SHIELD, "${t.blocked.get()} blocked on this page", "Ads and trackers") { settings("Privacy") }
            }
            item(Icons.GEAR, "Settings") { settings() }
        }
    }

    fun addHidden(kind: Kind) {
        if (tabs.canHide) { closePanels(); tabs.add("", kind) } else noHidden()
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

    private fun reader(t: Tab) {
        val js = assets.open("reader.js").bufferedReader().readText().replace("DARK", look.dark.toString())
        t.web?.evaluateJavascript(js) { t.reader = it == "\"on\"" }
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

    override fun found(at: Int, of: Int) { foundText?.text = if (of == 0) "None" else "$at of $of" }

    private fun closeFinder() {
        val f = finder ?: return
        hideKeys(f)
        frame.removeView(f)
        finder = null
        foundText = null
        tabs.current?.web?.clearMatches()
        fit()
    }

    // ---- default browser ----

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(code: Int, result: Int, data: Intent?) {
        super.onActivityResult(code, result, data)
        if (code != ROLE) return
        remake("settings")
        if (result == RESULT_OK && isDefault) toast("Blinkr is your default browser")
        // Android gives no answer but "no" after a person has said so twice. Its own list still works.
        else if (System.currentTimeMillis() - roleAt < 500) runCatching { startActivity(Intent(Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS)) }
    }

    private var roleAt = 0L

    /** At the first start, and once more after a week. The setting is always there. */
    fun askDefault() {
        val now = System.currentTimeMillis()
        if (isDefault || store.asked >= 2 || store.asked == 1 && now - store.askedAt < 7 * 24 * 3600_000L || !getSystemService(RoleManager::class.java).isRoleAvailable(RoleManager.ROLE_BROWSER)) return
        store.asked++
        store.askedAt = now
        sheet("Make Blinkr your default browser?") {
            addView(label("Links from your messages, mail and other apps then open in Blinkr, with its ad skipping and your DNS choice. You can change it at any time in Settings.", 14f, look.dim, lines = 0).apply { pad(14, 0) })
            addView(row(pill(look, "Set as default", true) { closePanel(); makeDefault() }.at(0, WRAP, 1f, right = 8), pill(look, "Not now") { closePanel() }.at(0, WRAP, 1f)).apply { pad(14, 14) }, FILL, WRAP)
        }
    }

    val isDefault get() = getSystemService(RoleManager::class.java).isRoleHeld(RoleManager.ROLE_BROWSER)

    fun makeDefault() {
        val roles = getSystemService(RoleManager::class.java)
        roleAt = System.currentTimeMillis()
        if (!isDefault && roles.isRoleAvailable(RoleManager.ROLE_BROWSER)) startActivityForResult(roles.createRequestRoleIntent(RoleManager.ROLE_BROWSER), ROLE)
        else runCatching { startActivity(Intent(Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS)) }
    }

    companion object {
        /** Marks the address of a shortcut on the Home screen. */
        const val KEPT = "kept"
        const val DOWNLOADS = "io.github.yovaraj_collab.blinkr.DOWNLOADS"
        /** Shows the page that plays. */
        const val PLAYING = "io.github.yovaraj_collab.blinkr.PLAYING"
        private const val ROLE = 5
        private var started = false
    }
}
