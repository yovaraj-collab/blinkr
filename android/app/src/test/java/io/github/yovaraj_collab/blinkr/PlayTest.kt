package io.github.yovaraj_collab.blinkr

import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class PlayTest {
    private fun sound(s: String) = Sound(JSONObject(s), null, 0)

    @Test fun a_page_says_what_it_plays() {
        val s = sound("""{"on":true,"title":" A  song\n","artist":"Someone","art":"https://a.test/x.jpg","at":12.5,"length":200,"rate":1.5,"next":true}""")
        assertTrue(s.on)
        assertEquals("A song", s.title)
        assertEquals("Someone", s.artist)
        assertEquals("https://a.test/x.jpg", s.art)
        assertEquals(12.5, s.at, 0.0)
        assertEquals(200.0, s.length, 0.0)
        assertEquals(1.5, s.rate, 0.0)
        assertTrue(s.next)
        assertFalse(s.prev)
    }

    @Test fun odd_words_do_no_harm() {
        val s = sound("""{"on":"x","title":"${"a".repeat(9000)}","art":"file:///data/x","at":-4,"length":"many","rate":1e9,"next":5}""")
        assertFalse(s.on)
        assertEquals(200, s.title.length)
        assertEquals("", s.art)
        assertEquals(0.0, s.at, 0.0)
        assertEquals(0.0, s.length, 0.0)
        assertEquals(1.0, s.rate, 0.0)
        assertFalse(s.next)
        assertEquals("", sound("{}").title)
    }
}
