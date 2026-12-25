package io.github.yovaraj_collab.blinkr

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.os.PowerManager
import android.provider.MediaStore
import android.webkit.MimeTypeMap
import okhttp3.Call
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.OkHttpClient
import okhttp3.Protocol
import okhttp3.Request
import okhttp3.Response
import java.io.IOException
import java.io.InputStream
import java.net.URLDecoder
import java.nio.ByteBuffer
import java.nio.channels.FileChannel
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicLong
import kotlin.concurrent.thread

/** What to fetch. Headers are those the web page would have sent. `cookies` gives those of another site, when this one sends us there. */
class Wanted(val url: String, val headers: Map<String, String>, val name: String, val mime: String, val cookies: (String) -> String? = { null })

/**
 * Fetches one file. When the server can send parts, up to [LANES] connections each bring one, which helps where a site
 * limits the speed of a connection. The first connection asks for the whole file, so nothing is lost when it cannot.
 */
class Fetch(client: OkHttpClient, private val want: Wanted, private val open: (Response) -> FileChannel) {
    private val web = client.newBuilder().addNetworkInterceptor { c ->
        val r = c.request()
        // Each site gets its own cookies only.
        if (r.url.host == c.call().request().url.host) c.proceed(r)
        else c.proceed(r.newBuilder().apply { want.cookies(r.url.toString())?.let { header("Cookie", it) } ?: removeHeader("Cookie") }.build())
    }.build()

    class Part(val at: AtomicLong, @Volatile var end: Long)

    val done = AtomicLong()
    @Volatile var total = -1L
        private set
    @Volatile var lanes = 1
        private set
    @Volatile var stopped = false
        private set
    private val calls = ConcurrentHashMap.newKeySet<Call>()
    @Volatile private var trouble: IOException? = null

    fun stop() {
        stopped = true
        calls.forEach { it.cancel() }
    }

    private fun ask(from: Long, end: Long, tag: String?): Response {
        val r = Request.Builder().url(want.url).header("Accept-Encoding", "identity")
        want.headers.forEach { (k, v) -> r.header(k, v) }
        r.header("Range", "bytes=$from-" + if (end >= 0) "${end - 1}" else "")
        if (tag != null) r.header("If-Range", tag)
        val call = web.newCall(r.build())
        calls.add(call)
        if (stopped) call.cancel()
        try {
            return call.execute()
        } finally {
            if (call.isCanceled()) calls.remove(call)
        }
    }

    fun run() {
        var first = ask(0, -1, null)
        // Some servers refuse a range for an empty or a generated file.
        if (first.code == 416 || first.code == 400 || first.code == 501) {
            first.close()
            val r = Request.Builder().url(want.url).header("Accept-Encoding", "identity")
            want.headers.forEach { (k, v) -> r.header(k, v) }
            first = web.newCall(r.build()).also { calls.add(it) }.execute()
        }
        first.use { r ->
            if (!r.isSuccessful) throw IOException("The site answered with error ${r.code}")
            val size = range(r)?.takeIf { it.first == 0L }?.second ?: -1L
            val parts = r.code == 206 && size > 0
            total = if (parts) size else r.body!!.contentLength()
            // Parts fit together only when they are of the same version of the file.
            val tag = r.header("ETag")?.takeIf { !it.startsWith("W/") } ?: r.header("Last-Modified")
            open(r).use { file ->
                val n = if (parts && tag != null) (size / LEAST).coerceIn(1, LANES.toLong()).toInt() else 1
                lanes = n
                val all = (0 until n).map { i -> Part(AtomicLong(size * i / n), if (total < 0) Long.MAX_VALUE else if (n == 1) total else size * (i + 1) / n) }
                val helpers = (1 until n).map { i -> thread(name = "lane-$i") { help(all, i, tag!!, file) } }
                try {
                    try {
                        copy(r.body!!.byteStream(), all[0], file)
                    } catch (e: IOException) {
                        if (stopped || !parts || tag == null) throw e
                        again(all[0], tag, file, e)
                    }
                    helpers.forEach { it.join() }
                    // Whatever a helper could not bring is fetched here, one part after the other.
                    if (tag != null) for (p in all.drop(1)) if (p.at.get() < p.end) again(p, tag, file, trouble ?: IOException("The connection ended early"))
                } catch (e: Exception) {
                    calls.forEach { it.cancel() }
                    helpers.forEach { it.join() }
                    throw e
                }
                if (stopped) throw IOException("Stopped")
                if (total >= 0 && done.get() != total) throw IOException("The connection ended early")
                total = done.get()
                file.force(false)
            }
        }
    }

    private fun help(all: List<Part>, i: Int, tag: String, file: FileChannel) {
        val p = all[i]
        try {
            ask(p.at.get(), p.end, tag).use { r ->
                if (r.code != 206 || range(r)?.first != p.at.get()) throw IOException("No parts")
                copy(r.body!!.byteStream(), p, file)
            }
        } catch (e: IOException) {
            trouble = e
        }
    }

    /** Go on after the connection broke, with pauses that grow. */
    private fun again(p: Part, tag: String, file: FileChannel, why: IOException) {
        var last = why
        for (wait in longArrayOf(0, 1000, 3000, 8000, 15000, 30000)) {
            var slept = 0L
            while (slept < wait && !stopped) { Thread.sleep(200); slept += 200 }
            if (stopped) break
            try {
                ask(p.at.get(), p.end.takeIf { it != Long.MAX_VALUE } ?: -1, tag).use { r ->
                    if (r.code == 200) throw Changed()
                    if (r.code != 206 || range(r)?.first != p.at.get()) throw IOException("The site answered with error ${r.code}")
                    copy(r.body!!.byteStream(), p, file)
                }
                return
            } catch (e: Changed) {
                throw IOException("The file changed on the site. Start the download again")
            } catch (e: IOException) {
                last = e
            }
        }
        throw last
    }

    private class Changed : IOException()

    private fun copy(from: InputStream, p: Part, file: FileChannel) {
        val buf = ByteArray(64 * 1024)
        while (p.at.get() < p.end) {
            if (stopped) throw IOException("Stopped")
            val n = from.read(buf, 0, minOf(buf.size.toLong(), p.end - p.at.get()).toInt())
            if (n < 0) {
                if (p.end == Long.MAX_VALUE) { p.end = p.at.get(); return }
                throw IOException("The connection ended early")
            }
            val b = ByteBuffer.wrap(buf, 0, n)
            while (b.hasRemaining()) file.write(b, p.at.get() + b.position())
            p.at.addAndGet(n.toLong())
            done.addAndGet(n.toLong())
        }
    }

    companion object {
        const val LANES = 3
        /** Smaller parts are not worth a connection. */
        const val LEAST = 1L shl 20

        /** Start and full size, from "bytes 0-99/1234". */
        fun range(r: Response): Pair<Long, Long>? {
            val m = Regex("""bytes (\d+)-\d+/(\d+)""").find(r.header("Content-Range") ?: return null) ?: return null
            return (m.groupValues[1].toLongOrNull() ?: return null) to (m.groupValues[2].toLongOrNull() ?: return null)
        }

        /** The name a server gives the file, else the end of its address. */
        fun nameFor(url: String, disposition: String?, mime: String?): String {
            val d = disposition.orEmpty()
            val star = Regex("""filename\*\s*=\s*([\w-]+)'[^']*'([^;\s]+)""", RegexOption.IGNORE_CASE).find(d)
                ?.let { m -> runCatching { URLDecoder.decode(m.groupValues[2].replace("+", "%2B"), m.groupValues[1]) }.getOrNull() }
            val plain = Regex("""filename\s*=\s*(?:"((?:[^"\\]|\\.)*)"|([^;]+))""", RegexOption.IGNORE_CASE).find(d)
                ?.let { m -> m.groupValues[1].ifEmpty { m.groupValues[2] }.replace(Regex("""\\(.)"""), "$1") }
            val last = url.toHttpUrlOrNull()?.pathSegments?.lastOrNull { it.isNotEmpty() }
            var name = clean((star ?: plain)?.substringAfterLast('/')?.substringAfterLast('\\') ?: last ?: "download")
            val kind = mime?.substringBefore(';')?.trim()?.lowercase()
            if (!name.contains('.') && kind != null && kind != "application/octet-stream") ending(kind)?.let { name += ".$it" }
            return name
        }

        /** Android knows the endings. Tests on a PC run without it. */
        var ending: (String) -> String? = { MimeTypeMap.getSingleton().getExtensionFromMimeType(it) }

        fun clean(name: String): String {
            val s = name.map { if (it < ' ' || it in "\\/:*?\"<>|" || it in '\u202a'..'\u202e' || it in '\u2066'..'\u2069') '_' else it }.joinToString("").trim().trimStart('.')
            return if (s.length <= 120) s.ifEmpty { "download" } else s.take(100) + s.takeLast(20)
        }
    }
}

/** A download in the list. All fields are used on the main thread, except inside `work`. */
class Job(val id: Int, val name: String, val private: Boolean) {
    var fetch: Fetch? = null
    var error: String? = null
    var speed = 0L
    var lastBytes = 0L
}

/** Starts downloads, shows them in the notifications, and puts finished files into Android's Downloads folder. */
class Downloads(private val app: Context, private val store: Store, client: OkHttpClient) {
    /** HTTP/1.1 only: with HTTP/2 all parts would share one connection. */
    private val web = client.newBuilder().protocols(listOf(Protocol.HTTP_1_1)).build()
    private val main = Handler(Looper.getMainLooper())
    private val notes = app.getSystemService(NotificationManager::class.java)
    private var last = 100
    val jobs = ArrayList<Job>()
    val running get() = jobs.filter { it.error == null }
    /** Called when the list changes, and with a file that is ready. */
    var changed: () -> Unit = {}
    var ready: (Got) -> Unit = {}

    init {
        notes.createNotificationChannel(NotificationChannel(GOING, "Downloads in progress", NotificationManager.IMPORTANCE_LOW))
        notes.createNotificationChannel(NotificationChannel(READY, "Finished downloads", NotificationManager.IMPORTANCE_DEFAULT))
    }

    fun start(want: Wanted, private: Boolean) {
        begin(want.name, private) { job ->
            var uri: Uri? = null
            try {
                val f = Fetch(web, want) { r ->
                    val mime = (r.header("Content-Type") ?: want.mime).substringBefore(';').trim()
                    val name = r.header("Content-Disposition")?.let { Fetch.nameFor(want.url, it, mime) } ?: want.name
                    uri = create(name, mime)
                    ParcelFileDescriptor.AutoCloseOutputStream(app.contentResolver.openFileDescriptor(uri!!, "rw")!!).channel
                }
                main.post { job.fetch = f }
                f.run()
                uri!!
            } catch (e: Exception) {
                uri?.let { app.contentResolver.delete(it, null, null) }
                throw e
            }
        }
    }

    /** For files that a page made itself. */
    fun keep(name: String, mime: String, bytes: ByteArray, private: Boolean) = begin(name, private) {
        val uri = create(name, mime)
        app.contentResolver.openOutputStream(uri, "w")!!.use { it.write(bytes) }
        uri
    }

    private fun begin(name: String, private: Boolean, work: (Job) -> Uri) {
        val job = Job(++last, name, private)
        jobs.add(job)
        app.startForegroundService(Intent(app, DownloadService::class.java))
        changed()
        thread(name = "download") {
            val r = runCatching { publish(work(job)) }
            main.post { finish(job, r) }
        }
    }

    fun cancel(job: Job) {
        job.fetch?.stop()
        jobs.remove(job)
        notes.cancel(job.id)
        changed()
    }

    private fun finish(job: Job, r: Result<Got>) {
        val got = r.getOrNull()
        if (!jobs.contains(job)) {
            // Cancelled while the last bytes were written.
            got?.let { app.contentResolver.delete(Uri.parse(it.uri), null, null) }
        } else if (got != null) {
            jobs.remove(job)
            if (!job.private) {
                store.got.add(got)
                store.saveGot()
            }
            notes.notify(job.id, Notification.Builder(app, READY).setSmallIcon(R.drawable.ic_note).setContentTitle(got.name)
                .setContentText("Download complete, ${size(got.bytes)}").setAutoCancel(true)
                .setContentIntent(PendingIntent.getActivity(app, job.id, viewer(got), PendingIntent.FLAG_IMMUTABLE)).build())
            ready(got)
        } else {
            val e = r.exceptionOrNull()
            job.error = when (e) {
                is java.net.UnknownHostException -> "The site was not found"
                is IOException -> e.message ?: "The connection failed"
                else -> "Could not be saved on this phone"
            }
            notes.notify(job.id, Notification.Builder(app, READY).setSmallIcon(R.drawable.ic_note).setContentTitle(job.name)
                .setContentText("Download failed. ${job.error}").setAutoCancel(true)
                .setContentIntent(PendingIntent.getActivity(app, job.id, Intent(app, MainActivity::class.java).setAction(MainActivity.DOWNLOADS), PendingIntent.FLAG_IMMUTABLE)).build())
        }
        changed()
    }

    private fun create(name: String, mime: String): Uri {
        val v = ContentValues().apply {
            put(MediaStore.Downloads.DISPLAY_NAME, name)
            // Without a kind Android would add an ending of its own.
            val known = MimeTypeMap.getSingleton().getMimeTypeFromExtension(name.substringAfterLast('.', "").lowercase())
            put(MediaStore.Downloads.MIME_TYPE, known ?: if (name.contains('.')) "application/octet-stream" else mime.ifEmpty { "application/octet-stream" })
            put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS)
            put(MediaStore.Downloads.IS_PENDING, 1)
        }
        return app.contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, v) ?: throw IOException("Could not be saved on this phone")
    }

    private fun publish(uri: Uri): Got {
        app.contentResolver.update(uri, ContentValues().apply { put(MediaStore.Downloads.IS_PENDING, 0) }, null, null)
        val want = arrayOf(MediaStore.Downloads.DISPLAY_NAME, MediaStore.Downloads.MIME_TYPE, MediaStore.Downloads.SIZE)
        app.contentResolver.query(uri, want, null, null, null)!!.use { c ->
            c.moveToFirst()
            val bytes = app.contentResolver.openFileDescriptor(uri, "r")?.use { it.statSize } ?: c.getLong(2)
            return Got(uri.toString(), c.getString(0) ?: "download", c.getString(1).orEmpty(), bytes, System.currentTimeMillis())
        }
    }

    companion object {
        const val GOING = "going"
        const val READY = "ready"

        fun viewer(got: Got): Intent = Intent(Intent.ACTION_VIEW).setDataAndType(Uri.parse(got.uri), got.mime.ifEmpty { "*/*" })
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)

        fun size(n: Long): String = when {
            n < 1024 -> "$n bytes"
            n < 10 shl 10 -> String.format("%.1f KB", n / 1024.0)
            n < 1 shl 20 -> "${n shr 10} KB"
            n < 10 shl 20 -> String.format("%.1f MB", n / 1048576.0)
            n < 1 shl 30 -> "${n shr 20} MB"
            else -> String.format("%.1f GB", n / 1073741824.0)
        }
    }
}

/** Keeps the app alive while something is being downloaded, and shows how far it is. */
class DownloadService : Service() {
    private val main = Handler(Looper.getMainLooper())
    private var lock: PowerManager.WakeLock? = null
    private val tick = object : Runnable {
        override fun run() {
            val all = (application as App).downloads.running
            if (all.isEmpty()) {
                stopForeground(STOP_FOREGROUND_REMOVE)
                return stopSelf()
            }
            for (j in all) {
                val now = j.fetch?.done?.get() ?: 0
                j.speed = if (j.speed == 0L) now - j.lastBytes else (j.speed * 2 + (now - j.lastBytes)) / 3
                j.lastBytes = now
            }
            getSystemService(NotificationManager::class.java).notify(ID, note(all))
            (application as App).downloads.changed()
            main.postDelayed(this, 1000)
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val n = note((application as App).downloads.running)
        if (Build.VERSION.SDK_INT >= 34) startForeground(ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC) else startForeground(ID, n)
        if (lock == null) {
            lock = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "blinkr:download").apply { acquire(6 * 3600_000L) }
        }
        main.removeCallbacks(tick)
        main.postDelayed(tick, 500)
        return START_NOT_STICKY
    }

    /** Android ends such a service after six hours a day. */
    override fun onTimeout(startId: Int, fgsType: Int) {
        (application as App).downloads.running.forEach { it.fetch?.stop() }
        stopSelf()
    }

    override fun onDestroy() {
        main.removeCallbacks(tick)
        lock?.let { if (it.isHeld) it.release() }
    }

    private fun note(all: List<Job>): Notification {
        val b = Notification.Builder(this, Downloads.GOING).setSmallIcon(R.drawable.ic_note).setOngoing(true).setOnlyAlertOnce(true)
            .setContentTitle(if (all.size == 1) all[0].name else "${all.size} downloads")
            .setContentIntent(PendingIntent.getActivity(this, 1, Intent(this, MainActivity::class.java).setAction(MainActivity.DOWNLOADS), PendingIntent.FLAG_IMMUTABLE))
        val done = all.sumOf { it.fetch?.done?.get() ?: 0 }
        val known = all.all { (it.fetch?.total ?: -1) > 0 }
        val total = if (known) all.sumOf { it.fetch!!.total } else 0
        if (known && total > 0) {
            b.setProgress(1000, (done * 1000 / total).toInt(), false).setContentText("${Downloads.size(done)} of ${Downloads.size(total)}, ${Downloads.size(all.sumOf { it.speed })}/s")
        } else b.setProgress(0, 0, true).setContentText(Downloads.size(done))
        return b.build()
    }

    private companion object { const val ID = 1 }
}
