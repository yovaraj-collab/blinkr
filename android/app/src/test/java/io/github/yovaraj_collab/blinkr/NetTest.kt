package io.github.yovaraj_collab.blinkr

import okhttp3.Dns
import okhttp3.OkHttpClient
import okhttp3.Protocol
import okhttp3.Request
import okhttp3.mockwebserver.Dispatcher
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import okhttp3.mockwebserver.SocketPolicy
import okio.Buffer
import org.junit.Assert.*
import org.junit.Test
import java.io.File
import java.io.IOException
import java.io.RandomAccessFile
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Proxy
import java.net.Socket
import java.net.UnknownHostException
import java.util.Collections
import java.util.Random
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger

class NetTest {
    private val data = ByteArray(7_000_003).also { Random(4).nextBytes(it) }
    private val web = OkHttpClient.Builder().protocols(listOf(Protocol.HTTP_1_1)).readTimeout(5, TimeUnit.SECONDS).build()

    private fun server(answer: (RecordedRequest) -> MockResponse) = MockWebServer().apply {
        dispatcher = object : Dispatcher() { override fun dispatch(request: RecordedRequest) = answer(request) }
        start()
    }

    private fun part(r: RecordedRequest): MockResponse {
        val m = Regex("bytes=(\\d+)-(\\d*)").find(r.getHeader("Range") ?: "") ?: return MockResponse().setBody(Buffer().write(data))
        val from = m.groupValues[1].toInt()
        val to = m.groupValues[2].toIntOrNull() ?: (data.size - 1)
        return MockResponse().setResponseCode(206).setHeader("ETag", "\"a\"").setHeader("Content-Range", "bytes $from-$to/${data.size}").setBody(Buffer().write(data, from, to - from + 1))
    }

    private fun fetch(s: MockWebServer): Pair<ByteArray, Fetch> {
        val f = File.createTempFile("fetch", "")
        val job = Fetch(web, Wanted(s.url("/f.bin").toString(), mapOf("Cookie" to "a=b"), "f.bin", "")) { RandomAccessFile(f, "rw").channel }
        try {
            job.run()
            return f.readBytes() to job
        } finally {
            f.delete()
        }
    }

    @Test fun threePartsMakeTheFile() {
        val ranges = Collections.synchronizedList(ArrayList<String?>())
        val s = server { ranges.add(it.getHeader("Range")); assertEquals("a=b", it.getHeader("Cookie")); part(it).throttleBody(512 * 1024, 50, TimeUnit.MILLISECONDS) }
        val (got, job) = fetch(s)
        assertArrayEquals(data, got)
        assertEquals(3, job.lanes)
        assertEquals(setOf("bytes=0-", "bytes=2333334-4666667", "bytes=4666668-7000002"), ranges.toSet())
    }

    @Test fun anotherSiteDoesNotGetTheCookies() {
        val seen = Collections.synchronizedList(ArrayList<String?>())
        val other = server { seen.add(it.getHeader("Cookie")); MockResponse().setBody("done") }
        val at = other.url("/x.bin").newBuilder().host("127.0.0.1").build().toString()
        val first = server { assertEquals("a=b", it.getHeader("Cookie")); MockResponse().setResponseCode(302).setHeader("Location", at) }
        for (own in listOf(null, "c=d")) {
            val f = File.createTempFile("fetch", "")
            val from = first.url("/f.bin").newBuilder().host("localhost").build().toString()
            Fetch(web, Wanted(from, mapOf("Cookie" to "a=b"), "f.bin", "") { u -> own?.takeIf { u == at } }) { RandomAccessFile(f, "rw").channel }.run()
            assertEquals("done", f.readText())
            f.delete()
        }
        assertEquals(listOf(null, "c=d"), seen)
    }

    @Test fun serversWithoutPartsStillWork() {
        val s = server { MockResponse().setBody(Buffer().write(data)) }
        val (got, job) = fetch(s)
        assertArrayEquals(data, got)
        assertEquals(1, job.lanes)
        val c = server { MockResponse().setChunkedBody(Buffer().write(data), 9000) }
        assertArrayEquals(data, fetch(c).first)
    }

    @Test fun aServerThatAllowsOneConnectionOnly() {
        val busy = AtomicInteger()
        val s = server { if (it.getHeader("Range") != "bytes=0-" && busy.incrementAndGet() <= 2) MockResponse().setResponseCode(503) else part(it) }
        assertArrayEquals(data, fetch(s).first)
    }

    @Test fun brokenConnectionsAreTakenUpAgain() {
        val n = AtomicInteger()
        val s = server { r -> part(r).apply { if (n.incrementAndGet() <= 3) socketPolicy = SocketPolicy.DISCONNECT_DURING_RESPONSE_BODY } }
        assertArrayEquals(data, fetch(s).first)
    }

    @Test fun aChangedFileIsNotMixed() {
        val n = AtomicInteger()
        val s = server { r -> if (n.incrementAndGet() == 1) part(r).setSocketPolicy(SocketPolicy.DISCONNECT_DURING_RESPONSE_BODY) else MockResponse().setBody("other") }
        assertThrows(IOException::class.java) { fetch(s) }
    }

    @Test fun errorsAreErrors() {
        assertThrows(IOException::class.java) { fetch(server { MockResponse().setResponseCode(404) }) }
    }

    @Test fun names() {
        Fetch.ending = { if (it == "application/pdf") "pdf" else null }
        fun n(url: String, d: String? = null, m: String? = null) = Fetch.nameFor(url, d, m)
        assertEquals("b.zip", n("https://a.b/x/b.zip?y=1"))
        assertEquals("na ïve.txt", n("https://a.b/", "attachment; filename=\"x.txt\"; filename*=UTF-8''na%20%C3%AFve.txt"))
        assertEquals("report.pdf", n("https://a.b/report", null, "application/pdf"))
        assertEquals("passwd", n("https://a.b/", "attachment; filename=\"../../etc/passwd\""))
        assertEquals("download", n("https://a.b/"))
        assertEquals("a_b.txt", n("https://a.b/", "attachment; filename=a:b.txt"))
        assertEquals("evil_txt.exe", n("https://a.b/", "attachment; filename=\"evil\u202etxt.exe\""))
    }

    // ---- the proxy ----

    private val here = InetAddress.getByAddress(byteArrayOf(127, 0, 0, 1))

    private fun through(look: (String) -> List<InetAddress>): Pair<LocalProxy, OkHttpClient> {
        val dns = object : Dns { override fun lookup(hostname: String) = look(hostname) }
        val p = LocalProxy(dns).apply { start() }
        return p to OkHttpClient.Builder().proxy(Proxy(Proxy.Type.HTTP, InetSocketAddress(here, p.port))).build()
    }

    @Test fun plainPagesGoThrough() {
        val s = server { r -> MockResponse().setBody("${r.method} ${r.path} ${r.getHeader("Host")} ${r.getHeader("Proxy-Connection")} ${r.body.size}") }
        val asked = Collections.synchronizedList(ArrayList<String>())
        val (_, w) = through { asked.add(it); listOf(here) }
        val url = "http://shop.test:${s.port}/a?b=c"
        repeat(30) { assertEquals("GET /a?b=c shop.test:${s.port} null 0", w.newCall(Request.Builder().url(url).build()).execute().body!!.string()) }
        val body = okhttp3.RequestBody.create(null, ByteArray(200_000))
        assertTrue(w.newCall(Request.Builder().url(url).post(body).build()).execute().body!!.string().endsWith(" 200000"))
        assertEquals("shop.test", asked[0])
    }

    @Test fun tunnelsCarryEverythingBothWays() {
        val s = server { r -> MockResponse().setBody(r.body.clone()) }
        val (p, _) = through { listOf(here) }
        // Several at once, each with more than fits into the buffers.
        val all = (1..12).map { n -> Thread {
            Socket(here, p.port).use { c ->
                c.soTimeout = 15000
                c.getOutputStream().write("CONNECT any.test:${s.port} HTTP/1.1\r\nHost: any.test\r\n\r\n".toByteArray())
                val i = c.getInputStream()
                val head = StringBuilder()
                while (!head.endsWith("\r\n\r\n")) head.append(i.read().toChar())
                assertTrue(head.startsWith("HTTP/1.1 200"))
                val send = data.copyOf(700_000 + n)
                val w = Thread { c.getOutputStream().apply { write("POST / HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Length: ${send.size}\r\n\r\n".toByteArray()); write(send) } }
                w.start()
                val back = java.io.ByteArrayOutputStream()
                val buf = ByteArray(9000)
                while (back.size() < send.size) { val k = i.read(buf); if (k < 0) break; back.write(buf, 0, k) }
                w.join()
                val t = back.toByteArray()
                assertArrayEquals(send, t.copyOfRange(LocalProxy.headEnd(t, t.size), t.size).let { b -> if (b.size < send.size) b + i.readNBytes(send.size - b.size) else b })
                ok.incrementAndGet()
            }
        } }
        all.forEach { it.start() }
        all.forEach { it.join(20000) }
        assertEquals(12, ok.get())
    }
    private val ok = AtomicInteger()

    @Test fun theNextAddressIsTried() {
        val s = server { MockResponse().setBody("ok") }
        val (_, w) = through { listOf(InetAddress.getByAddress(byteArrayOf(127, 0, 0, 77)), here) } // nobody listens on the first
        assertEquals("ok", w.newCall(Request.Builder().url("http://two.test:${s.port}/").build()).execute().body!!.string())
    }

    @Test fun unknownNamesFail() {
        val (_, w) = through { throw UnknownHostException(it) }
        assertEquals(502, w.newCall(Request.Builder().url("http://no.test/").build()).execute().code)
    }

    @Test fun requestsAreUnderstood() {
        fun p(s: String) = s.toByteArray().let { LocalProxy.parse(it, LocalProxy.headEnd(it, it.size)) }
        p("CONNECT [::1]:8443 HTTP/1.1\r\nHost: x\r\n\r\n")!!.let { assertTrue(it.tunnel); assertEquals("::1", it.host); assertEquals(8443, it.port) }
        p("GET http://a.b?q=http://c.d/ HTTP/1.1\r\nHost: a.b\r\nProxy-Connection: keep-alive\r\n\r\nrest")!!.let {
            assertEquals("a.b", it.host); assertEquals(80, it.port)
            assertEquals("GET /?q=http://c.d/ HTTP/1.1\r\nHost: a.b\r\nConnection: close\r\n\r\nrest", String(it.first))
        }
        assertTrue(String(p("GET http://a.b:81/c?d=e HTTP/1.1\r\nHost: a.b\r\n\r\n")!!.first).startsWith("GET /c?d=e HTTP/1.1"))
        for (bad in listOf("GET / HTTP/1.1\r\n\r\n", "x\r\n\r\n", "CONNECT a:b HTTP/1.1\r\n\r\n", "GET ftp://a/ HTTP/1.1\r\n\r\n")) assertNull(bad, p(bad))
    }

    @Test fun aConnectionIsUsedOnce() {
        val b = "HTTP/1.1 103 Early Hints\r\nLink: x\r\n\r\nHTTP/1.1 200 OK\r\nConnection: keep-alive\r\nA: b\r\n\r\nbody".toByteArray()
        assertEquals("HTTP/1.1 103 Early Hints\r\nLink: x\r\n\r\nHTTP/1.1 200 OK\r\nConnection: close\r\nA: b\r\n\r\nbody", String(LocalProxy.once(b, b.size)!!))
        for (n in listOf(3, 30, 60)) assertNull(LocalProxy.once(b, n))
        // Two sites behind one proxy never get each other's requests.
        val one = server { MockResponse().setBody("one ${it.path}") }
        val two = server { MockResponse().setBody("two ${it.path}") }
        val (_, w) = through { listOf(here) }
        repeat(5) { for ((s, n) in listOf(one to "one", two to "two")) assertEquals("$n /$it", w.newCall(Request.Builder().url("http://$n.test:${s.port}/$it").build()).execute().body!!.string()) }
        val big = server { MockResponse().setBody(Buffer().write(data)) }
        assertArrayEquals(data, w.newCall(Request.Builder().url("http://big.test:${big.port}/").build()).execute().body!!.bytes())
    }

    @Test fun localNames() {
        for (n in listOf("router", "nas.local", "192.168.1.1", "::1")) assertTrue(n, Names.isLocal(n))
        for (n in listOf("a.com", "1.a.com")) assertFalse(n, Names.isLocal(n))
    }

    // ---- DNS ----

    /** A DNS-over-HTTPS server that knows one name. */
    private fun doh(count: AtomicInteger = AtomicInteger()) = server { r ->
        count.incrementAndGet()
        val q = r.body.readByteArray()
        val host = StringBuilder()
        var i = 12
        while (q[i] > 0) { host.append(String(q, i + 1, q[i].toInt())).append('.'); i += q[i] + 1 }
        val type = q[i + 2].toInt()
        val ask = q.copyOfRange(12, i + 5)
        val ip = when ("$host$type") { "shop.test.1" -> byteArrayOf(127, 0, 0, 1); "ad.test.1" -> ByteArray(4); "six.test.28" -> ByteArray(16).also { it[15] = 1 }; else -> null }
        val b = Buffer().write(q, 0, 2).writeShort(if (ip == null && !host.startsWith("six")) 0x8183 else 0x8180).writeShort(1).writeShort(if (ip == null) 0 else 1).writeInt(0).write(ask)
        if (ip != null) b.writeShort(0xc00c).writeShort(type).writeShort(1).writeInt(60).writeShort(ip.size).write(ip)
        MockResponse().setHeader("Content-Type", "application/dns-message").setBody(b)
    }

    @Test fun namesAreLookedUpAtTheChosenService() {
        val n = AtomicInteger()
        val s = doh(n)
        val names = Names(OkHttpClient()).apply { use(s.url("/dns-query").toString()) }
        assertEquals("127.0.0.1", names.lookup("shop.test")[0].hostAddress)
        names.lookup("shop.test")
        assertEquals(1, n.get()) // the second time from memory
        assertEquals(16, names.lookup("six.test")[0].address.size)
        assertThrows(UnknownHostException::class.java) { names.lookup("ad.test") }
        assertThrows(UnknownHostException::class.java) { names.lookup("gone.test") }
        assertFalse(names.broken)
        s.shutdown()
        assertThrows(UnknownHostException::class.java) { names.lookup("other.test") }
        assertTrue(names.broken)
        names.use("https://no-such-service.invalid/dns-query")
        assertThrows(UnknownHostException::class.java) { names.lookup("other.test") }
        assertTrue(names.broken)
    }
}
