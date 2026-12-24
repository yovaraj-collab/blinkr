package io.github.yovaraj_collab.blinkr

import okhttp3.Dns
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.OkHttpClient
import okhttp3.dnsoverhttps.DnsOverHttps
import java.io.IOException
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.UnknownHostException
import java.nio.ByteBuffer
import java.nio.channels.SelectionKey
import java.nio.channels.Selector
import java.nio.channels.ServerSocketChannel
import java.nio.channels.SocketChannel
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ConcurrentLinkedQueue
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.ThreadPoolExecutor
import java.util.concurrent.TimeUnit

/**
 * Looks up site addresses with the chosen DNS-over-HTTPS service, or with Android when none is chosen.
 * There is no quiet fallback from one to the other.
 */
class Names(base: OkHttpClient) : Dns {
    private class Known(val list: List<InetAddress>, val until: Long)

    /** Only the address of the DNS service itself is looked up by Android. */
    private val web = base.newBuilder().callTimeout(8, TimeUnit.SECONDS).dns(object : Dns {
        // Not an UnknownHostException, which would look like an answer about the site.
        override fun lookup(hostname: String) = try { Dns.SYSTEM.lookup(hostname) } catch (e: UnknownHostException) { throw IOException(e.message) }
    }).build()
    private val known = ConcurrentHashMap<String, Known>()
    @Volatile private var ways: List<Dns> = emptyList()
    @Volatile var broken = false
        private set

    /** "" means Android's own DNS. */
    fun use(url: String) {
        val at = url.substringBefore("{?dns}").toHttpUrlOrNull()
        ways = if (at == null) emptyList() else listOf(false, true).map { six ->
            // The second way asks for IPv6 too, for the few sites that have nothing else.
            DnsOverHttps.Builder().client(web).url(at).post(true).includeIPv6(six).resolvePrivateAddresses(true).resolvePublicAddresses(true).build()
        }
        known.clear()
        broken = false
    }

    override fun lookup(hostname: String): List<InetAddress> {
        val use = ways
        if (use.isEmpty() || isLocal(hostname)) return Dns.SYSTEM.lookup(hostname)
        val now = System.nanoTime()
        known[hostname]?.let { if (now - it.until < 0) return it.list.ifEmpty { throw UnknownHostException(hostname) } }
        var last: Exception? = null
        for (way in use) {
            try {
                val list = way.lookup(hostname)
                if (list.isNotEmpty()) {
                    broken = false
                    // "0.0.0.0" is how a filtering service says no.
                    return keep(hostname, list.filterNot { it.isAnyLocalAddress }, now).ifEmpty { throw UnknownHostException("$hostname is blocked by the DNS service") }
                }
            } catch (e: UnknownHostException) {
                last = e
                // A cause means that the service was not reached, so the second way will not help either.
                if (e.cause is IOException) {
                    broken = true
                    throw e
                }
            }
        }
        broken = false
        keep(hostname, emptyList(), now)
        throw last ?: UnknownHostException(hostname)
    }

    private fun keep(host: String, list: List<InetAddress>, now: Long): List<InetAddress> {
        if (known.size > 2000) known.clear()
        known[host] = Known(list, now + TimeUnit.SECONDS.toNanos(if (list.isEmpty()) 15 else 120))
        return list
    }

    companion object {
        /** Numbers, and names that only the home network knows. */
        fun isLocal(host: String) = !host.contains('.') || host.endsWith(".local") || host.endsWith(".lan") || host.endsWith(".home.arpa") ||
            host.endsWith(".internal") || host.contains(':') || host.all { it.isDigit() || it == '.' }
    }
}

/**
 * Android's web engine cannot be given a DNS service, but it can be given a proxy. This is that proxy: it runs inside the
 * app, answers to this phone only, looks names up with [names], and passes the encrypted traffic on as it is.
 */
class LocalProxy(private val names: Dns) : Thread("proxy") {
    private val selector: Selector = Selector.open()
    private val door: ServerSocketChannel = ServerSocketChannel.open()
    private val todo = ConcurrentLinkedQueue<() -> Unit>()
    private val lookups = ThreadPoolExecutor(12, 12, 20, TimeUnit.SECONDS, LinkedBlockingQueue()).apply { allowCoreThreadTimeOut(true) }
    val port: Int

    init {
        door.bind(InetSocketAddress(InetAddress.getByAddress(byteArrayOf(127, 0, 0, 1)), 0), 128)
        door.configureBlocking(false)
        door.register(selector, SelectionKey.OP_ACCEPT)
        port = (door.localAddress as InetSocketAddress).port
        isDaemon = true
    }

    /** Forget open connections, so that a new DNS choice is used from the next request on. */
    fun reset() = later { selector.keys().toList().forEach { (it.attachment() as? Side)?.pipe?.close() } }

    private fun later(f: () -> Unit) {
        todo.add(f)
        selector.wakeup()
    }

    override fun run() {
        var swept = System.nanoTime()
        while (selector.isOpen) {
            try {
                selector.select(1000)
                while (true) (todo.poll() ?: break)()
                val it = selector.selectedKeys().iterator()
                while (it.hasNext()) {
                    val key = it.next()
                    it.remove()
                    val side = key.attachment() as? Side
                    try {
                        if (side == null) accept() else side.ready(key)
                    } catch (_: IOException) {
                        side?.pipe?.fail()
                    } catch (_: java.nio.channels.CancelledKeyException) {
                        side?.pipe?.close()
                    }
                }
                val now = System.nanoTime()
                if (now - swept > 1_000_000_000L) {
                    swept = now
                    selector.keys().toList().forEach { (it.attachment() as? Side)?.pipe?.tick(now) }
                }
            } catch (_: IOException) {
            }
        }
    }

    private fun accept() {
        val c = door.accept() ?: return
        c.configureBlocking(false)
        c.socket().tcpNoDelay = true
        Pipe(c)
    }

    /** One end of a connection, and the bytes that wait to be written to it. */
    private inner class Side(val pipe: Pipe, val ch: SocketChannel) {
        val out: ByteBuffer = ByteBuffer.allocate(SIZE)
        val key: SelectionKey = ch.register(selector, 0, this)
        var readEnded = false
        var writeEnded = false
        lateinit var other: Side

        fun ready(k: SelectionKey) {
            if (k.isConnectable) return pipe.connected(this)
            if (k.isReadable) pipe.read(this)
            if (k.isValid && k.isWritable) pipe.flush(this)
        }
    }

    private inner class Pipe(client: SocketChannel) {
        private val near = Side(this, client)
        private var far: Side? = null
        /** The request, until its headers are complete. */
        private var head: ByteBuffer? = ByteBuffer.allocate(HEAD)
        private var addresses: List<InetAddress> = emptyList()
        private var next = 0
        private var toPort = 0
        private var tunnel = false
        /** The answer to a plain request has reached the page, at least its headers. */
        private var answered = false
        private var first: ByteArray = ByteArray(0)
        private var since = System.nanoTime()
        private var closed = false

        init { near.key.interestOps(SelectionKey.OP_READ) }

        fun read(from: Side) {
            val h = head
            if (h != null) return readHead(h)
            val to = from.other
            val head = from === far && !tunnel && !answered
            if (head) to.out.limit(SIZE - 64) // room for one more header
            val n = from.ch.read(to.out)
            to.out.limit(SIZE)
            if (n < 0) from.readEnded = true
            if (n != 0) since = System.nanoTime()
            if (head && !from.readEnded) {
                // Some sites keep the connection open although they were asked not to. The engine must not send its next
                // request here, because that may be for another site.
                val new = once(to.out.array(), to.out.position())
                if (new == null) return if (to.out.position() < SIZE - 64) interest(from) else close()
                to.out.clear()
                to.out.put(new)
                answered = true
            }
            flush(to)
        }

        fun flush(to: Side) {
            to.out.flip()
            if (to.out.hasRemaining()) to.ch.write(to.out)
            to.out.compact()
            val from = to.other
            if (to.out.position() == 0 && from.readEnded && !to.writeEnded) {
                to.writeEnded = true
                to.ch.shutdownOutput()
            }
            if (to.writeEnded && from.writeEnded) return close()
            interest(to)
            interest(from)
        }

        private fun interest(s: Side) {
            if (!s.key.isValid) return
            var ops = 0
            if (!s.readEnded && s.other.out.hasRemaining()) ops = ops or SelectionKey.OP_READ
            if (s.out.position() > 0) ops = ops or SelectionKey.OP_WRITE
            s.key.interestOps(ops)
        }

        private fun readHead(h: ByteBuffer) {
            if (near.ch.read(h) < 0) return close()
            val end = headEnd(h.array(), h.position())
            if (end < 0) {
                if (!h.hasRemaining()) answer("431 Request Header Fields Too Large")
                return
            }
            val all = h.array().copyOf(h.position())
            head = null
            near.key.interestOps(0)
            val ask = parse(all, end) ?: return answer("400 Bad Request")
            tunnel = ask.tunnel
            toPort = ask.port
            first = ask.first
            lookups.execute {
                val r = runCatching { names.lookup(ask.host) }
                later {
                    if (closed) return@later
                    addresses = r.getOrDefault(emptyList())
                    connect()
                }
            }
        }

        private fun connect() {
            far?.let { it.key.cancel(); runCatching { it.ch.close() } }
            far = null
            while (next < addresses.size) {
                val ch = SocketChannel.open()
                try {
                    ch.configureBlocking(false)
                    ch.socket().tcpNoDelay = true
                    val f = Side(this, ch)
                    far = f
                    f.other = near
                    near.other = f
                    since = System.nanoTime()
                    if (ch.connect(InetSocketAddress(addresses[next++], toPort))) connected(f) else f.key.interestOps(SelectionKey.OP_CONNECT)
                    return
                } catch (_: IOException) {
                    runCatching { ch.close() }
                }
            }
            answer("502 Bad Gateway")
        }

        fun connected(f: Side) {
            try {
                f.ch.finishConnect()
            } catch (_: IOException) {
                return connect()
            }
            since = System.nanoTime()
            addresses = emptyList()
            if (tunnel) near.out.put(OK)
            // A request of up to HEAD bytes always fits.
            f.out.put(first)
            first = ByteArray(0)
            flush(near)
            if (!closed) flush(f)
        }

        /** Something went wrong while reading or writing. While connecting, the next address gets its turn. */
        fun fail() = if (addresses.isNotEmpty() && far != null) connect() else close()

        fun tick(now: Long) {
            val age = (now - since) / 1_000_000_000L
            when {
                addresses.isNotEmpty() && far != null -> if (age >= (if (next < addresses.size) 4 else 20)) connect()
                head != null -> if (age > 300) close()
                far?.let { it.readEnded || near.readEnded } == true -> if (age > 60) close()
            }
        }

        private fun answer(status: String) {
            runCatching { near.ch.write(ByteBuffer.wrap("HTTP/1.1 $status\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".toByteArray())) }
            close()
        }

        fun close() {
            if (closed) return
            closed = true
            for (s in listOfNotNull(near, far)) {
                s.key.cancel()
                runCatching { s.ch.close() }
            }
        }
    }

    class Ask(val tunnel: Boolean, val host: String, val port: Int, val first: ByteArray)

    companion object {
        private const val HEAD = 32 * 1024
        private const val SIZE = 48 * 1024
        private val OK = "HTTP/1.1 200 Connection established\r\n\r\n".toByteArray()

        /** The place after the empty line that ends the headers, or -1. */
        fun headEnd(b: ByteArray, n: Int): Int {
            for (i in 3 until n) if (b[i] == 10.toByte() && b[i - 1] == 13.toByte() && b[i - 2] == 10.toByte() && b[i - 3] == 13.toByte()) return i + 1
            return -1
        }

        /** The headers of an answer, changed to say that this connection is used once. Null while they are not complete. */
        fun once(b: ByteArray, n: Int): ByteArray? {
            var from = 0
            while (true) {
                val end = headEnd(b.copyOfRange(from, n), n - from)
                if (end < 0) return null
                val lines = String(b, from, end - 4, Charsets.ISO_8859_1).split("\r\n")
                // "100 Continue" and the like come before the real answer.
                if (Regex("HTTP/1\\.\\d 1\\d\\d.*").matches(lines[0]) && !lines[0].contains(" 101")) {
                    from += end
                    continue
                }
                val keep = lines.drop(1).filterNot { it.startsWith("connection:", true) || it.startsWith("keep-alive:", true) }
                val head = (listOf(lines[0], "Connection: close") + keep).joinToString("\r\n", postfix = "\r\n\r\n").toByteArray(Charsets.ISO_8859_1)
                return b.copyOfRange(0, from) + head + b.copyOfRange(from + end, n)
            }
        }

        /** Understand a request. A plain one is rewritten for the site itself, and its connection is used once. */
        fun parse(all: ByteArray, end: Int): Ask? {
            val lines = String(all, 0, end - 4, Charsets.ISO_8859_1).split("\r\n")
            val ask = lines[0].split(' ')
            if (ask.size != 3) return null
            val tunnel = ask[0] == "CONNECT"
            val rest = if (tunnel) ask[1] else ask[1].takeIf { it.startsWith("http://", true) }?.substring(7) ?: return null
            val cut = rest.indexOfFirst { it == '/' || it == '?' }.let { if (it < 0) rest.length else it }
            val place = rest.substring(0, cut).substringAfterLast('@')
            val colon = place.lastIndexOf(':').takeIf { it > place.lastIndexOf(']') } ?: -1
            val host = (if (colon < 0) place else place.substring(0, colon)).removeSurrounding("[", "]")
            val port = if (colon < 0) (if (tunnel) 443 else 80) else place.substring(colon + 1).toIntOrNull() ?: return null
            if (host.isEmpty() || port !in 1..65535) return null
            val body = all.copyOfRange(end, all.size)
            if (tunnel) return Ask(true, host, port, body)
            val path = rest.substring(cut).let { if (it.startsWith("/")) it else "/$it" }
            val keep = lines.drop(1).filterNot { l -> listOf("proxy-connection:", "connection:", "proxy-authorization:", "keep-alive:").any { l.startsWith(it, true) } }
            val head = (listOf("${ask[0]} $path HTTP/1.1") + keep + "Connection: close").joinToString("\r\n", postfix = "\r\n\r\n")
            return Ask(false, host, port, head.toByteArray(Charsets.ISO_8859_1) + body)
        }
    }
}
