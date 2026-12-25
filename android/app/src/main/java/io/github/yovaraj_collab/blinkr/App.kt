package io.github.yovaraj_collab.blinkr

import android.app.Application
import android.os.Handler
import android.os.Looper
import androidx.webkit.ProxyConfig
import androidx.webkit.ProxyController
import androidx.webkit.WebViewFeature
import okhttp3.OkHttpClient
import java.io.File
import java.util.concurrent.TimeUnit

class App : Application() {
    lateinit var store: Store
    lateinit var names: Names
    lateinit var proxy: LocalProxy
    lateinit var filters: Filters
    lateinit var downloads: Downloads
    lateinit var tabs: Tabs
    lateinit var player: Player
    /** For small things such as the icon of a site. Uses the chosen DNS service. */
    lateinit var web: OkHttpClient
    /** False on a phone whose web engine is too old for it. Then Android's DNS is used for pages. */
    val dnsWorks by lazy { WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE) }

    override fun onCreate() {
        super.onCreate()
        store = Store(this)
        val plain = OkHttpClient.Builder().connectTimeout(15, TimeUnit.SECONDS).readTimeout(30, TimeUnit.SECONDS).build()
        names = Names(plain).apply { use(store.dnsUrl) }
        web = plain.newBuilder().dns(names).build()
        proxy = LocalProxy(names).apply { start() }
        filters = Filters(File(filesDir, "filters"), store) { web }
        downloads = Downloads(this, store, web)
        tabs = Tabs(this)
        player = Player(this)
        filters.open()
    }

    private var ready = false
    private val waiting = ArrayList<() -> Unit>()

    /** The first page, in whichever window, waits until the web engine knows the DNS choice. */
    fun start(then: () -> Unit) {
        if (ready) return then()
        waiting.add(then)
        if (waiting.size > 1) return
        tabs.prepare()
        applyDns {
            ready = true
            waiting.forEach { it() }
            waiting.clear()
        }
    }

    /** Use the chosen DNS service from now on, then go on with `after`. */
    fun applyDns(after: () -> Unit) {
        names.use(store.dnsUrl)
        proxy.reset()
        if (!dnsWorks) return after()
        val main = Handler(Looper.getMainLooper())
        val run = java.util.concurrent.Executor { main.post(it) }
        if (store.dnsUrl.isEmpty()) ProxyController.getInstance().clearProxyOverride(run, after)
        else ProxyController.getInstance().setProxyOverride(ProxyConfig.Builder().addProxyRule("127.0.0.1:${proxy.port}").build(), run, after)
    }
}
