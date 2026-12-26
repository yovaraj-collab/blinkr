package io.github.yovaraj_collab.blinkr

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.media.AudioManager
import android.media.MediaDescription
import android.media.MediaMetadata
import android.media.browse.MediaBrowser
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.os.Process
import android.os.SystemClock
import android.service.media.MediaBrowserService
import androidx.webkit.JavaScriptReplyProxy
import okhttp3.Request
import org.json.JSONObject
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

/** What one frame of a page plays (assets/sound.js). The page says all of it, so it is shown and never relied on. */
class Sound(o: JSONObject, val reply: JavaScriptReplyProxy?, val since: Long = SystemClock.elapsedRealtime()) {
    val on = o.optBoolean("on")
    val title = o.text("title")
    val artist = o.text("artist")
    val album = o.text("album")
    val art = o.optString("art").takeIf { isWeb(it) && it.length < 4000 }.orEmpty()
    /** Seconds. The length is 0 for a live broadcast. */
    val at = o.optDouble("at", 0.0).takeIf { it.isFinite() && it >= 0 } ?: 0.0
    val length = o.optDouble("length", 0.0).takeIf { it.isFinite() && it >= 0 } ?: 0.0
    val rate = o.optDouble("rate", 1.0).takeIf { it.isFinite() && it in 0.0..16.0 } ?: 1.0
    val next = o.optBoolean("next")
    val prev = o.optBoolean("prev")

    private fun JSONObject.text(k: String) = optString(k).replace(Regex("\\s+"), " ").trim().take(200)
}

/**
 * Music and videos of pages, for the time when Blinkr is not on the screen. Android gets a media session, which the
 * notification, the lock screen, headphones and Android Auto use. The sound itself still comes from the page.
 */
class Player(private val app: App) {
    private val main = Handler(Looper.getMainLooper())
    private val worker = Executors.newSingleThreadExecutor()
    private val tabs get() = app.tabs
    /** The page that the controls belong to. */
    private var now: Tab? = null
    var service: PlayService? = null
    /** Windows of Blinkr that can be seen. */
    private var windows = 0
    /** The person closed the player. Pages have to be quiet until Blinkr is on the screen again. */
    private var closed = false
    private var lock: PowerManager.WakeLock? = null
    /** The cover that is shown, and the address it came from. */
    private var art: Pair<String, Bitmap?> = "" to null
    /** Android was asked for the service and has not started it yet. */
    private var asked = false
    private var listening = false

    val session: MediaSession by lazy {
        MediaSession(app, "Blinkr").apply {
            setCallback(object : MediaSession.Callback() {
                override fun onPlay() = play()
                override fun onPause() = pause()
                override fun onStop() = close()
                override fun onSkipToNext() = say("next")
                override fun onSkipToPrevious() = say("prev")
                override fun onSeekTo(pos: Long) = say("seek\n${pos / 1000.0}")
                override fun onPlayFromMediaId(id: String, extras: Bundle?) = tabs.every().firstOrNull { it.id.toString() == id }?.let { play(it) } ?: publish()
                override fun onPlayFromSearch(query: String?, extras: Bundle?) = find(query.orEmpty())?.let { play(it) } ?: play()
                override fun onCustomAction(action: String, extras: Bundle?) { if (action == CLOSE) close() }
            }, main)
            setPlaybackState(state(null))
        }
    }

    /** True while the web engine should go on as if its window could be seen. */
    fun holds(t: Tab) = app.store.back && !closed && (t.loud || SystemClock.elapsedRealtime() - t.quiet < GAP)

    /** News from a page. */
    fun heard(t: Tab, data: String, reply: JavaScriptReplyProxy) {
        val o = runCatching { JSONObject(data) }.getOrNull() ?: return
        val frame = o.optString("id").take(16)
        val was = t.loud
        if (o.optBoolean("gone")) t.sounds.remove(frame)
        else {
            if (t.sounds.size > 20) t.sounds.clear()
            t.sounds.remove(frame) // the newest is the last one
            t.sounds[frame] = Sound(o, reply)
        }
        if (was && !t.loud) t.quiet = SystemClock.elapsedRealtime()
        if (t.loud && (closed || !app.store.back && windows == 0)) return quiet(t)
        if (!app.store.back) return
        if (t.loud && !was) {
            // The person has started something here, so the next song of this site needs no touch of its own, and other tabs are quiet.
            t.played = hostOf(t.url)
            t.web?.settings?.mediaPlaybackRequiresUserGesture = false
            tabs.every().filter { it !== t }.forEach { quiet(it) }
        }
        changed(t)
    }

    fun changed(t: Tab) {
        if (t.loud) now = t
        else if (t === now) tabs.every().firstOrNull { it !== t && it.loud }?.let { now = it }
        else return
        publish()
    }

    fun settingChanged() {
        if (!app.store.back) return rest()
        now = tabs.every().firstOrNull { it.loud }
        publish()
    }

    /** The page is closed. */
    fun gone(t: Tab) {
        t.sounds.clear()
        if (t !== now) return
        now = tabs.every().firstOrNull { it !== t && it.loud }
        if (now != null) publish() else rest()
    }

    private fun Sound.tell(what: String) { runCatching { reply?.postMessage("sound\n$what") } }
    private fun say(what: String) { now?.sound?.tell(what) }

    private fun quiet(t: Tab) = t.sounds.values.forEach { if (it.on) it.tell("pause") }
    fun pause() = tabs.every().forEach { quiet(it) }

    private fun play(t: Tab) {
        if (t !== now) { pause(); now = t; publish() }
        play()
    }

    /** The page that somebody asks for in the car, by the words of its title, artist, album or site. */
    private fun find(query: String): Tab? {
        val words = query.lowercase().split(Regex("[^\\p{L}\\p{N}]+")).filter { it.length > 1 }
        return open().map { t -> t to words(t).let { (title, artist) -> "$title $artist ${t.sound?.album.orEmpty().takeIf { !t.hidden }.orEmpty()}".lowercase() }.let { s -> words.count { it in s } } }.filter { it.second > 0 }.maxByOrNull { it.second }?.first
    }

    /** The pages that have played something, the latest one first. */
    private fun open() = tabs.every().filter { it.sound != null }.sortedByDescending { it === now }

    fun play() {
        val t = now?.takeIf { it.sound != null } ?: return publish()
        closed = false
        // Some time after Blinkr was left, the engine first has to believe that the page can be seen.
        val woke = tabs.rootOf(t)?.wake() == true || t.web?.parent == null
        if (t.site == null) t.web?.let { tabs.ui?.carry(it) }
        start()
        main.postDelayed({ say("play") }, if (woke) 300 else 0)
    }

    /** Silence, and no notification. */
    fun close() {
        pause()
        closed = windows == 0
        rest()
    }

    private val rest = Runnable { rest() }
    private fun later(ms: Long) { main.removeCallbacks(rest); main.postDelayed(rest, ms) }

    /** Nothing plays any more, or it has been paused for a while. */
    private fun rest() {
        main.removeCallbacks(rest)
        awake(false)
        if (session.isActive) session.isActive = false
        faced = emptyList()
        if (now?.sound == null) now = tabs.every().firstOrNull { it.sound != null }
        session.setPlaybackState(state(null))
        service?.end()
        if (windows == 0) tabs.roots().forEach { it.settle() }
        tabs.ui?.tidy()
    }

    // ---- windows ----

    fun shown() {
        windows++
        closed = false
        awake(now?.loud == true && app.store.back)
    }

    fun hidden() {
        windows--
        awake(now?.loud == true && app.store.back)
        if (windows == 0 && !app.store.back) return pause()
        // Blinkr was left between two songs, or just after the last one.
        if (windows == 0 && !session.isActive) later(NEXT)
    }

    /** Android lets an app start this only while the app is on the screen, so it happens with the first sound and not when Blinkr is left. */
    private fun start() {
        if (asked || service?.up == true) return
        asked = runCatching { app.startForegroundService(Intent(app, PlayService::class.java)) }.isSuccess
    }

    fun started() { asked = false }

    /** Whether the service has a reason to be there. */
    val wanted get() = app.store.back && session.isActive && now?.sound != null

    // ---- for Android ----

    private fun publish() {
        val t = now
        val s = t?.sound
        if (!app.store.back) return
        if (t == null || s == null) {
            // The page is gone, but it may have made way for the next song.
            session.setPlaybackState(state(null))
            later(if (windows > 0) GAP else NEXT)
            return
        }
        val (title, artist) = words(t)
        val picture = picture(t, s)
        // A page speaks up often. The picture and the notification travel to other apps only when they look different.
        val face = listOf(t.id, title, artist, s.album, s.length, picture)
        if (face != faced) session.setMetadata(MediaMetadata.Builder().apply {
            putString(MediaMetadata.METADATA_KEY_MEDIA_ID, t.id.toString())
            putString(MediaMetadata.METADATA_KEY_TITLE, title)
            putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
            if (!t.hidden && s.album.isNotEmpty()) putString(MediaMetadata.METADATA_KEY_ALBUM, s.album)
            putLong(MediaMetadata.METADATA_KEY_DURATION, if (s.length > 0) (s.length * 1000).toLong() else -1)
            picture?.let { putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, it) }
        }.build())
        if (face != faced) session.setSessionActivity(app.pending(t))
        session.setPlaybackState(state(s))
        if (s.on && !session.isActive) session.isActive = true
        main.removeCallbacks(rest)
        if (session.isActive && !s.on) later(PAUSED)
        awake(s.on, between = true)
        if (s.on) start()
        if (face != faced) service?.listChanged()
        val bar = face + listOf(s.on, s.next, s.prev)
        if (bar != barred) service?.renew()
        faced = face
        barred = bar
    }

    private var faced = listOf<Any?>()
    private var barred = listOf<Any?>()

    /** A private tab does not say what it plays, because the lock screen shows it. */
    fun words(t: Tab): Pair<String, String> {
        val s = t.sound
        if (t.hidden) return "Sound from a ${if (t.kind == Kind.BLINK) "Blink" else "private"} tab" to "Blinkr"
        val host = hostOf(t.url)
        return s?.title.orEmpty().ifEmpty { t.title }.ifEmpty { host } to s?.artist.orEmpty().ifEmpty { host }
    }

    private fun state(s: Sound?): PlaybackState {
        val b = PlaybackState.Builder()
        if (s == null) return b.setActions(PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PLAY_FROM_MEDIA_ID or PlaybackState.ACTION_PLAY_FROM_SEARCH).apply {
            // The words are for the screen of the car.
            if (tabs.every().any { it.sound != null }) setState(PlaybackState.STATE_NONE, 0, 0f)
            else setState(PlaybackState.STATE_ERROR, 0, 0f).setErrorMessage("Start a song or a video in Blinkr on your phone")
        }.build()
        var can = PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_STOP or PlaybackState.ACTION_PLAY_FROM_MEDIA_ID or PlaybackState.ACTION_PLAY_FROM_SEARCH
        if (s.next) can = can or PlaybackState.ACTION_SKIP_TO_NEXT
        if (s.prev) can = can or PlaybackState.ACTION_SKIP_TO_PREVIOUS
        if (s.length > 0) can = can or PlaybackState.ACTION_SEEK_TO
        val what = if (!s.on) PlaybackState.STATE_PAUSED else if (s.rate == 0.0) PlaybackState.STATE_BUFFERING else PlaybackState.STATE_PLAYING
        return b.setActions(can).setState(what, (s.at * 1000).toLong(), if (s.on) s.rate.toFloat() else 0f, s.since)
            .addCustomAction(PlaybackState.CustomAction.Builder(CLOSE, "Close", R.drawable.ic_close).build()).build()
    }

    /** The cover that the page names, or the icon of the site. */
    private fun picture(t: Tab, s: Sound): Bitmap? {
        if (t.hidden) return null
        val site = { (tabs.iconFor(hostOf(t.url)) ?: t.icon)?.takeIf { it.width >= 16 }?.let { Sites.tile(it, 288) } }
        val key = s.art.ifEmpty { hostOf(t.url) }
        if (art.first == key && (s.art.isNotEmpty() || art.second != null)) return art.second
        art = key to if (s.art.isEmpty()) site() else null
        if (s.art.isNotEmpty()) worker.execute {
            val b = runCatching {
                app.web.newCall(Request.Builder().url(s.art).header("User-Agent", tabs.agent).build()).apply { timeout().timeout(10, TimeUnit.SECONDS) }.execute().use { a ->
                    a.body!!.source().run { if (!a.isSuccessful || request(4L shl 20)) null else Sites.decode(readByteArray(), 1024)?.let { Sites.atMost(it, 512) } }
                }
            }.getOrNull()
            main.post { if (art.first == key) { art = key to (b ?: site()); publish() } }
        }
        return art.second
    }

    /** The phone must not doze off, also not between two songs. When headphones are pulled out, nobody else should have to listen. */
    private fun awake(yes: Boolean, between: Boolean = false) {
        val l = lock ?: app.getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "blinkr:play").apply { setReferenceCounted(false) }.also { lock = it }
        if (yes && windows == 0) l.acquire(15 * 60_000L)
        else if (l.isHeld) if (between) l.acquire(NEXT) else l.release()
        if (yes == listening) return
        listening = yes
        // Only Android itself can send this one.
        if (yes) app.registerReceiver(noisy, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY)) else app.unregisterReceiver(noisy)
    }

    private val noisy = object : BroadcastReceiver() { override fun onReceive(c: Context, i: Intent) = pause() }

    /** Every half minute while something plays in the background. */
    fun tick() {
        if (now?.loud == true) awake(true)
        tabs.tick()
    }

    fun note(c: Context): Notification {
        app.getSystemService(NotificationManager::class.java).createNotificationChannel(NotificationChannel(CHANNEL, "Playing in the background", NotificationManager.IMPORTANCE_LOW))
        val b = Notification.Builder(c, CHANNEL).setSmallIcon(R.drawable.ic_note).setVisibility(Notification.VISIBILITY_PUBLIC).setOnlyAlertOnce(true).setShowWhen(false)
        val t = now ?: return b.setContentTitle("Blinkr").build()
        val s = t.sound
        val (title, artist) = words(t)
        fun act(what: String) = PendingIntent.getService(c, 0, Intent(c, PlayService::class.java).setAction(what), PendingIntent.FLAG_IMMUTABLE)
        fun add(icon: Int, name: String, what: String) = b.addAction(Notification.Action.Builder(android.graphics.drawable.Icon.createWithResource(c, icon), name, act(what)).build())
        var n = 0
        if (s?.prev == true) { add(R.drawable.ic_prev, "Previous", "prev"); n++ }
        if (s?.on == true) add(R.drawable.ic_pause, "Pause", "pause") else add(R.drawable.ic_play, "Play", "play")
        n++
        if (s?.next == true) { add(R.drawable.ic_next, "Next", "next"); n++ }
        add(R.drawable.ic_close, "Close", CLOSE)
        return b.setContentTitle(title).setContentText(artist).setLargeIcon(art.second.takeIf { !t.hidden }).setContentIntent(app.pending(t)).setDeleteIntent(act(CLOSE)).setOngoing(s?.on == true)
            .setStyle(Notification.MediaStyle().setMediaSession(session.sessionToken).setShowActionsInCompactView(*(0 until n).toList().toIntArray())).build()
    }

    fun act(what: String) = when (what) { "play" -> play(); "pause" -> pause(); CLOSE -> close(); "next", "prev" -> say(what); else -> {} }

    /** What the car can choose from: the pages that have played something. */
    fun list(): List<MediaBrowser.MediaItem> = if (!app.store.back) emptyList() else open().map { t ->
        val (title, artist) = words(t)
        val icon = if (t === now) art.second else null
        MediaBrowser.MediaItem(MediaDescription.Builder().setMediaId(t.id.toString()).setTitle(title).setSubtitle(artist).setIconBitmap(icon?.let { Bitmap.createScaledBitmap(it, 160, 160 * it.height / it.width, true) }).build(), MediaBrowser.MediaItem.FLAG_PLAYABLE)
    }

    companion object {
        const val CLOSE = "close"
        private const val CHANNEL = "playing"
        /** A paused song keeps its notification for this long. */
        private const val PAUSED = 10 * 60_000L
        private const val NEXT = 30_000L
        private const val GAP = 10_000L
    }
}

/** Keeps the app running while a page plays in the background, and answers Android Auto. */
class PlayService : MediaBrowserService() {
    private val main = Handler(Looper.getMainLooper())
    private val player get() = (application as App).player
    /** The notification is there. */
    var up = false
        private set

    private val tick = object : Runnable {
        override fun run() {
            player.tick()
            main.postDelayed(this, 30_000)
        }
    }

    override fun onCreate() {
        super.onCreate()
        player.service = this
        sessionToken = player.session.sessionToken
    }

    override fun onStartCommand(i: Intent?, flags: Int, id: Int): Int {
        // Android ends an app that was asked for a notification and shows none, so it always comes first.
        up = runCatching { startForeground(ID, player.note(this), ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK) }.isSuccess
        player.started()
        main.removeCallbacks(tick)
        main.postDelayed(tick, 30_000)
        i?.action?.let { player.act(it) }
        if (!player.wanted) end()
        return START_NOT_STICKY
    }

    fun renew() {
        if (up) getSystemService(NotificationManager::class.java).notify(ID, player.note(this))
    }

    fun listChanged() = notifyChildrenChanged(OPEN)

    /** Not before Android has started it, which it takes for a crash. */
    fun end() {
        listChanged()
        if (!up) return
        up = false
        main.removeCallbacks(tick)
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onDestroy() {
        main.removeCallbacks(tick)
        if (player.service === this) player.service = null
        super.onDestroy()
    }

    // ---- Android Auto ----

    /** Which songs a person plays is nobody else's business, so only Android itself and Google's car and watch apps get an answer. */
    private fun known(name: String, uid: Int): Boolean {
        if (uid == Process.myUid() || uid == Process.SYSTEM_UID) return true
        if (packageManager.getPackagesForUid(uid)?.contains(name) != true) return false
        if (packageManager.checkSignatures(uid, Process.myUid()) == PackageManager.SIGNATURE_MATCH) return true
        return KNOWN[name]?.any { packageManager.hasSigningCertificate(name, it.chunked(2).map { x -> x.toInt(16).toByte() }.toByteArray(), PackageManager.CERT_INPUT_SHA256) } == true
    }

    override fun onGetRoot(client: String, uid: Int, hints: Bundle?): BrowserRoot? {
        if (!known(client, uid) || hints?.getBoolean(BrowserRoot.EXTRA_RECENT) == true) return null
        return BrowserRoot(ROOT, null)
    }

    /** The first page may hold only folders, so the pages are in one. */
    override fun onLoadChildren(parent: String, result: Result<List<MediaBrowser.MediaItem>>) = result.sendResult(when (parent) {
        ROOT -> listOf(MediaBrowser.MediaItem(MediaDescription.Builder().setMediaId(OPEN).setTitle("Open in Blinkr").build(), MediaBrowser.MediaItem.FLAG_BROWSABLE))
        OPEN -> player.list()
        else -> emptyList()
    })

    private companion object {
        const val ID = 2
        const val ROOT = "root"
        const val OPEN = "open"
        /** SHA-256 of the certificates that Google signs these apps with, from the list in Android's own sample player. */
        val KNOWN = mapOf(
            "com.google.android.projection.gearhead" to listOf("fdb00c43dbde8b51cb312aa81d3b5fa17713adb94b28f598d77f8eb89daceedf", "1ca8dcc0bed3cbd872d2cb791200c0292ca9975768a82d676b8b424fb65b5295"),
            "com.google.android.googlequicksearchbox" to listOf("f0fd6c5b410f25cb25c3b53346c8972fae30f8ee7411df910480ad6b2d60db83"),
            "com.google.android.carassistant" to listOf("74b6fbf710e8d90d44d340125889b42306a62c4379d0e5a66220e3a68abf90e2"),
            "com.google.android.wearable.app" to listOf("85cd5973541be6f477d847a0bcc6aa2527684b819cd5968529664cb07157b6fe"),
        )
    }
}

/** The way back to the page that plays. */
fun App.pending(t: Tab): PendingIntent {
    val i = t.site?.intent?.let { Intent(it) } ?: Intent(this, MainActivity::class.java).setAction(MainActivity.PLAYING).putExtra(MainActivity.PLAYING, t.id)
    return PendingIntent.getActivity(this, 3, i.setFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
}
