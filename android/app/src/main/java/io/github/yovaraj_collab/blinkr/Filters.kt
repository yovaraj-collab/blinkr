package io.github.yovaraj_collab.blinkr

import android.os.Handler
import android.os.Looper
import okhttp3.OkHttpClient
import okhttp3.Request
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.util.concurrent.Executors

private const val FROM = "https://raw.githubusercontent.com/uBlockOrigin/uAssetsCDN/main/"
private const val EVERY = 6 * 3600_000L
private const val RETRY = 15 * 60_000L
/** While there are no lists at all. */
private const val SOON = 45_000L

/** File, and address below [FROM]. `LISTS` in core/src/ads.rs names the same files. */
private val LISTS = listOf(
    "ublock-ads.txt" to "filters/filters.min.txt",
    "ublock-quick-fixes.txt" to "filters/quick-fixes.txt",
    "ublock-unbreak.txt" to "filters/unbreak.min.txt",
    "ublock-privacy.txt" to "filters/privacy.min.txt",
    "easylist.txt" to "thirdparties/easylist.txt",
    "easyprivacy.txt" to "thirdparties/easyprivacy.txt",
)

/** Keeps the ad filter lists fresh. A list is downloaded only when it changed. */
class Filters(private val dir: File, private val store: Store, private val web: () -> OkHttpClient) {
    private val worker = Executors.newSingleThreadExecutor { Thread(it, "filters").apply { priority = Thread.MIN_PRIORITY + 1 } }
    private val main = Handler(Looper.getMainLooper())
    private var tried = 0L
    /** Counts up when other rules come into use, so tabs know that their scripts are old. */
    var version = 0
        private set
    var busy = false
        private set
    var failed = false
        private set
    var loaded = false
        private set
    var changed: () -> Unit = {}

    /** Use the lists from last time. */
    fun open() = worker.execute {
        val ok = store.listsApp == BuildConfig.VERSION_CODE && Core.open(dir.path)
        main.post { if (ok) inUse() else refresh(true) }
    }

    fun refresh(please: Boolean = false) {
        val now = System.currentTimeMillis()
        if (busy || !store.toured || !please && (loaded && now - store.listsChecked < EVERY || now - tried < if (loaded) RETRY else SOON)) return
        tried = now
        busy = true
        changed()
        worker.execute {
            val r = runCatching { update() }
            r.exceptionOrNull()?.let { android.util.Log.w("Blinkr", "Filter lists", it) }
            main.post {
                busy = false
                failed = r.getOrNull()?.complete != true
                if (!failed) store.listsChecked = System.currentTimeMillis()
                if (r.getOrNull()?.fresh == true) {
                    store.listsApp = BuildConfig.VERSION_CODE
                    inUse()
                } else changed()
            }
        }
    }

    private fun inUse() {
        loaded = true
        version++
        changed()
    }

    private class Result(val fresh: Boolean, val complete: Boolean)

    private fun update(): Result {
        dir.mkdirs()
        val tagFile = File(dir, "tags.json")
        val tags = runCatching { JSONObject(tagFile.readText()) }.getOrElse { JSONObject() }
        var stale = !loaded
        var complete = true
        for ((file, from) in LISTS) {
            val have = File(dir, file)
            try {
                val ask = Request.Builder().url(FROM + from).header("User-Agent", "filter-list-updater")
                if (have.exists() && tags.has(file)) ask.header("If-None-Match", tags.getString(file))
                web().newCall(ask.build()).execute().use { r ->
                    if (r.code == 304) return@use
                    val text = if (r.code == 200) r.body!!.string() else ""
                    // A sign-in page of a hotel network must not replace a list.
                    if (!Core.looksRight(text)) throw IOException("not a list")
                    val tmp = File(dir, "$file.tmp")
                    tmp.writeText(text)
                    if (!tmp.renameTo(have)) throw IOException("cannot write")
                    // Until the rules are prepared, the tag must not say that all is well.
                    tags.put(file, r.header("ETag") ?: "")
                    stale = true
                }
            } catch (e: IOException) {
                if (!have.exists()) throw e
                complete = false
            }
        }
        if (stale) {
            tagFile.delete()
            if (!Core.build(dir.path)) throw IOException("cannot prepare the lists")
            tagFile.writeText(tags.toString())
        }
        return Result(stale, complete)
    }

    fun note(): String {
        val min = (System.currentTimeMillis() - store.listsChecked) / 60_000
        return when {
            busy -> "Checking for new rules"
            !loaded && failed -> "Could not be downloaded. A small built-in list is used"
            !loaded -> "Not downloaded yet. A small built-in list is used"
            failed -> "The last check failed. The lists you have are still used"
            min < 1 -> "Up to date"
            min < 60 -> "Checked $min min ago"
            else -> "Checked ${min / 60} h ago"
        }
    }
}
