package io.github.yovaraj_collab.blinkr

import android.content.Context
import android.content.SharedPreferences
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.concurrent.Executors
import kotlin.properties.ReadWriteProperty
import kotlin.reflect.KProperty

/** Name and search address. The order is that of `ENGINES` in core/src/store.rs. */
val ENGINES = listOf("Google", "DuckDuckGo", "Bing", "Brave", "Startpage")

/** Name, what it is good for, and its DNS-over-HTTPS address. The first follows Android, the last is typed in. */
class Server(val name: String, val gist: String, val url: String)

val DNS = listOf(
    Server("System", "Follows Android", ""),
    Server("Cloudflare", "1.1.1.1, no filter", "https://cloudflare-dns.com/dns-query"),
    Server("Google", "8.8.8.8, no filter", "https://dns.google/dns-query"),
    Server("Quad9", "Blocks harmful sites", "https://dns.quad9.net/dns-query"),
    Server("OpenDNS", "Blocks phishing", "https://doh.opendns.com/dns-query"),
    Server("AdGuard", "Blocks ads and trackers", "https://dns.adguard-dns.com/dns-query"),
    Server("NextDNS", "Basic service", "https://chromium.dns.nextdns.io"),
    Server("Control D", "No filter", "https://freedns.controld.com/p0"),
    Server("CleanBrowsing", "Blocks harmful sites", "https://doh.cleanbrowsing.org/doh/security-filter/"),
    Server("AliDNS", "Alibaba, 223.5.5.5", "https://dns.alidns.com/dns-query"),
    Server("Yandex", "Basic mode, no filter", "https://common.dot.dns.yandex.net/dns-query"),
    Server("DNS.SB", "No filter", "https://doh.dns.sb/dns-query"),
    Server("Gcore", "95.85.95.85", "https://gcoredns.com/dns-query"),
    Server("Cloudflare Family", "Blocks adult sites", "https://family.cloudflare-dns.com/dns-query"),
    Server("CleanBrowsing Family", "Blocks adult sites", "https://doh.cleanbrowsing.org/doh/family-filter/"),
    Server("Custom", "Your own server", ""),
)
const val DNS_START = "AdGuard"
const val HOME_START = "https://www.google.com/"
const val HISTORY_MAX = 4000

data class Mark(val url: String, val title: String)
class Visit(val url: String, val title: String, val time: Long)
/** A finished download. `uri` is where Android keeps it. */
class Got(val uri: String, val name: String, val mime: String, val bytes: Long, val time: Long)

/** Everything that is kept: settings, bookmarks, history, finished downloads and open tabs. Used on the main thread. */
class Store(context: Context) {
    private val prefs: SharedPreferences = context.getSharedPreferences("settings", Context.MODE_PRIVATE)
    private val dir: File = context.filesDir
    private val disk = Executors.newSingleThreadExecutor()

    var engine by pref(0)
    var block by pref(true)
    var youtube by pref(true)
    var dnsName by pref(DNS_START)
    var dnsOwn by pref("")
    /** 0 follows Android, 1 is dark, 2 is light. */
    var mode by pref(0)
    var accent by pref(0)
    var wall by pref(1)
    var homeSite by pref(true)
    var homeUrl by pref(HOME_START)
    var restore by pref(true)
    /** Minutes before a tab in the background is dropped from memory. 0 is never. */
    var sleepMin by pref(15)
    var blinkMin by pref(10)
    var name by pref("")
    var toured by pref(false)
    /** Pages go on playing when nobody sees them. */
    var back by pref(true)
    /** How often, and when, the person was asked to make Blinkr the default browser. */
    var asked by pref(0)
    var askedAt by pref(0L)
    var toldOld by pref("") // the web engine's version for which the person was asked to update
    var textZoom by pref(100)
    var listsChecked by pref(0L)
    var listsApp by pref(0)

    val dns: Server get() = DNS.firstOrNull { it.name == dnsName } ?: DNS[0]
    val dnsUrl: String get() = if (dns === DNS.last()) dnsOwn else dns.url

    val marks: MutableList<Mark> = read("bookmarks.json") { Mark(it.getString("url"), it.optString("title")) }
    val history: MutableList<Visit> = read("history.json") { Visit(it.getString("url"), it.optString("title"), it.optLong("time")) }
    val got: MutableList<Got> = read("downloads.json") { Got(it.getString("uri"), it.optString("name"), it.optString("mime"), it.optLong("bytes"), it.optLong("time")) }

    fun marked(url: String) = marks.any { it.url == url }

    fun toggleMark(url: String, title: String): Boolean {
        val had = marks.removeAll { it.url == url }
        if (!had) marks.add(Mark(url, title.ifBlank { hostOf(url) }))
        saveMarks()
        return !had
    }

    fun saveMarks() = write("bookmarks.json", marks) { put("url", it.url).put("title", it.title) }

    fun visit(url: String, title: String) {
        val last = history.lastOrNull()
        if (last?.url == url) {
            if (last.title == title || title.isBlank()) return
            history.removeAt(history.size - 1)
        }
        history.add(Visit(url, title, System.currentTimeMillis()))
        if (history.size > HISTORY_MAX) history.subList(0, history.size - HISTORY_MAX).clear()
        saveHistory()
    }

    fun saveHistory() = write("history.json", history) { put("url", it.url).put("title", it.title).put("time", it.time) }
    fun saveGot() = write("downloads.json", got) { put("uri", it.uri).put("name", it.name).put("mime", it.mime).put("bytes", it.bytes).put("time", it.time) }

    /** Bookmarks first, then recent history, without repeats. */
    fun suggest(typed: String, max: Int): List<Mark> {
        val q = typed.trim().lowercase()
        if (q.isEmpty()) return emptyList()
        val all = marks.asSequence() + history.asReversed().asSequence().map { Mark(it.url, it.title) }
        return all.filter { it.url.lowercase().contains(q) || it.title.lowercase().contains(q) }.distinctBy { it.url }.take(max).toList()
    }

    fun loadTabs(): Pair<List<Mark>, Int> {
        val raw = runCatching { JSONObject(File(dir, "tabs.json").readText()) }.getOrNull() ?: return emptyList<Mark>() to 0
        return list(raw.optJSONArray("tabs")) { Mark(it.getString("url"), it.optString("title")) } to raw.optInt("active")
    }

    fun saveTabs(tabs: List<Mark>, active: Int) {
        val all = JSONArray().apply { tabs.forEach { put(JSONObject().put("url", it.url).put("title", it.title)) } }
        put("tabs.json", JSONObject().put("tabs", all).put("active", active).toString())
    }

    private fun <T> list(from: JSONArray?, make: (JSONObject) -> T): MutableList<T> {
        val out = ArrayList<T>()
        if (from != null) for (i in 0 until from.length()) runCatching { make(from.getJSONObject(i)) }.onSuccess { out.add(it) }
        return out
    }

    private fun <T> read(file: String, make: (JSONObject) -> T): MutableList<T> =
        list(runCatching { JSONArray(File(dir, file).readText()) }.getOrNull(), make)

    private fun <T> write(file: String, all: List<T>, fill: JSONObject.(T) -> Unit) =
        put(file, JSONArray().apply { all.forEach { put(JSONObject().apply { fill(it) }) } }.toString())

    /** Written beside the old file and then swapped in, so a crash cannot leave half a file. */
    private fun put(file: String, text: String) = disk.execute {
        runCatching {
            val tmp = File(dir, "$file.tmp")
            tmp.writeText(text)
            tmp.renameTo(File(dir, file))
        }
    }

    @Suppress("UNCHECKED_CAST")
    private fun <T : Any> pref(start: T) = object : ReadWriteProperty<Any, T> {
        private var now: T? = null
        override fun getValue(thisRef: Any, property: KProperty<*>): T = now ?: ((prefs.all[property.name] ?: start) as T).also { now = it }
        override fun setValue(thisRef: Any, property: KProperty<*>, value: T) {
            now = value
            prefs.edit().apply {
                when (value) {
                    is Boolean -> putBoolean(property.name, value)
                    is Int -> putInt(property.name, value)
                    is Long -> putLong(property.name, value)
                    else -> putString(property.name, value as String)
                }
            }.apply()
        }
    }
}

fun hostOf(url: String): String = runCatching { android.net.Uri.parse(url).host }.getOrNull().orEmpty().removePrefix("www.")
fun isWeb(url: String?) = url != null && (url.startsWith("https://") || url.startsWith("http://"))
