package io.github.yovaraj_collab.blinkr

/** The Rust part: ad filters, wallpapers and the address parser, shared with Blinkr for Windows. See core/src/lib.rs. */
object Core {
    init { System.loadLibrary("blinkr") }

    @JvmStatic external fun open(dir: String): Boolean
    @JvmStatic external fun build(dir: String): Boolean
    @JvmStatic external fun looksRight(list: String): Boolean
    @JvmStatic external fun judge(url: String, page: String, kinds: String, method: String): String?
    @JvmStatic external fun siteScript(host: String): String
    @JvmStatic external fun youtubeScript(): String
    @JvmStatic external fun hideMore(page: String, names: String): String
    @JvmStatic external fun resolve(typed: String, engine: Int): String
    @JvmStatic external fun dohAddress(typed: String): String
    @JvmStatic external fun paint(n: Int, w: Int, h: Int, accent: Int): IntArray
}
