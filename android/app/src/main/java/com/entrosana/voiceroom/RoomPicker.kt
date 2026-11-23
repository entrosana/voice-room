package com.entrosana.voiceroom

import android.app.Activity
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Typeface
import android.graphics.drawable.Drawable
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.LayerDrawable
import android.os.Build
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.TextPaint
import android.text.style.ReplacementSpan
import android.view.View
import android.view.ViewGroup
import android.widget.LinearLayout
import android.widget.PopupWindow
import android.widget.RadioButton
import android.widget.ScrollView
import android.widget.TextView
import androidx.core.graphics.ColorUtils
import androidx.core.view.AccessibilityDelegateCompat
import androidx.core.view.ViewCompat
import androidx.core.view.accessibility.AccessibilityNodeInfoCompat
import kotlin.math.min

/**
 * The room chooser (2.8; Gianson 2026-11-12 about the web page's old list: «make it a dropdown but a
 * good one not such a cheap one», «make it scrollable if its more than 4 rooms», then «in exe and app
 * also»): the web page's drop-down (site/app.js roomOption / fitRooms, style.css .rsel-*), natively.
 * The field shows the chosen room's name, who is in it and its badges; tapping it opens a panel right
 * under it with one option per room (check mark on the chosen one, name, who is in it, badges). At most
 * 4 options are in view, the rest scrolls, with a thin scrollbar and a fade at the bottom while there is
 * more below. Tapping outside or Back closes it; choosing closes it.
 */
class RoomPicker(
    private val act: Activity,
    private val field: View,
    /** The page around it: scrolled up when the panel would not fit under the field (large text). */
    private val page: ScrollView?,
    private val onOpen: () -> Unit,
    private val onChoose: (RoomInfo) -> Unit,
) {
    /** What a room is (not what this caller must type), in the web page's words and hues (.rb). */
    enum class Badge(val hue: Int) {
        PRIVATE(0xFF7FE7F3.toInt()),
        LOCK(0xFF2FB89E.toInt()), // Encrypted, Password
        OPEN(0xFFD9A441.toInt()),
        YOURS(0xFF8F95A1.toInt()),
        UNLISTED(0xFF8F95A1.toInt()),
    }

    companion object {
        private const val IN_VIEW = 4

        fun badgesOf(r: RoomInfo): List<Pair<String, Badge>> {
            val b = mutableListOf<Pair<String, Badge>>()
            when (r.kind) {
                "private" -> {
                    b += T.B_PRIVATE to Badge.PRIVATE
                    b += if (r.e2ee) T.B_ENCRYPTED to Badge.LOCK else T.B_OPEN to Badge.OPEN
                }
                "owner" -> b += if (r.e2ee) T.B_ENCRYPTED to Badge.LOCK else if (r.own) T.B_PASSWORD to Badge.LOCK else T.B_OPEN to Badge.OPEN
                else -> if (r.pw) b += T.B_PASSWORD to Badge.LOCK // the main room, for guests
            }
            if (!r.listed) b += T.B_UNLISTED to Badge.UNLISTED // only its owner sees it in the list (and who has its link)
            if (r.mine) b += T.B_YOURS to Badge.YOURS
            return b
        }

        /** How TalkBack reads a room: "Games, 1 person in it, Password". */
        fun describe(r: RoomInfo): String =
            listOfNotNull(r.name, r.people?.let { T.inIt(it) }, badgesOf(r).joinToString(", ") { it.first }.ifEmpty { null })
                .joinToString(", ")
    }

    private val density = act.resources.displayMetrics.density
    private fun dp(v: Int) = (v * density).toInt()

    private val nameV: TextView = field.findViewById(R.id.rselName)
    private val metaV: TextView = field.findViewById(R.id.rselMeta)
    private val badgesV: TextView = field.findViewById(R.id.rselBadges)
    private val chev: View = field.findViewById(R.id.rselChev)

    private var rooms: List<RoomInfo> = emptyList()
    private var chosenId = RoomInfo.MAIN
    private var popup: PopupWindow? = null
    private var list: LinearLayout? = null
    private var scroller: ScrollView? = null

    val isOpen: Boolean get() = popup?.isShowing == true

    init {
        field.setOnClickListener { if (isOpen) close() else open() }
        ViewCompat.setAccessibilityDelegate(field, object : AccessibilityDelegateCompat() {
            override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfoCompat) {
                super.onInitializeAccessibilityNodeInfo(host, info)
                info.className = "android.widget.Spinner" // TalkBack: a drop-down list
            }
        })
        ViewCompat.setStateDescription(field, "collapsed")
    }

    /** The rooms this caller may choose from and the chosen one; an open panel follows. */
    fun render(rooms: List<RoomInfo>, chosen: RoomInfo) {
        this.rooms = rooms
        chosenId = chosen.id
        bind(chosen, nameV, metaV, badgesV)
        field.contentDescription = "Room, " + describe(chosen)
        if (isOpen) fill()
    }

    fun close() {
        popup?.dismiss()
    }

    private fun open() {
        if (rooms.size < 2 || isOpen || field.width == 0) return
        val content = LinearLayout(act).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(6), dp(6), dp(6), dp(6))
        }
        val border = dp(1)
        // the fade only at the bottom, while there is more below (style.css .rsel-pop.more::after)
        val sv = object : ScrollView(act) {
            override fun getTopFadingEdgeStrength() = 0f
        }.apply {
            setPadding(border, border, border, border)
            isVerticalFadingEdgeEnabled = true
            setFadingEdgeLength(dp(34))
            overScrollMode = View.OVER_SCROLL_NEVER
            isScrollbarFadingEnabled = false
            scrollBarStyle = View.SCROLLBARS_INSIDE_OVERLAY
            if (Build.VERSION.SDK_INT >= 29) verticalScrollbarThumbDrawable = act.getDrawable(R.drawable.rsel_thumb)
            addView(content)
        }
        list = content
        scroller = sv
        // as wide as the field itself: the view is 3dp wider on each side for its glow ring (rsel_field.xml).
        // 2.16: the page may be drawn smaller (FitLayout): then the field is that much smaller on the screen
        // than its own width and height say.
        val k = pageScale()
        val pw = PopupWindow(sv, ((field.width - dp(6)) * k).toInt(), ViewGroup.LayoutParams.WRAP_CONTENT, true).apply {
            setBackgroundDrawable(act.getDrawable(R.drawable.rsel_panel))
            elevation = dp(12).toFloat() // a real shadow
            isOutsideTouchable = true
            setOnDismissListener {
                popup = null
                list = null
                scroller = null
                field.isActivated = false
                chev.rotation = 0f
                ViewCompat.setStateDescription(field, "collapsed")
            }
        }
        popup = pw
        fill()
        field.isActivated = true // cyan border and glow
        chev.rotation = 180f
        ViewCompat.setStateDescription(field, "expanded")
        pw.showAsDropDown(field, (dp(3) * k).toInt(), (dp(3) * k - field.height * (1 - k)).toInt()) // 6dp under the field (its glow ring takes 3dp)
        onOpen()
    }

    /** One option per room; at most 4 in view (measured: one or two lines at large text), the rest scrolls. */
    private fun fill() {
        val content = list ?: return
        val sv = scroller ?: return
        val pw = popup ?: return
        val keep = sv.scrollY
        content.removeAllViews()
        var chosenView: View? = null
        rooms.forEachIndexed { i, r ->
            val v = act.layoutInflater.inflate(R.layout.room_option, content, false)
            val on = r.id == chosenId
            v.isActivated = on // cyan-tinted (rsel_option.xml)
            v.findViewById<View>(R.id.optCheck).visibility = if (on) View.VISIBLE else View.INVISIBLE
            val name = v.findViewById<TextView>(R.id.optName)
            bind(r, name, v.findViewById(R.id.optMeta), v.findViewById(R.id.optBadges))
            name.setTextColor(if (on) 0xFFFFFFFF.toInt() else act.getColor(R.color.ink))
            v.contentDescription = describe(r)
            ViewCompat.setAccessibilityDelegate(v, object : AccessibilityDelegateCompat() {
                override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfoCompat) {
                    super.onInitializeAccessibilityNodeInfo(host, info)
                    info.className = RadioButton::class.java.name // a selectable item with its state
                    info.isCheckable = true
                    info.isChecked = on
                }
            })
            v.setOnClickListener {
                close()
                onChoose(r)
            }
            val lp = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT)
            if (i > 0) lp.topMargin = dp(2)
            content.addView(v, lp)
            if (on) chosenView = v
        }
        val inner = pw.width - sv.paddingLeft - sv.paddingRight
        content.measure(
            View.MeasureSpec.makeMeasureSpec(inner, View.MeasureSpec.EXACTLY),
            View.MeasureSpec.makeMeasureSpec(0, View.MeasureSpec.UNSPECIFIED),
        )
        val h = if (content.childCount <= IN_VIEW) {
            content.measuredHeight
        } else {
            var sum = content.paddingTop + content.paddingBottom
            for (i in 0 until IN_VIEW) {
                val c = content.getChildAt(i)
                sum += c.measuredHeight + (c.layoutParams as ViewGroup.MarginLayoutParams).topMargin
            }
            sum
        }
        val want = min(h + sv.paddingTop + sv.paddingBottom, (act.resources.displayMetrics.heightPixels * 0.7f).toInt())
        // always under the field, never over it: when the screen below is too short, scroll the page up
        // first; if it still is, the panel gets what is there (and scrolls)
        val total = if (pw.isShowing) min(want, maxOf(spaceBelow(), dp(96))) else fitBelow(want)
        if (pw.isShowing) pw.update(pw.width, total) else pw.height = total
        sv.post {
            if (keep > 0) {
                sv.scrollTo(0, keep)
            } else {
                val cv = chosenView ?: return@post
                if (cv.bottom > sv.height - sv.paddingBottom) sv.scrollTo(0, cv.top - content.paddingTop)
            }
        }
    }

    /** Room for the panel between the field and the bottom of the visible window (6dp gap, 8dp margin). */
    private fun spaceBelow(): Int {
        val frame = Rect()
        field.getWindowVisibleDisplayFrame(frame)
        val loc = IntArray(2)
        field.getLocationOnScreen(loc)
        return frame.bottom - (loc[1] + (field.height * pageScale()).toInt()) - dp(3) - dp(8)
    }

    /** How much smaller the page is drawn now (FitLayout, 2.16); 1 = full size. */
    private fun pageScale(): Float = (page?.getChildAt(0) as? FitLayout)?.scale ?: 1f

    private fun fitBelow(want: Int): Int {
        var room = spaceBelow()
        val p = page
        if (want > room && p != null) {
            val child = p.getChildAt(0)
            val canScroll = if (child == null) 0 else child.height - p.height - p.scrollY
            val by = min(want - room, maxOf(canScroll, 0))
            if (by > 0) {
                p.scrollBy(0, by)
                room = spaceBelow()
            }
        }
        return min(want, maxOf(room, dp(96)))
    }

    /** Name, who is in it (a green dot when someone is), badges: in the field and in each option. */
    private fun bind(r: RoomInfo, name: TextView, meta: TextView, badges: TextView) {
        name.text = r.name
        val n = r.people
        meta.visibility = if (n == null) View.GONE else View.VISIBLE
        if (n != null) {
            meta.text = T.inIt(n)
            meta.setTextColor(act.getColor(if (n > 0) R.color.ink2 else R.color.muted))
            meta.setCompoundDrawablesRelativeWithIntrinsicBounds(if (n > 0) busyDot() else null, null, null, null)
        }
        val b = badgesOf(r)
        badges.visibility = if (b.isEmpty()) View.GONE else View.VISIBLE
        badges.text = SpannableStringBuilder().apply {
            b.forEachIndexed { i, (word, kind) ->
                if (i > 0) append("\u200B") // a line may break between two chips (the 4dp gap is the chip's own)
                val start = length
                append(word)
                setSpan(BadgeSpan(kind.hue, density), start, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            }
        }
    }

    /** style.css .rmeta.busy::before: a 7dp green dot with a soft ring. */
    private fun busyDot(): Drawable {
        val c = act.getColor(R.color.verify)
        val halo = GradientDrawable().apply {
            shape = GradientDrawable.OVAL
            setColor((c and 0x00FFFFFF) or (0x33 shl 24))
            setSize(dp(13), dp(13))
        }
        val dot = GradientDrawable().apply {
            shape = GradientDrawable.OVAL
            setColor(c)
        }
        return LayerDrawable(arrayOf(halo, dot)).apply { setLayerInset(1, dp(3), dp(3), dp(3), dp(3)) }
    }
}

/**
 * One badge (style.css .rb, «Make them subtle», Gianson 2026-11-12): a filled, borderless chip. The word in
 * sentence case, sans medium, 0.72 x the room name's size (the TextView's size); text in the hue mixed 64 % with
 * ink-2, the chip in the hue at 11 % (alpha 28), 5dp corners, 0.5 / 0.08 x the text size padding, 4dp to the
 * next chip. A span, so a row of them wraps like the web page's flex row.
 */
class BadgeSpan(private val hue: Int, private val density: Float) : ReplacementSpan() {
    private val ink = ColorUtils.blendARGB(0xFFC6CAD1.toInt(), hue, 0.64f)
    private val fill = ColorUtils.setAlphaComponent(hue, 28)

    private fun textPaint(p: Paint) = TextPaint(p).apply {
        typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
        letterSpacing = 0f
        color = ink
        isAntiAlias = true
    }

    private fun padH(p: Paint) = p.textSize * 0.5f
    private fun padV(p: Paint) = p.textSize * 0.08f
    private fun gap() = 4 * density

    override fun getSize(paint: Paint, text: CharSequence, start: Int, end: Int, fm: Paint.FontMetricsInt?): Int {
        val tp = textPaint(paint)
        if (fm != null) { // the line is as tall as the chip
            val m = tp.fontMetricsInt
            val pv = padV(paint).toInt() + 1
            fm.ascent = m.ascent - pv
            fm.top = m.top - pv
            fm.descent = m.descent + pv
            fm.bottom = m.bottom + pv
        }
        return (tp.measureText(text, start, end) + 2 * padH(paint) + gap()).toInt() + 1
    }

    override fun draw(c: Canvas, text: CharSequence, start: Int, end: Int, x: Float, top: Int, y: Int, bottom: Int, paint: Paint) {
        val tp = textPaint(paint)
        val w = tp.measureText(text, start, end)
        val m = tp.fontMetrics
        val r = RectF(x, y + m.ascent - padV(paint), x + w + 2 * padH(paint), y + m.descent + padV(paint))
        val chip = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.FILL
            color = fill
        }
        c.drawRoundRect(r, 5 * density, 5 * density, chip)
        c.drawText(text, start, end, x + padH(paint), y.toFloat(), tp)
    }
}
