package io.github.yovaraj_collab.blinkr

import android.annotation.SuppressLint
import android.app.ActivityManager
import android.content.Intent
import android.content.pm.ActivityInfo
import android.graphics.Color
import android.graphics.Insets
import android.os.Bundle
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView

/** The window of an installed site: only the page, in the colours of the site. Each site has its own card in the list of recent apps. */
class SiteActivity : Shell() {
    private lateinit var site: Site
    /** The page of the site, and pages that opened from it in a window, such as a sign-in. The last one is seen. */
    val pages = ArrayList<Tab>()
    override val shown get() = pages.lastOrNull()
    override val wide get() = site.display == "fullscreen"

    private lateinit var stage: FrameLayout
    private lateinit var above: View
    private lateinit var below: View
    private lateinit var bar: LinearLayout
    private lateinit var leaveBar: ImageView
    private lateinit var lock: ImageView
    private lateinit var place: TextView
    private lateinit var line: View
    private var troubleView: View? = null
    private var troubleShown: Trouble? = null
    private var splash: View? = null
    private val picture by lazy { Sites.icon(this, site.id) ?: Sites.middle(Sites.letter(site)) }
    /** The colour that the open page wishes for the status bar. */
    private var wish = 0

    override fun onCreate(saved: Bundle?) {
        super.onCreate(null)
        site = Site.read(intent) ?: return finish()
        tabs.sites.add(this)
        wish = site.color
        look = Look(isDark, false, store.accent)
        build()
        name()
        requestedOrientation = when (site.turn) {
            "portrait", "portrait-primary" -> ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
            "landscape" -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
            "landscape-primary" -> ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE
            else -> ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
        }
        if (wide) bars(false)
        val t = Tab(Kind.NORMAL, site.url, site.name).also { it.site = this }
        pages.add(t)
        val was = kept.remove(site.id)
        val at = saved?.getString("at")?.takeIf { site.has(it) } ?: site.url
        app.start {
            if (isDestroyed) return@start
            if (was != null) tabs.bring(t, was) else tabs.go(t, at)
            attach()
        }
    }

    /** Name and icon in the list of recent apps. */
    private fun name() {
        @Suppress("DEPRECATION")
        setTaskDescription(ActivityManager.TaskDescription(site.name, picture, (if (wish != 0) wish else look.bar) or (0xff shl 24)))
    }

    /** The icon was touched again. The page stays as it is. */
    override fun onNewIntent(i: Intent) {
        super.onNewIntent(i)
        val s = Site.read(i) ?: return
        intent = i
        site = s
        name()
    }

    override fun onSaveInstanceState(out: Bundle) {
        super.onSaveInstanceState(out)
        pages.firstOrNull()?.let { out.putString("at", it.url) }
    }

    override fun onDestroy() {
        // Android builds the window again when it changes between dark and light. The page then continues where it was.
        if (isChangingConfigurations) pages.firstOrNull()?.web?.let { w -> kept[site.id] = Bundle().also { w.saveState(it) } }
        pages.toList().forEach { tabs.kill(it) }
        pages.clear()
        tabs.sites.remove(this)
        super.onDestroy()
    }

    // ---- the window ----

    @SuppressLint("ClickableViewAccessibility")
    private fun build() {
        root = object : Root(this) {
            override fun onInterceptTouchEvent(e: MotionEvent) = pulled(e)
        }
        above = View(this)
        below = View(this)
        leaveBar = iconButton(look, Icons.CLOSE, "Back to ${site.name}") { if (outside) home() else onBackPressed() }
        lock = ImageView(this).apply { scaleType = ImageView.ScaleType.CENTER }
        place = label("", 15f, look.text)
        bar = row(leaveBar.at(48, 48), lock.at(26, 48), place.at(0, WRAP, 1f, left = 2), iconButton(look, Icons.MENU, "Menu") { menu() }.at(48, 48)).apply { setBackgroundColor(look.bar) }
        stage = FrameLayout(this)
        line = View(this).apply { setBackgroundColor(look.accent); pivotX = 0f }
        val middle = FrameLayout(this).apply {
            addView(stage, FILL, FILL)
            addView(line, FrameLayout.LayoutParams(FILL, dp(2), Gravity.TOP))
        }
        frame = column(above.at(FILL, 0), bar.at(FILL, WRAP), middle.at(FILL, 0, 1f), below.at(FILL, 0))
        root.addView(frame, FILL, FILL)
        val back = if (site.back != 0) site.back else look.page
        splash = column(
            ImageView(this).apply { setImageBitmap(picture); background = shape(back, dp(24).toFloat()); clipToOutline = true }.at(96, 96),
            label(site.name, 18f, if (Color.luminance(back) > 0.4f) 0xff182428.toInt() else 0xffe9eff0.toInt()).at(WRAP, WRAP, top = 18),
        ).apply { gravity = Gravity.CENTER; setBackgroundColor(back) }
        root.addView(splash, FILL, FILL)
        setContentView(root)
        paint()
    }

    /** Whether the open page belongs to another site. The person then sees where they are. */
    private val outside get() = shown?.let { isWeb(it.url) && !site.has(it.url) || it.url == "about:blank" } == true

    override fun paint() {
        val barred = bar.visibility == View.VISIBLE
        val up = if (barred || wish == 0) look.bar else wish
        val down = if (splash != null && site.back != 0) site.back else look.bar
        root.setBackgroundColor(down)
        above.setBackgroundColor(up)
        below.setBackgroundColor(down)
        val under = if (splash != null) site.back.takeIf { it != 0 } ?: look.page else up
        paint(Color.luminance(under) > 0.4f, Color.luminance(down) > 0.4f)
        if (wide) bars(false)
    }

    override fun margins(): Insets = if (full != null) Insets.NONE else if (wide) Insets.of(0, 0, 0, if (typing) edges.bottom else 0) else edges

    override fun fit() {
        val e = margins()
        frame.setPadding(e.left, 0, e.right, 0)
        fun View.tall(px: Int) { if (layoutParams.height != px) { layoutParams.height = px; requestLayout() } }
        above.tall(e.top)
        below.tall(e.bottom)
        panels.forEach { room(it.view) }
        (card?.layoutParams as? FrameLayout.LayoutParams)?.let { it.bottomMargin = edges.bottom + dp(60); card?.requestLayout() }
    }

    override fun attach() {
        val t = shown ?: return
        val w = t.web
        if (w == null || w.parent !== stage) {
            stage.removeAllViews()
            troubleView = null
            troubleShown = null
            if (w != null) {
                (w.parent as? ViewGroup)?.removeView(w)
                stage.addView(w, FILL, FILL)
            }
        }
        refresh()
    }

    override fun refresh() {
        val t = shown ?: return
        if (t.trouble !== troubleShown) {
            troubleView?.let { stage.removeView(it) }
            troubleShown = t.trouble
            troubleView = t.trouble?.let { trouble(t, it) }?.also { stage.addView(it, FILL, FILL); visible() }
        }
        line.scaleX = t.progress / 100f
        line.visibility = if (t.progress < 100) View.VISIBLE else View.INVISIBLE
        if (t.progress >= 100) endPull()
        val show = outside || site.display == "minimal-ui"
        val was = bar.visibility == View.VISIBLE
        bar.visibility = if (show && full == null) View.VISIBLE else View.GONE
        if (show) {
            leaveBar.setImageDrawable(Icon(if (outside) Icons.CLOSE else Icons.BACK, look.text, dp(24)))
            leaveBar.contentDescription = if (outside) "Back to ${site.name}" else "Back"
            lock.setImageDrawable(when {
                t.trouble != null -> Icon(Icons.INFO, look.warn, dp(17))
                t.url.startsWith("https:") -> Icon(Icons.LOCK, look.dim, dp(17))
                else -> Icon(Icons.OPEN, look.warn, dp(17))
            })
            place.text = hostOf(t.url).ifEmpty { "Opening" }
        }
        if (was != (bar.visibility == View.VISIBLE)) paint()
    }

    /** The first page has something to show. */
    fun visible() {
        val s = splash ?: return
        splash = null
        s.animate().alpha(0f).setDuration(160).withEndAction { root.removeView(s) }.start()
        paint()
    }

    /** A page may change its colour, for example with dark and light. */
    fun loaded(t: Tab) {
        visible()
        if (t !== shown || !site.has(t.url)) return
        t.web?.evaluateJavascript("""(() => { for (const m of document.querySelectorAll('meta[name="theme-color" i]')) if (!m.media || matchMedia(m.media).matches) {
            const c = document.createElement('canvas').getContext('2d'); c.fillStyle = m.content; return c.fillStyle } return '' })()""") {
            val c = About.color(it.trim('"')).let { c -> if (c != 0) c else site.color }
            if (c != wish) { wish = c; paint(); name() }
        }
    }

    // ---- moving around ----

    /** A page that opens from another in a window of its own. */
    fun add(from: Tab) = Tab(Kind.NORMAL, "about:blank", "").also { it.site = this; it.parent = from; pages.add(it) }

    fun close(t: Tab) {
        if (pages.size < 2) return home()
        pages.remove(t)
        tabs.kill(t)
        attach()
    }

    /** Back to the last page of the site itself. */
    private fun home() {
        while (pages.size > 1) close(pages.last())
        val t = shown ?: return
        t.trouble = null
        val list = t.web?.copyBackForwardList()
        val last = list?.let { l -> (l.currentIndex downTo 0).firstOrNull { site.has(l.getItemAtIndex(it).url) } }
        when {
            last == null -> tabs.go(t, site.url)
            last != list.currentIndex -> t.web!!.goBackOrForward(last - list.currentIndex)
        }
        refresh()
    }

    override fun giveUp(t: Tab) { if (t.web?.canGoBack() == true) t.web!!.goBack() else if (pages.size > 1) close(t) else finish() }
    override fun showDownloads() = startActivity(Intent(this, MainActivity::class.java).setAction(MainActivity.DOWNLOADS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))

    override fun reload(t: Tab) {
        t.trouble = null
        val w = t.web
        if (w == null || w.url.isNullOrEmpty() || w.url != t.url) { tabs.go(t, t.url); attach() } else w.reload()
        t.progress = 5
        refresh()
    }

    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        val t = shown
        when {
            full != null -> fullScreen(null, null)
            panels.isNotEmpty() -> closePanel()
            t?.web?.canGoBack() == true -> { t.trouble = null; t.web!!.goBack() }
            pages.size > 1 -> close(pages.last())
            else -> moveTaskToBack(true)
        }
    }

    private fun menu() {
        val t = shown ?: return
        sheet(null) {
            item(Icons.OPEN_IN, "Open in Blinkr") { browse(t.url) }
            item(Icons.RELOAD, "Reload") { reload(t) }
            item(Icons.TABS, "Copy address") { copy(t.url) }
            item(Icons.SHARE, "Share") { share(t.url, t.title) }
        }
    }

    // ---- pull down to reload ----

    private var mayPull = false
    private var fromX = 0f
    private var fromY = 0f
    private var far = 0f
    private var turner: ImageView? = null
    private val need get() = dp(150)

    /** The page says so when nothing under the finger can still be scrolled up. */
    fun canPull(yes: Boolean) {
        mayPull = yes
        if (!yes) endPull()
    }

    /** Only watches. The page keeps every touch. */
    private fun pulled(e: MotionEvent): Boolean {
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> { mayPull = false; far = 0f; fromX = e.x; fromY = e.y }
            MotionEvent.ACTION_POINTER_DOWN -> canPull(false)
            MotionEvent.ACTION_MOVE -> if (mayPull && full == null && panels.isEmpty()) {
                val slop = ViewConfiguration.get(this).scaledTouchSlop
                if (far == 0f && (e.y < fromY - slop || Math.abs(e.x - fromX) > maxOf(slop.toFloat(), e.y - fromY))) return false.also { mayPull = false }
                far = e.y - fromY - slop
                if (far > 0) showPull()
            }
            MotionEvent.ACTION_UP -> if (mayPull && far >= need) { mayPull = false; turner?.animate()?.rotationBy(36000f)?.setDuration(40_000)?.start(); shown?.let { reload(it) } } else endPull()
            MotionEvent.ACTION_CANCEL -> endPull()
        }
        return false
    }

    private fun showPull() {
        val v = turner ?: ImageView(this).apply {
            setImageDrawable(Icon(Icons.RELOAD, look.accent, dp(24)))
            scaleType = ImageView.ScaleType.CENTER
            background = shape(look.page, dp(20).toFloat(), look.line, dp(1))
            elevation = dp(4).toFloat()
            turner = this
            root.addView(this, FrameLayout.LayoutParams(dp(40), dp(40), Gravity.TOP or Gravity.CENTER_HORIZONTAL))
        }
        val part = minOf(far / need, 1f)
        v.translationY = edges.top - dp(40) + part * dp(96)
        v.rotation = part * 270
        v.alpha = if (part < 1) 0.55f else 1f
    }

    private fun endPull() {
        val v = turner ?: return
        if (mayPull && far > 0 && far < need && shown?.progress == 100) return // the finger is still down
        turner = null
        v.animate().cancel()
        root.removeView(v)
    }

    private companion object {
        /** Pages of windows that Android is building again. */
        val kept = HashMap<String, Bundle>()
    }
}
