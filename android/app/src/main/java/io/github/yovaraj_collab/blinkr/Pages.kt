package io.github.yovaraj_collab.blinkr

import android.annotation.SuppressLint
import android.app.AlertDialog
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Typeface
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.text.InputType
import android.text.format.DateFormat
import android.text.format.DateUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import android.widget.BaseAdapter
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.GridView
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.ScrollView
import android.widget.Switch
import java.io.File
import java.util.Calendar
import java.util.Date
import java.util.concurrent.Executors
import kotlin.math.PI
import kotlin.math.sin

// ---- wallpapers ----

/** Paints wallpapers away from the main thread and keeps the last ones, so each is calculated once. */
object Walls {
    private val worker = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())
    private val kept = LinkedHashMap<String, Bitmap>()

    fun get(a: MainActivity, n: Int, w: Int, h: Int, then: (Bitmap) -> Unit) {
        // Only Ink follows the theme colour.
        val accent = if (WALLS[n] == "Ink") a.look.accent and 0xffffff else 0
        val key = "$n-$w-$h-$accent-${BuildConfig.VERSION_CODE}"
        kept[key]?.let { return then(it) }
        val dir = File(a.cacheDir, "walls")
        worker.execute {
            val file = File(dir, "$key.webp")
            val old = BitmapFactory.decodeFile(file.path)
            val b = old ?: Bitmap.createBitmap(Core.paint(n, w, h, accent), w, h, Bitmap.Config.ARGB_8888)
            main.post {
                if (kept.size > 12) kept.remove(kept.keys.first())
                kept[key] = b
                then(b)
            }
            if (old == null) runCatching {
                dir.mkdirs()
                // Pictures for another size of the window are not needed for long.
                dir.listFiles()?.sortedBy { it.lastModified() }?.dropLast(20)?.forEach { it.delete() }
                // Written beside it and then swapped in, so that an app that is ended meanwhile leaves no half file.
                val tmp = File(dir, "$key.tmp")
                @Suppress("DEPRECATION")
                if (tmp.outputStream().use { b.compress(Bitmap.CompressFormat.WEBP, 95, it) }) tmp.renameTo(file)
            }
        }
    }
}

/** A wallpaper that fills its place. Tide is drawn here: three swells, and a sun or moon that crosses the sky with the hour. */
@SuppressLint("ViewConstructor")
class WallView(private val a: MainActivity, private val n: Int, private val round: Int = 0) : View(a) {
    private var picture: Bitmap? = null
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
    private val path = Path()

    init {
        if (round > 0) {
            background = shape(a.look.page, dp(round).toFloat())
            clipToOutline = true
        }
    }

    override fun onSizeChanged(w: Int, h: Int, ow: Int, oh: Int) {
        if (painted(n) && w > 0 && h > 0) Walls.get(a, n, w, h) {
            if (width == w && height == h) {
                picture = it
                invalidate()
            }
        }
    }

    override fun onDraw(c: Canvas) {
        val l = a.look
        c.drawColor(if (painted(n)) 0xff151f24.toInt() else l.page)
        picture?.let { c.drawBitmap(it, 0f, 0f, paint) }
        if (n != TIDE) return
        val (w, h) = width.toFloat() to height.toFloat()
        val size = minOf(h / 700f, resources.displayMetrics.density)
        val now = Calendar.getInstance()
        val hour = now.get(Calendar.HOUR_OF_DAY) + now.get(Calendar.MINUTE) / 60f
        val day = hour >= 6 && hour < 18
        val part = (hour - (if (day) 6f else 18f)).mod(24f) / 12f
        val (x, y) = w * (0.08f + 0.84f * part) to h * (0.80f - 0.62f * sin(part * PI.toFloat()))
        val rad = (if (day) 38f else 30f) * size
        val glow = mix(l.page, l.accent, if (l.dark) 0.16f else 0.22f)
        paint.color = glow and 0xffffff or (90 shl 24)
        c.drawCircle(x, y, rad * 1.7f, paint)
        paint.color = glow
        c.drawCircle(x, y, rad, paint)
        if (!day) {
            paint.color = mix(l.page, glow, 0.35f)
            c.drawCircle(x + rad * 0.45f, y - rad * 0.25f, rad * 0.85f, paint)
        }
        val swells = listOf(floatArrayOf(0.80f, 11f, 520f, 0.07f), floatArrayOf(0.86f, 9f, 390f, 0.13f), floatArrayOf(0.92f, 7f, 300f, 0.20f))
        swells.forEachIndexed { i, (level, amp, wave, tone) ->
            path.reset()
            path.moveTo(0f, h)
            var at = 0f
            while (at < w + 8) {
                path.lineTo(at, h * level + amp * size * sin(at / (wave * size) * 2 * PI.toFloat() + i * 1.9f))
                at += 6f
            }
            path.lineTo(at, h)
            path.close()
            paint.color = mix(l.page, l.accent, tone)
            c.drawPath(path, paint)
        }
    }
}

// ---- Blinkr's own page ----

@SuppressLint("ViewConstructor")
class HomeView(private val a: MainActivity, private val t: Tab) : FrameLayout(a) {
    private val look = a.look
    private val picture = painted(a.store.wall)
    private val ink = if (picture) Color.WHITE else look.text
    private val soft = if (picture) 0xffe8edf0.toInt() else look.dim
    private val clock = words("", 64f, ink).apply { typeface = Typeface.create("sans-serif-light", Typeface.NORMAL); includeFontPadding = false }
    private val line = words("", 15f, soft, 2)
    private val tiles = a.column()
    private var wide = 0

    init {
        addView(WallView(a, a.store.wall), FILL, FILL)
        val box = a.row(ImageView(a).apply { setImageDrawable(Icon(Icons.SEARCH, look.dim, dp(20))) }.at(20, 20, left = 16, right = 12), a.label("Search or type an address", 16f, look.dim))
        box.pressable(look, look.field, 16, look.line, dp(1))
        box.setOnClickListener { a.search() }
        val body = a.column(clock.at(FILL, WRAP), line.at(FILL, WRAP, top = 6), box.at(FILL, 54, top = 26), tiles.at(FILL, WRAP, top = 22)).apply { pad(20, 0) }
        body.setPadding(dp(20), dp(56), dp(20), dp(72))
        addView(ScrollView(a).apply { addView(body); isVerticalScrollBarEnabled = false }, FILL, FILL)
        addView(chip(Icons.TIMER, "Blink tab") { a.addHidden(Kind.BLINK) }, LayoutParams(WRAP, WRAP, Gravity.BOTTOM or Gravity.START).apply { setMargins(dp(14), 0, 0, dp(14)) })
        addView(chip(Icons.PICTURE, "Wallpaper") { a.settings("Appearance") }, LayoutParams(WRAP, WRAP, Gravity.BOTTOM or Gravity.END).apply { setMargins(0, 0, dp(14), dp(14)) })
        minute()
    }

    private fun words(s: String, size: Float, color: Int, lines: Int = 1) = a.label(s, size, color, lines = lines).apply {
        gravity = Gravity.CENTER
        if (picture) setShadowLayer(6f, 0f, 2f, 0xcc0c1116.toInt())
    }

    private fun chip(icon: String, text: String, click: () -> Unit) = a.row(ImageView(a).apply { setImageDrawable(Icon(icon, look.accent, dp(18))) }.at(18, 18, right = 8), a.label(text, 14f, look.text)).apply {
        pad(14, 11)
        pressable(look, look.field, 22)
        setOnClickListener { click() }
    }

    fun minute() {
        val now = Calendar.getInstance()
        clock.text = DateFormat.format(if (DateFormat.is24HourFormat(a)) "HH:mm" else "h:mm", now)
        line.text = when (t.kind) {
            Kind.PRIVATE -> "Private tab: history and cookies are forgotten when you close it"
            Kind.BLINK -> "Blink tab: keeps no history and closes itself in ${((t.ends - now.timeInMillis) / 60_000 + 1).coerceAtLeast(1)} min"
            else -> {
                val hello = when (now.get(Calendar.HOUR_OF_DAY)) { in 5..11 -> "Good morning"; in 12..17 -> "Good afternoon"; else -> "Good evening" }
                val who = a.store.name.let { if (it.isEmpty()) "" else ", $it" }
                "$hello$who \u00b7 ${DateFormat.format("EEEE, d MMMM", now)}"
            }
        }
    }

    override fun onSizeChanged(w: Int, h: Int, ow: Int, oh: Int) {
        super.onSizeChanged(w, h, ow, oh)
        if (w != wide) post { measured() }
    }

    /** Bookmarks as tiles, as many beside each other as there is room for. */
    fun measured() {
        wide = width
        tiles.removeAllViews()
        val per = ((width - dp(40)) / dp(84)).coerceIn(3, 8)
        a.store.marks.take(per * 3).chunked(per).forEach { some ->
            val r = LinearLayout(a)
            for (m in some) {
                val icon = a.tabs.iconFor(hostOf(m.url))
                val face = if (icon != null) ImageView(a).apply { setImageBitmap(Sites.tile(icon, dp(54))); clipToOutline = true }
                else a.label(hostOf(m.url).take(1).uppercase(), 21f, look.accent, true).apply { gravity = Gravity.CENTER }
                face.background = shape(look.field, dp(16).toFloat())
                val c = a.column(face.at(54, 54), words(m.title, 12f, soft).at(FILL, WRAP, top = 6)).apply { gravity = Gravity.CENTER_HORIZONTAL; pad(4, 7) }
                c.pressable(look, Color.TRANSPARENT, 14)
                c.setOnClickListener { a.open(m.url) }
                c.setOnLongClickListener { a.markSheet(m); true }
                r.addView(c.at(0, WRAP, 1f))
            }
            repeat(per - some.size) { r.addView(View(a).at(0, 1, 1f)) }
            tiles.addView(r, FILL, WRAP)
        }
    }
}

// ---- pages over the tab ----

private fun MainActivity.page(name: String, title: String, body: View, action: View? = null, remake: (() -> Unit)? = null) {
    val head = row(iconButton(look, Icons.BACK, "Back") { closePanel() }.at(48, 48), label(title, 20f, look.text, true).at(0, WRAP, 1f, left = 4))
    action?.let { head.addView(it) }
    head.pad(4, 4)
    val wide = object : FrameLayout(this) {
        override fun onMeasure(w: Int, h: Int) {
            // Long lines are hard to read on a tablet.
            (getChildAt(0).layoutParams as LayoutParams).width = minOf(MeasureSpec.getSize(w), dp(720))
            super.onMeasure(w, h)
        }
    }
    wide.addView(body, FrameLayout.LayoutParams(FILL, FILL, Gravity.CENTER_HORIZONTAL))
    push(name, column(head.at(FILL, WRAP), wide.at(FILL, 0, 1f)).apply { setBackgroundColor(look.page) }, remake)
}

private fun MainActivity.nothing(icon: String, text: String) = column(
    ImageView(this).apply { setImageDrawable(Icon(icon, look.dim, dp(48))) }.at(48, 48),
    label(text, 15f, look.dim, lines = 0).apply { gravity = Gravity.CENTER }.at(WRAP, WRAP, top = 14),
).apply { gravity = Gravity.CENTER; pad(36, 60) }

private class Rows<T>(val all: List<T>, val make: (T) -> View) : BaseAdapter() {
    override fun getCount() = all.size
    override fun getItem(i: Int) = all[i]
    override fun getItemId(i: Int) = i.toLong()
    override fun getView(i: Int, old: View?, parent: ViewGroup) = make(all[i])
}

private fun <T> MainActivity.list(all: List<T>, make: (T) -> View) = ListView(this).apply {
    divider = null
    selector = android.graphics.drawable.ColorDrawable(Color.TRANSPARENT)
    itemsCanFocus = true
    pad(8, 0)
    adapter = Rows(all, make)
}

fun MainActivity.bookmarks() {
    val all = store.marks.toList()
    page("bookmarks", "Bookmarks", if (all.isEmpty()) nothing(Icons.MARK, "No bookmarks yet. Open a site, then choose Bookmark in the menu.") else list(all) { m ->
        entry(m.title, m.url, tabs.iconFor(hostOf(m.url)), Icons.STAR, iconButton(look, Icons.GEAR, "Change", look.dim) { markSheet(m) }.at(44, 44)) { open(m.url) }
    }, remake = { bookmarks() })
}

fun MainActivity.markSheet(m: Mark) = sheet(m.title) {
    item(Icons.PLUS, "Open in a new tab") { closePanels(); tabs.add(m.url) }
    item(Icons.TIMER, "Open in a Blink tab") { closePanels(); if (tabs.canHide) tabs.add(m.url, Kind.BLINK) else addHidden(Kind.BLINK) }
    item(Icons.UP, "Move up") { swap(m, -1) }
    item(Icons.DOWN, "Move down") { swap(m, 1) }
    item(Icons.BOOK, "Change the name") {
        val field = EditText(this@markSheet).apply { setText(m.title); isSingleLine = true }
        AlertDialog.Builder(this@markSheet).setTitle("Name").setView(FrameLayout(this@markSheet).apply { pad(22, 8); addView(field) }).setPositiveButton("Save") { _, _ ->
            val i = store.marks.indexOf(m)
            if (i >= 0 && field.text.isNotBlank()) { store.marks[i] = Mark(m.url, field.text.toString()); store.saveMarks(); marksChanged() }
        }.setNegativeButton("Cancel", null).show()
    }
    item(Icons.CLOSE, "Remove") { store.marks.remove(m); store.saveMarks(); marksChanged() }
}

private fun MainActivity.swap(m: Mark, by: Int) {
    val i = store.marks.indexOf(m)
    if (i < 0 || i + by !in store.marks.indices) return
    store.marks.removeAt(i)
    store.marks.add(i + by, m)
    store.saveMarks()
    marksChanged()
}

private fun MainActivity.marksChanged() {
    remake("bookmarks")
    if (tabs.current?.home == true) attach()
}

fun MainActivity.history() {
    val all = store.history.asReversed().toList()
    val clear = if (all.isEmpty()) null else pill(look, "Clear") { clearHistory { history() } }
    page("history", "History", if (all.isEmpty()) nothing(Icons.CLOCK, "Pages you visit appear here. Private and Blink tabs leave no trace.") else list(all) { v ->
        val at = if (DateUtils.isToday(v.time)) DateFormat.getTimeFormat(this).format(Date(v.time)) else DateUtils.formatDateTime(this, v.time, DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_ABBREV_MONTH)
        entry(v.title.ifBlank { hostOf(v.url) }, "$at \u00b7 ${hostOf(v.url)}", tabs.iconFor(hostOf(v.url)), Icons.GLOBE) { open(v.url) }
    }, clear)
}

private fun MainActivity.clearHistory(then: () -> Unit) {
    AlertDialog.Builder(this).setTitle("Clear the history?").setMessage("${store.history.size} pages will be forgotten. Bookmarks stay.").setPositiveButton("Clear") { _, _ ->
        store.history.clear()
        store.saveHistory()
        tabs.forgetIcons()
        tabs.all.forEach { it.web?.clearHistory() }
        then()
    }.setNegativeButton("Cancel", null).show()
}

fun MainActivity.downloads() {
    val body = column().apply { pad(8, 4) }
    for (j in app.downloads.jobs.toList().asReversed()) {
        val f = j.fetch
        val done = f?.done?.get() ?: 0
        val note = j.error ?: when {
            f == null || f.total <= 0 -> if (done > 0) Downloads.size(done) else "Starting"
            else -> "${Downloads.size(done)} of ${Downloads.size(f.total)}, ${Downloads.size(j.speed)}/s" + if (f.lanes > 1) ", ${f.lanes} connections" else ""
        }
        val r = entry(j.name, note, null, if (j.error != null) Icons.INFO else Icons.DOWNLOAD, iconButton(look, Icons.CLOSE, if (j.error != null) "Remove" else "Cancel", look.dim) { app.downloads.cancel(j) }.at(44, 44)) {}
        body.addView(r)
        if (j.error == null && f != null && f.total > 0) body.addView(android.widget.ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply {
            max = 1000
            progress = (done * 1000 / f.total).toInt()
            progressTintList = android.content.res.ColorStateList.valueOf(look.accent)
        }.at(FILL, 6, left = 54, right = 16, bottom = 8))
    }
    for (g in store.got.asReversed().take(200)) {
        body.addView(entry(g.name, "${Downloads.size(g.bytes)} \u00b7 ${DateUtils.getRelativeTimeSpanString(g.time)}", null, Icons.CHECK, iconButton(look, Icons.CLOSE, "Remove", look.dim) {
            AlertDialog.Builder(this).setTitle(g.name).setMessage("Take it off this list, or delete the file as well?")
                .setPositiveButton("Off the list") { _, _ -> drop(g, false) }.setNegativeButton("Delete the file") { _, _ -> drop(g, true) }.setNeutralButton("Cancel", null).show()
        }.at(44, 44)) { view(g) })
    }
    page("downloads", "Downloads", if (body.childCount == 0) nothing(Icons.DOWNLOAD, "Files you download are kept in Android's Downloads folder and listed here.") else ScrollView(this).apply { addView(body) }, remake = { downloads() })
}

private fun MainActivity.drop(g: Got, file: Boolean) {
    if (file) runCatching { contentResolver.delete(Uri.parse(g.uri), null, null) }
    store.got.remove(g)
    store.saveGot()
    remake("downloads")
}

/** All open tabs, with a small picture of each. */
fun MainActivity.grid() {
    tabs.current?.let { tabs.shoot(it) }
    val all = tabs.all.toList()
    val cards = GridView(this).apply {
        numColumns = GridView.AUTO_FIT
        columnWidth = dp(160)
        horizontalSpacing = dp(10)
        verticalSpacing = dp(10)
        stretchMode = GridView.STRETCH_COLUMN_WIDTH
        pad(12, 6)
        clipToPadding = false
        selector = android.graphics.drawable.ColorDrawable(Color.TRANSPARENT)
        adapter = Rows(all) { t -> tabCard(t) }
        setSelection(all.indexOf(tabs.current).coerceAtLeast(0))
    }
    val add = row(
        pill(look, "New tab", true) { closePanels(); tabs.add("") }.at(0, 48, 1f, right = 8),
        pill(look, "Blink tab") { addHidden(Kind.BLINK) }.at(0, 48, 1f, right = 8),
        pill(look, "Private") { addHidden(Kind.PRIVATE) }.at(0, 48, 1f),
    ).apply { pad(12, 8) }
    val more = iconButton(look, Icons.MENU, "More") {
        sheet("${all.size} tabs") {
            item(Icons.MOON, "Put the other tabs to sleep", "Frees memory. They load again when you open them") { tabs.sleepOthers(); toast("Other tabs are asleep") }
            if (tabs.all.any { it.hidden }) item(Icons.TIMER, "Close all private tabs") { tabs.all.filter { it.hidden }.forEach { tabs.close(it) }; grid() }
            item(Icons.CLOSE, "Close all tabs") { closePanels(); val old = tabs.all.toList(); tabs.add(""); old.forEach { tabs.close(it) } }
        }
    }.at(48, 48)
    page("grid", if (all.size == 1) "1 tab" else "${all.size} tabs", column(cards.at(FILL, 0, 1f), add.at(FILL, WRAP)), more, remake = { grid() })
}

private fun MainActivity.tabCard(t: Tab): View {
    val own = Look(look.dark, t.hidden, store.accent)
    val name = t.title.ifBlank { if (t.home) "Blinkr" else hostOf(t.url).ifEmpty { "New tab" } }
    val icon = ImageView(this).apply {
        val b = t.icon ?: tabs.iconFor(hostOf(t.url))
        if (b != null && !t.home && t.ends == 0L) setImageBitmap(b) else setImageDrawable(Icon(if (t.ends > 0) Icons.TIMER else if (t.hidden) Icons.MOON else if (t.home) Icons.HOME else Icons.GLOBE, own.accent, dp(18)))
        scaleType = ImageView.ScaleType.FIT_CENTER
    }
    val shut = iconButton(own, Icons.CLOSE, "Close $name", own.dim) { tabs.close(t); grid() }
    val head = row(icon.at(18, 18, left = 10, right = 8), label(name, 13f, own.text, true).at(0, WRAP, 1f), shut.at(40, 40))
    val face: View = when {
        t.home -> WallView(this, store.wall)
        t.thumb != null -> ImageView(this).apply { setImageBitmap(t.thumb); scaleType = ImageView.ScaleType.MATRIX; addOnLayoutChangeListener { v, l, _, r, _, _, _, _, _ ->
            val k = (r - l) / 360f
            (v as ImageView).imageMatrix = android.graphics.Matrix().apply { setScale(k, k) }
        } }
        else -> label(hostOf(t.url), 13f, own.dim).apply { gravity = Gravity.CENTER }
    }
    val c = column(head.at(FILL, WRAP), face.at(FILL, 0, 1f))
    c.layoutParams = android.widget.AbsListView.LayoutParams(FILL, dp(210))
    c.background = shape(own.field, dp(16).toFloat(), if (t === tabs.current) own.accent else own.line, dp(if (t === tabs.current) 2 else 1))
    c.clipToOutline = true
    val rim = dp(2)
    c.setPadding(rim, rim, rim, rim)
    c.contentDescription = name
    c.setOnClickListener { closePanels(); tabs.show(t) }
    return c
}

// ---- settings ----

/** The rows of the settings, made with these small words. The tour uses the same rows. */
class Rack(val a: MainActivity, val into: LinearLayout, val again: () -> Unit) {
    val look get() = a.look

    private fun words(title: String, note: String?) = a.column(a.label(title, 16f, look.text, lines = 2)).apply { note?.let { addView(a.label(it, 13f, look.dim, lines = 4).at(WRAP, WRAP, top = 2)) } }

    fun put(title: String, note: String?, end: View? = null, below: View? = null) {
        val top = a.row(words(title, note).at(0, WRAP, 1f, right = 12))
        end?.let { top.addView(it) }
        val c = a.column(top.at(FILL, WRAP))
        below?.let { c.addView(it.at(FILL, WRAP, top = 10)) }
        c.pad(16, 13)
        c.background = shape(look.field, a.dp(14).toFloat())
        into.addView(c.at(FILL, WRAP, bottom = 8))
    }

    fun head(text: String) = into.addView(a.label(text, 14f, look.accent, true).apply { tag = text }.at(WRAP, WRAP, left = 6, top = 14, bottom = 8))

    fun switch(title: String, note: String?, on: Boolean, change: (Boolean) -> Unit) {
        @SuppressLint("UseSwitchCompatOrMaterialCode")
        val s = Switch(a).apply {
            isChecked = on
            contentDescription = title
            thumbTintList = android.content.res.ColorStateList(arrayOf(intArrayOf(android.R.attr.state_checked), intArrayOf()), intArrayOf(look.accent, look.dim))
            trackTintList = android.content.res.ColorStateList(arrayOf(intArrayOf(android.R.attr.state_checked), intArrayOf()), intArrayOf(look.accent and 0xffffff or (0x66 shl 24), look.dim and 0xffffff or (0x44 shl 24)))
            setOnCheckedChangeListener { _, v -> change(v); again() }
        }
        put(title, note, s)
    }

    fun button(title: String, note: String?, text: String, click: () -> Unit) = put(title, note, a.pill(look, text) { click() })

    fun <T> pick(title: String, note: String?, all: List<Pair<T, String>>, now: T, change: (T) -> Unit) = put(title, note, below = Flow(a, all.map { (v, name) ->
        a.label(name, 14f, if (v == now) look.onAccent else look.text, v == now).apply {
            gravity = Gravity.CENTER
            minHeight = dp(40)
            pad(14, 8)
            pressable(look, if (v == now) look.accent else look.page, 11)
            isSelected = v == now
            setOnClickListener { change(v); again() }
        }
    }))

    fun field(title: String, note: String?, now: String, hint: String, address: Boolean, change: (String) -> String?) {
        val f = EditText(a).apply {
            setText(now)
            this.hint = hint
            setHintTextColor(look.dim)
            setTextColor(look.text)
            textSize = 15f
            isSingleLine = true
            inputType = InputType.TYPE_CLASS_TEXT or if (address) InputType.TYPE_TEXT_VARIATION_URI else InputType.TYPE_TEXT_FLAG_CAP_WORDS
            imeOptions = EditorInfo.IME_ACTION_DONE
            background = shape(look.page, dp(11).toFloat(), look.line, dp(1))
            pad(14, 11)
        }
        fun done() { if (f.text.toString() != now) { val bad = change(f.text.toString().trim()); if (bad != null) f.error = bad } }
        f.setOnEditorActionListener { _, _, _ -> a.hideKeys(f); f.clearFocus(); true }
        f.setOnFocusChangeListener { _, has -> if (!has) done() }
        put(title, note, below = f)
    }
}

/** Puts views beside each other and goes on in the next line when there is no more room. */
@SuppressLint("ViewConstructor")
class Flow(a: MainActivity, views: List<View>, private val gap: Int = 8) : ViewGroup(a) {
    init { views.forEach { addView(it) } }

    private fun lay(w: Int, put: Boolean): Int {
        val g = dp(gap)
        var (x, y, high) = Triple(0, 0, 0)
        for (i in 0 until childCount) {
            val v = getChildAt(i)
            if (x > 0 && x + v.measuredWidth > w) { x = 0; y += high + g; high = 0 }
            if (put) v.layout(x, y, x + v.measuredWidth, y + v.measuredHeight)
            x += v.measuredWidth + g
            high = maxOf(high, v.measuredHeight)
        }
        return y + high
    }

    override fun onMeasure(w: Int, h: Int) {
        val wide = MeasureSpec.getSize(w)
        for (i in 0 until childCount) {
            val v = getChildAt(i)
            val p = v.layoutParams
            v.measure(if (p.width > 0) MeasureSpec.makeMeasureSpec(p.width, MeasureSpec.EXACTLY) else MeasureSpec.makeMeasureSpec(wide, MeasureSpec.AT_MOST),
                if (p.height > 0) MeasureSpec.makeMeasureSpec(p.height, MeasureSpec.EXACTLY) else MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED))
        }
        setMeasuredDimension(wide, lay(wide, false))
    }

    override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) { lay(r - l, true) }
}

/** The DNS services, two beside each other. */
fun Shell.servers(then: () -> Unit): View {
    val body = column()
    if (!app.dnsWorks) body.addView(label("The web engine on this phone is too old for this choice. Update Android System WebView (or Chrome) in the Play Store.", 14f, look.warn, lines = 0).apply { pad(8, 8) })
    for (two in DNS.chunked(2)) {
        val r = LinearLayout(this)
        for (s in two) {
            val on = s.name == store.dnsName
            val c = column(row(label(s.name, 14f, look.text, true).at(0, WRAP, 1f), ImageView(this).apply { if (on) setImageDrawable(Icon(Icons.CHECK, look.accent, dp(18))) }.at(18, 18)), label(s.gist, 12f, look.dim, lines = 2))
            c.pad(12, 10)
            c.minimumHeight = dp(62)
            c.pressable(look, look.field, 12, if (on) look.accent else look.line, dp(if (on) 2 else 1))
            c.contentDescription = "${s.name}. ${s.gist}" + if (on) ". In use" else ""
            c.setOnClickListener {
                if (s === DNS.last()) askOwnDns(then) else { useDns(s.name); then() }
            }
            r.addView(c.at(0, FILL, 1f, left = 4, right = 4, bottom = 8))
        }
        body.addView(r, FILL, WRAP)
    }
    return body
}

private fun Shell.askOwnDns(then: () -> Unit) {
    val field = EditText(this).apply { setText(store.dnsOwn); hint = "https://dns.example/dns-query"; isSingleLine = true; inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI }
    AlertDialog.Builder(this).setTitle("Your DNS server").setMessage("A DNS-over-HTTPS address.").setView(FrameLayout(this).apply { pad(22, 4); addView(field) })
        .setPositiveButton("Use it") { _, _ ->
            val at = Core.dohAddress(field.text.toString())
            if (at.isEmpty()) toast("That is not a DNS-over-HTTPS address") else { useDns(DNS.last().name, at); then() }
        }.setNegativeButton("Cancel", null).show()
}

private fun Rack.wallpaper() {
    val s = a.store
    val all = WALLS.indices.map { n ->
        val on = n == s.wall
        a.column(FrameLayout(a).apply {
            addView(WallView(a, n, 12), FrameLayout.LayoutParams(FILL, FILL).apply { setMargins(dp(4), dp(4), dp(4), dp(4)) })
            background = shape(Color.TRANSPARENT, dp(15).toFloat(), if (on) look.accent else Color.TRANSPARENT, dp(2))
        }.at(FILL, 132), a.label(WALLS[n], 12f, if (on) look.text else look.dim, on).apply { gravity = Gravity.CENTER }.at(FILL, WRAP, top = 2)).apply {
            layoutParams = ViewGroup.LayoutParams(dp(84), WRAP)
            contentDescription = WALLS[n]
            setOnClickListener { s.wall = n; if (a.tabs.current?.home == true) a.attach(); again() }
        }
    }
    put("Wallpaper", "${WALLS[s.wall]}. Shown on Blinkr's page", below = android.widget.HorizontalScrollView(a).apply {
        isHorizontalScrollBarEnabled = false
        addView(a.row(*all.map { it }.toTypedArray()))
        tag = "walls"
    })
}

private fun Rack.theme() {
    val s = a.store
    put("Theme", ACCENTS[s.accent].first, below = Flow(a, ACCENTS.indices.map { n ->
        View(a).apply {
            layoutParams = ViewGroup.LayoutParams(dp(44), dp(44))
            val c = Look(look.dark, false, n).accent
            background = android.graphics.drawable.LayerDrawable(arrayOf(shape(Color.TRANSPARENT, dp(22).toFloat(), if (n == s.accent) look.text else Color.TRANSPARENT, dp(2)), android.graphics.drawable.InsetDrawable(shape(c, dp(18).toFloat()), dp(5))))
            contentDescription = ACCENTS[n].first
            setOnClickListener { s.accent = n; a.repaint() }
        }
    }))
}

private fun Rack.mode() = pick("Color mode", "Automatic follows Android", listOf(0 to "Automatic", 1 to "Dark", 2 to "Light"), a.store.mode) { if (it != a.store.mode) { a.store.mode = it; a.recreate() } }

private fun Rack.homePage() {
    val s = a.store
    pick("Home button opens", "Also used at start when there are no tabs to reopen", listOf(false to "Blinkr page", true to "A website"), s.homeSite) { s.homeSite = it }
    if (s.homeSite) field("Your home website", null, s.homeUrl, "Type an address", true) { s.homeUrl = if (it.isEmpty()) "" else Core.resolve(it, s.engine); null }
}

private fun Rack.playing() = switch("Play in the background", if (a.tabs.canPlay) "Music and the sound of videos go on when you leave Blinkr or turn the screen off. Works with Android Auto too" else "Needs a newer web engine. Update Android System WebView in the Play Store", a.store.back) {
    a.store.back = it
    a.app.player.settingChanged()
}

private fun Rack.engine() = pick("Search with", "When you type something that is not an address", ENGINES.indices.map { it to ENGINES[it] }, a.store.engine) { a.store.engine = it }
private fun Rack.name() = field("What should we call you?", "Shown with the greeting. It stays on this phone", a.store.name, "Your name", false) { a.store.name = it; if (a.tabs.current?.home == true) a.attach(); null }

fun MainActivity.settings(at: String? = null, y: Int = -1, x: Int = 0) {
    val body = column().apply { pad(12, 0) }
    val scroll = ScrollView(this).apply { addView(body); isFocusableInTouchMode = true; descendantFocusability = ViewGroup.FOCUS_BEFORE_DESCENDANTS }
    val again = { settings(null, scroll.scrollY, body.findViewWithTag<View>("walls")?.scrollX ?: 0) }
    val s = store
    Rack(this, body, again).apply {
        head("Appearance")
        wallpaper()
        theme()
        mode()
        pick("Text size on pages", null, listOf(85 to "Small", 100 to "Normal", 120 to "Large", 145 to "Larger"), s.textZoom) { s.textZoom = it; tabs.all.forEach { t -> t.web?.settings?.textZoom = it } }
        head("DNS")
        put("Look up site addresses with", "${s.dns.name}. For Blinkr only, and encrypted unless you choose System. Pages reload when you change it", below = servers(again))
        head("Privacy")
        switch("Block ads and trackers", if (tabs.total.get() == 1) "1 request blocked since start" else "${tabs.total.get()} requests blocked since start", s.block) { s.block = it; tabs.settingsChanged() }
        switch("Skip ads on some popular sites", if (tabs.oldEngine) "Needs a newer web engine. Update Android System WebView in the Play Store" else "Pages that are open change when you reload them", s.youtube) { s.youtube = it; tabs.settingsChanged() }
        if (app.filters.busy) put("Ad filter lists", app.filters.note()) else button("Ad filter lists", app.filters.note(), "Update now") { app.filters.refresh(true) }
        pick("Blink tabs close after", "Private tabs that close themselves", listOf(5, 10, 30, 60).map { it to if (it == 60) "1 hour" else "$it min" }, s.blinkMin) { s.blinkMin = it }
        button("History", if (s.history.size == 1) "1 page kept on this phone" else "${s.history.size} pages kept on this phone", "Clear") { clearHistory(again) }
        button("Cookies and site data", "You will be signed out of every site", "Clear") {
            AlertDialog.Builder(this@settings).setTitle("Clear cookies and site data?").setMessage("You will be signed out of every site.").setPositiveButton("Clear") { _, _ -> tabs.clearData { toast("Cleared"); tabs.current?.let { tabs.show(it) } } }.setNegativeButton("Cancel", null).show()
        }
        head("Home and tabs")
        homePage()
        switch("Reopen tabs at start", "A page loads only when you open its tab", s.restore) { s.restore = it }
        pick("Free the memory of idle tabs after", "Not while music plays. Text typed into forms is lost", listOf(5 to "5 min", 15 to "15 min", 60 to "1 hour", 0 to "Never"), s.sleepMin) { s.sleepMin = it }
        name()
        head("Music and videos")
        playing()
        head("General")
        engine()
        button("Default browser", if (isDefault) "Links in other apps open in Blinkr" else "Open links from other apps in Blinkr", if (isDefault) "Change" else "Make default") { makeDefault() }
        head("About")
        val web = runCatching { androidx.webkit.WebViewCompat.getCurrentWebViewPackage(this@settings) }.getOrNull()
        put("Blinkr ${BuildConfig.VERSION_NAME} for Android", "Web engine: Android System WebView ${web?.versionName ?: "not found"}")
        button("Made by Yova", "(c) 2026 Yova", "LinkedIn") { open("https://www.linkedin.com/in/yovaraj") }
        button("Open-source parts", "Brave's ad-block engine and others", "Show") {
            val text = assets.open("licenses.txt").bufferedReader().readText()
            AlertDialog.Builder(this@settings).setTitle("Open-source parts").setMessage(text).setPositiveButton("Close", null).show()
        }
        button("Welcome tour", "Look, DNS and first choices", "Play again") { closePanels(); tour() }
        into.addView(View(this@settings).at(1, 24))
    }
    page("settings", "Settings", scroll, remake = { if (currentFocus !is EditText) again() })
    if (y >= 0) scroll.post { scroll.scrollTo(0, y); body.findViewWithTag<View>("walls")?.scrollTo(x, 0) }
    else if (at != null) scroll.post { body.findViewWithTag<View>(at)?.let { scroll.scrollTo(0, it.top) } }
}

/** Four pages at the first start. Nothing is loaded from the web until it ends. */
fun MainActivity.tour(step: Int = tourStep, y: Int = 0) {
    tourStep = step
    val body = column()
    val scroll = ScrollView(this).apply { addView(body); isFocusableInTouchMode = true; descendantFocusability = ViewGroup.FOCUS_BEFORE_DESCENDANTS }
    val again = { tour(tourStep, scroll.scrollY) }
    val rack = Rack(this, body, again)
    val (title, note) = when (step) {
        0 -> { rack.wallpaper(); rack.theme(); rack.mode(); "Welcome to Blinkr" to "Pick a look. You can change all of this later in Settings" }
        1 -> { body.addView(servers(again), FILL, WRAP); "Choose your DNS" to "It turns site names into addresses. The shield button at the top changes it any time" }
        2 -> { rack.homePage(); rack.engine(); rack.switch("Skip ads on some popular sites", "And block ads and trackers elsewhere", store.youtube) { store.youtube = it; tabs.settingsChanged() }; "Make it yours" to "How the browser starts and searches" }
        else -> { rack.name(); rack.playing(); "Almost there" to "Two small things that are up to you" }
    }
    fun end() {
        store.toured = true
        tourStep = 0
        closePanels()
        app.filters.refresh(true)
        val t = tabs.current
        if (t != null && t.home && tabs.all.size == 1 && store.homeSite && store.homeUrl.isNotEmpty()) goHome() else attach()
        checkEngine()
        askDefault()
    }
    val dots = row(*Array(4) { i -> View(this).apply { background = shape(if (i == step) look.accent else look.dim, dp(4).toFloat()) }.at(if (i == step) 20 else 8, 8, left = 4, right = 4) })
    val logo = ImageView(this).apply { setImageResource(R.drawable.eye) }
    val card = column(
        row(logo.at(44, 44, right = 14), column(label(title, 21f, look.text, true), label(note, 14f, look.dim, lines = 3)).at(0, WRAP, 1f)).at(FILL, WRAP, bottom = 14),
        scroll.at(FILL, 0, 1f),
        row(pill(look, if (step == 0) "Skip the tour" else "Back") { if (step == 0) end() else tour(step - 1) }, FrameLayout(this).apply { addView(dots, FrameLayout.LayoutParams(WRAP, WRAP, Gravity.CENTER)) }.at(0, WRAP, 1f),
            pill(look, if (step == 3) "Start browsing" else "Continue", true) { currentFocus?.clearFocus(); if (step == 3) end() else tour(step + 1) }).at(FILL, WRAP, top = 10),
    ).apply { pad(18, 16) }
    val frame = object : FrameLayout(this) {
        override fun onMeasure(w: Int, h: Int) {
            (card.layoutParams as LayoutParams).width = minOf(MeasureSpec.getSize(w) - paddingLeft - paddingRight, dp(720))
            super.onMeasure(w, h)
        }
    }
    frame.setBackgroundColor(look.page)
    frame.addView(card, FrameLayout.LayoutParams(FILL, FILL, Gravity.CENTER_HORIZONTAL))
    push("tour", frame, remake = again)
    scroll.post { scroll.scrollTo(0, y) }
}

private var tourStep = 0
