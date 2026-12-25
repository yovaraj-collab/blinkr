package io.github.yovaraj_collab.blinkr

import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class SiteTest {
    private val said = JSONObject("""{"title":"News - all of today","name":"","color":"#112233","manifest":"https://app.test/m/site.json",
        "icons":[{"src":"https://app.test/f.svg","sizes":"any","type":"image/svg+xml"},{"src":"https://app.test/apple.png","sizes":"","apple":true},{"src":"https://app.test/f.ico","sizes":"16x16 32x32"}]}""")
    private val at = "https://app.test/m/site.json"

    private fun site(json: String, page: String = "https://app.test/news/7?x=1") = About.site(page, said, JSONObject(json), at)

    @Test fun manifest_decides() {
        val s = site("""{"name":"The Long Name","short_name":"Short","start_url":"/start?from=home","scope":"/","display":"standalone","theme_color":"#abc","background_color":"white","orientation":"portrait"}""")
        assertEquals("Short", s.name)
        assertEquals("https://app.test/start?from=home", s.url)
        assertEquals("https://app.test/", s.scope)
        assertEquals("standalone", s.display)
        assertEquals("portrait", s.turn)
        assertEquals(0xffaabbcc.toInt(), s.color)
        assertEquals(0xffffffff.toInt(), s.back)
        assertTrue(s.has("https://www.app.test/anything"))
        assertTrue(s.has("http://app.test/anything"))
        assertFalse(s.has("https://app.test:8443/anything"))
        assertFalse(s.has("https://login.test/"))
    }

    @Test fun without_a_manifest_the_open_page_is_the_app() {
        val s = About.site("https://www.shop.test/a/b?c=1", said, null, "")
        assertEquals("News - all of today", s.name)
        assertEquals("https://www.shop.test/a/b?c=1", s.url)
        assertEquals("standalone", s.display)
        assertTrue(s.has("https://shop.test/z"))
        assertEquals(0xff112233.toInt(), s.color)
        assertFalse(s.has("https://shop.test.evil.test/"))
        assertFalse(s.has("about:blank"))
    }

    @Test fun a_manifest_speaks_only_for_its_own_site() {
        val s = site("""{"name":"Bank","start_url":"https://bank.test/"}""")
        assertEquals("https://app.test/news/7?x=1", s.url)
        assertEquals("News - all of today", s.name)
        val t = site("""{"name":"A","start_url":"/a/b/start","scope":"https://bank.test/"}""")
        assertEquals("https://app.test/a/b/", t.scope)
        assertFalse(t.has("https://app.test/a/"))
        // A scope that leaves the first page out is no use.
        assertEquals("https://app.test/a/b/", site("""{"start_url":"/a/b/start","scope":"/c/"}""").scope)
    }

    @Test fun the_same_site_keeps_its_place() {
        val a = site("""{"name":"A","id":"/x","start_url":"/start?v=1"}""")
        val b = site("""{"name":"B","id":"/x","start_url":"/start?v=2"}""", "https://app.test/other")
        assertEquals(a.id, b.id)
        assertNotEquals(a.id, site("""{"name":"A","start_url":"/start?v=1"}""").id)
    }

    @Test fun odd_manifests_do_no_harm() {
        for (m in listOf("{}", """{"start_url":""}""", """{"start_url":"javascript:alert(1)"}""", """{"start_url":5,"icons":"x","theme_color":{}}""", """{"start_url":"//[","icons":[1,null,{"src":"data:image/png;base64,AA"},{}]}""")) {
            val s = site(m)
            assertTrue(m, s.url.startsWith("https://app.test/"))
            assertTrue(m, s.has(s.url))
            assertTrue(m, s.name.isNotEmpty())
            assertTrue(m, About.pics("https://app.test/", said, JSONObject(m), at).all { isWebAddress(it.url) })
        }
        assertEquals("minimal-ui", site("""{"start_url":"/","display":"browser"}""").display)
    }

    private fun isWebAddress(s: String) = s.startsWith("https://")

    @Test fun the_best_picture_first() {
        val m = JSONObject("""{"icons":[{"src":"a48.png","sizes":"48x48"},{"src":"a512.png","sizes":"512x512"},{"src":"cut.png","sizes":"192x192","purpose":"maskable"},{"src":"one.png","sizes":"512x512","purpose":"monochrome"},{"src":"v.svg","sizes":"any"}]}""")
        val p = About.pics("https://app.test/", said, m, at)
        assertEquals(listOf("m/cut.png", "m/a512.png", "apple.png", "m/v.svg", "f.svg", "apple-touch-icon.png", "m/a48.png", "f.ico", "favicon.ico"), p.map { it.url.removePrefix("https://app.test/") })
        assertTrue(p[0].whole)
        assertFalse(p[1].whole)
    }

    /** As google.com, m.youtube.com and hub.docker.com had them on 25 December 2026. */
    @Test fun pictures_without_a_size_are_tried() {
        fun pics(icons: String) = About.pics("https://app.test/", JSONObject("""{"icons":[$icons]}"""), null, "").map { it.url.removePrefix("https://app.test") }
        assertEquals(listOf("/apple-touch-icon.png", "/gsa_android_144dp.png", "/favicon.ico"), pics("""{"src":"https://app.test/gsa_android_144dp.png","sizes":""}"""))
        assertEquals(listOf("/apple-touch-icon.png", "/static/favicon.ico", "/favicon.ico"), pics("""{"src":"https://app.test/static/favicon.ico","sizes":"16x16"}"""))
        assertEquals("data:image/png;base64,AAAA", pics("""{"src":"data:image/png;base64,AAAA","sizes":"48x48"}""")[1])
        assertEquals(2, pics("""{"src":"javascript:1","sizes":"48x48"},{"src":"https://app.test/dot.png","sizes":"8x8"}""").size)
    }

    @Test fun colours() {
        assertEquals(0xff010203.toInt(), About.color("rgb(1, 2, 3)"))
        assertEquals(0xff010203.toInt(), About.color("rgba(1,2,3,0.5)"))
        assertEquals(0xff102030.toInt(), About.color(" #10203040 "))
        assertEquals(0xff000000.toInt(), About.color("Black"))
        for (x in listOf("", "transparent", "#12", "var(--x)", "rgb(1,2)")) assertEquals(x, 0, About.color(x))
    }
}
