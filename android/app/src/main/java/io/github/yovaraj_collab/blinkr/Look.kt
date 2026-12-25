package io.github.yovaraj_collab.blinkr

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.Typeface
import android.graphics.drawable.Drawable
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView

/** Name, colour on dark, colour on light. The same as on Windows. */
val ACCENTS = listOf(
    Triple("Lagoon", 0x54c7b4, 0x0f7f70), Triple("Harbor", 0x6fb1f2, 0x1d66ad), Triple("Buoy", 0xf28a6f, 0xb8452a),
    Triple("Lamp", 0xe6b455, 0x8a5f06), Triple("Heather", 0xb59cf0, 0x6a4bb8), Triple("Rose", 0xf387ad, 0xb02c62),
    Triple("Fern", 0x86cf7c, 0x2f7a30), Triple("Lime", 0xc3d65a, 0x62700c), Triple("Ice", 0x74d3ec, 0x0c7390),
    Triple("Orchid", 0xe08bea, 0x9333a3), Triple("Clay", 0xd3a07c, 0x8a5330), Triple("Slate", 0xa9b7c4, 0x4c5c6b),
)

/** In the order of `WALLS` in core/src/scene.rs. The first and the last have no picture. */
val WALLS = listOf("Tide", "Dusk", "Stargaze", "Moon dunes", "Reef", "Ink", "Chola empire", "Plain")
const val TIDE = 0
fun painted(n: Int) = n in 1 until WALLS.size - 1

class Look(val dark: Boolean, private: Boolean, accent: Int) {
    private fun c(rgb: Int) = rgb or (0xff shl 24)
    val bar = c(if (dark) (if (private) 0x1a1624 else 0x10181c) else if (private) 0xdcd6ea else 0xdfe7e8)
    val page = c(if (dark) (if (private) 0x201b2c else 0x151f24) else if (private) 0xf1eef7 else 0xf3f6f6)
    val field = c(if (dark) (if (private) 0x2b253a else 0x1f2b31) else 0xffffff)
    val line = c(if (dark) (if (private) 0x352e46 else 0x26343b) else if (private) 0xcdc6de else 0xcfd9db)
    val text = c(if (dark) (if (private) 0xefecf5 else 0xe9eff0) else if (private) 0x211a30 else 0x182428)
    val dim = c(if (dark) (if (private) 0xa59db8 else 0x93a3aa) else if (private) 0x625878 else 0x57676d)
    val accent = ACCENTS[accent.coerceIn(ACCENTS.indices)].let { c(if (dark) it.second else it.third) }
    val onAccent = c(if (dark) 0x0b1518 else 0xffffff)
    val warn = c(if (dark) 0xf28a6f else 0xb8452a)
}

fun mix(a: Int, b: Int, t: Float): Int {
    fun one(s: Int) = ((a shr s and 255) + ((b shr s and 255) - (a shr s and 255)) * t).toInt()
    return Color.rgb(one(16), one(8), one(0))
}

/** Stroke paths on a 24 by 24 grid, as in gfx.rs of Blinkr for Windows. M/L move and line, C curve, O circle, Z close, F filled. */
object Icons {
    const val BACK = "M 19 12 L 5 12 M 11 6 L 5 12 L 11 18"
    const val FORWARD = "M 5 12 L 19 12 M 13 6 L 19 12 L 13 18"
    const val RELOAD = "M 19 12 C 19 15.9 15.9 19 12 19 C 8.1 19 5 15.9 5 12 C 5 8.1 8.1 5 12 5 C 14.4 5 16.5 6.2 18 8 M 18.4 4 L 18.4 8.4 L 14 8.4"
    const val CLOSE = "M 6.5 6.5 L 17.5 17.5 M 17.5 6.5 L 6.5 17.5"
    const val HOME = "M 4 11 L 12 4.5 L 20 11 M 6.5 9.5 L 6.5 19 L 17.5 19 L 17.5 9.5"
    const val STAR = "M 12 4 L 14.4 9.2 L 20 9.9 L 15.9 13.8 L 17 19.4 L 12 16.6 L 7 19.4 L 8.1 13.8 L 4 9.9 L 9.6 9.2 Z"
    const val STAR_FULL = "F $STAR"
    const val MENU = "M 5 8 L 19 8 M 5 12 L 19 12 M 5 16 L 19 16"
    const val PLUS = "M 12 5.5 L 12 18.5 M 5.5 12 L 18.5 12"
    const val SEARCH = "O 11 11 5.5 M 15 15 L 19 19"
    const val LOCK = "M 6.5 11 L 17.5 11 L 17.5 19 L 6.5 19 Z M 8.8 11 L 8.8 8.5 C 8.8 4.2 15.2 4.2 15.2 8.5 L 15.2 11"
    const val OPEN = "M 6.5 11 L 17.5 11 L 17.5 19 L 6.5 19 Z M 8.8 11 L 8.8 7.5 C 8.8 3.4 14.6 3.4 15.2 7"
    const val CLOCK = "O 12 12 7.5 M 12 7.8 L 12 12 L 15 14"
    const val DOWNLOAD = "M 12 4.5 L 12 15 M 7.5 10.8 L 12 15.2 L 16.5 10.8 M 5 19 L 19 19"
    const val GEAR = "M 4 8 L 9 8 M 13.5 8 L 20 8 O 11.2 8 2.2 M 4 16 L 11 16 M 15.5 16 L 20 16 O 13.2 16 2.2"
    const val MOON = "M 18.5 14.2 C 13.5 16 8 11 9.8 5.5 C 6 7 4.6 11.5 6.6 15 C 9 19.4 16 19.4 18.5 14.2 Z"
    const val GLOBE = "O 12 12 7.5 M 4.5 12 L 19.5 12 M 12 4.5 C 7.6 8.6 7.6 15.4 12 19.5 M 12 4.5 C 16.4 8.6 16.4 15.4 12 19.5"
    const val CHECK = "M 5.5 12.5 L 10 17 L 18.5 7.5"
    const val SHIELD = "M 12 4 L 18.5 6.4 L 18.5 11.5 C 18.5 15.6 15.8 18.4 12 20 C 8.2 18.4 5.5 15.6 5.5 11.5 L 5.5 6.4 Z"
    const val TIMER = "O 12 13 6.5 M 12 9.5 L 12 13 L 14.5 13 M 10 3.8 L 14 3.8 M 12 3.8 L 12 6.4"
    const val PICTURE = "M 4.5 6 L 19.5 6 L 19.5 18 L 4.5 18 Z M 4.5 15.5 L 9.5 11 L 13 14.4 L 15.4 12.4 L 19.5 15.8 O 15.4 9.2 1"
    const val INFO = "O 12 12 7.5 M 12 11.4 L 12 15.8 M 12 8.4 L 12 8.5"
    const val MARK = "M 7 4.5 L 17 4.5 L 17 19.5 L 12 15.6 L 7 19.5 Z"
    const val SHARE = "O 17 6 2.2 O 7 12 2.2 O 17 18 2.2 M 9 10.9 L 15 7.1 M 9 13.1 L 15 16.9"
    const val BOOK = "M 12 7 C 9.6 5.4 7 5.2 4.5 5.8 L 4.5 17.6 C 7 17 9.6 17.2 12 18.8 C 14.4 17.2 17 17 19.5 17.6 L 19.5 5.8 C 17 5.2 14.4 5.4 12 7 L 12 18.8"
    const val DESK = "M 4 5.5 L 20 5.5 L 20 16 L 4 16 Z M 9 19.5 L 15 19.5 M 12 16 L 12 19.5"
    const val INSTALL = "M 13 3.5 L 7 3.5 L 7 20.5 L 17 20.5 L 17 14 M 11 17.6 L 13 17.6 M 17 3.5 L 17 10.5 M 13.8 7.6 L 17 10.8 L 20.2 7.6"
    const val OPEN_IN = "M 13.5 5 L 19 5 L 19 10.5 M 19 5 L 11 13 M 10 6 L 5 6 L 5 19 L 18 19 L 18 14"
    const val UP = "M 6 14.5 L 12 8.5 L 18 14.5"
    const val DOWN = "M 6 9.5 L 12 15.5 L 18 9.5"
    const val TABS = "M 6 6 L 18 6 L 18 18 L 6 18 Z"
}

class Icon(private val shape: String, private val color: Int, private val px: Int) : Drawable() {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        this.color = this@Icon.color
        strokeWidth = 1.7f
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
        style = if (shape.startsWith("F ")) Paint.Style.FILL_AND_STROKE else Paint.Style.STROKE
    }
    private val path = Path().apply {
        val w = shape.removePrefix("F ").split(' ').iterator()
        fun n() = w.next().toFloat()
        while (w.hasNext()) when (w.next()) {
            "M" -> moveTo(n(), n())
            "L" -> lineTo(n(), n())
            "C" -> cubicTo(n(), n(), n(), n(), n(), n())
            "O" -> addCircle(n(), n(), n(), Path.Direction.CW)
            "Z" -> close()
        }
    }

    override fun draw(canvas: Canvas) {
        val s = minOf(bounds.width(), bounds.height()) / 24f
        canvas.save()
        canvas.translate(bounds.exactCenterX() - 12 * s, bounds.exactCenterY() - 12 * s)
        canvas.scale(s, s)
        canvas.drawPath(path, paint)
        canvas.restore()
    }

    override fun getIntrinsicWidth() = px
    override fun getIntrinsicHeight() = px
    override fun setAlpha(alpha: Int) { paint.alpha = alpha }
    override fun setColorFilter(filter: ColorFilter?) { paint.colorFilter = filter }
    @Deprecated("Deprecated in Java") override fun getOpacity() = PixelFormat.TRANSLUCENT
}

// ---- small helpers to build views ----

const val FILL = ViewGroup.LayoutParams.MATCH_PARENT
const val WRAP = ViewGroup.LayoutParams.WRAP_CONTENT

fun Context.dp(v: Int): Int = (v * resources.displayMetrics.density + 0.5f).toInt()
fun View.dp(v: Int): Int = context.dp(v)
fun View.pad(x: Int, y: Int) = setPadding(dp(x), dp(y), dp(x), dp(y))

fun Context.row(vararg v: View) = LinearLayout(this).apply { gravity = Gravity.CENTER_VERTICAL; v.forEach { addView(it) } }
fun Context.column(vararg v: View) = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; v.forEach { addView(it) } }

fun <V : View> V.at(w: Int, h: Int, weight: Float = 0f, left: Int = 0, top: Int = 0, right: Int = 0, bottom: Int = 0): V {
    fun size(v: Int) = if (v > 0) dp(v) else v
    layoutParams = LinearLayout.LayoutParams(size(w), size(h), weight).apply { setMargins(dp(left), dp(top), dp(right), dp(bottom)) }
    return this
}

fun Context.label(text: CharSequence, size: Float, color: Int, bold: Boolean = false, lines: Int = 1) = TextView(this).apply {
    this.text = text
    textSize = size
    setTextColor(color)
    if (bold) typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
    if (lines > 0) {
        maxLines = lines
        ellipsize = TextUtils.TruncateAt.END
    }
}

fun shape(color: Int, radius: Float, line: Int = 0, width: Int = 0) = GradientDrawable().apply {
    setColor(color)
    cornerRadius = radius
    if (width > 0) setStroke(width, line)
}

/** A round-cornered background that answers to a touch. */
fun View.pressable(look: Look, color: Int, radius: Int, line: Int = 0, width: Int = 0) {
    val r = dp(radius).toFloat()
    val wave = ColorStateList.valueOf(look.text and 0xffffff or (0x26 shl 24))
    background = RippleDrawable(wave, shape(color, r, line, width), shape(Color.WHITE, r))
}

fun Context.iconButton(look: Look, icon: String, about: String, color: Int = look.text, click: (View) -> Unit) = ImageView(this).apply {
    setImageDrawable(Icon(icon, color, dp(24)))
    scaleType = ImageView.ScaleType.CENTER
    contentDescription = about
    tooltipText = about
    pressable(look, Color.TRANSPARENT, 24)
    setOnClickListener(click)
}

fun Context.pill(look: Look, text: String, main: Boolean = false, click: (View) -> Unit) = label(text, 14f, if (main) look.onAccent else look.text, true).apply {
    gravity = Gravity.CENTER
    minHeight = dp(44)
    minWidth = dp(64)
    pad(18, 8)
    pressable(look, if (main) look.accent else look.field, 12, look.line, if (main) 0 else maxOf(1, dp(1)))
    setOnClickListener(click)
}
