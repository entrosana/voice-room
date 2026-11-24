package com.entrosana.voiceroom

import android.content.Context
import android.util.AttributeSet
import android.view.View
import android.view.ViewGroup
import kotlin.math.ceil
import kotlin.math.min
import kotlin.math.roundToInt

/**
 * The page fits itself to the phone's screen (2.16; owner 2026-11-23: «the screen is scrollable a little.
 * its not necesary it should be», «cant you make it so it automatically adapts to the phones screeen
 * size»). It holds the page's column inside the scroll view.
 *
 * When the column is taller than the room the screen gives it, the whole page is drawn a little smaller,
 * down to [FLOOR] of its size, so that it fits and nothing scrolls. Smaller it lays the column out wider
 * by the same factor, so the page still fills the screen's width and text wraps as it does at that
 * width. Only what is still too tall at [FLOOR] scrolls, as before (many people in a room, a phone on
 * its side). A page that is shorter than the screen is stretched to it as before (the scroll view's
 * fillViewport), at full size.
 *
 * The keyboard does not count as missing room: the page keeps its size while you type and scrolls
 * under the keyboard, it does not shrink each time the keyboard comes up ([keyboard], MainActivity).
 *
 * Nor does a part that folds open on the page ([folding]: Options) count for the size: the page is as
 * large with Options open as with them folded, and scrolls for what they add (owner 2026-11-23: «it
 * zoomes out when i open options. that shouldnt be. keep original view»; 2.17.2). Until 2.17.1 opening Options
 * made the page taller than the screen, so the whole page was drawn smaller at that moment, and larger
 * again when they were folded. Since 2.18 the calls you ring from the room (a line per person, and Hang up)
 * are such a part too: they come and go, and the page keeps its size.
 *
 * Measured on e14's emulator (2026-11-23), the join page before logging in, the tallest the app shows
 * on its own: drawn at 0.90 on a 392 x 850 dp phone (it scrolled 80 dp until 2.15), 0.85 on 360 x 800 dp,
 * 0.96 on 411 x 891 dp, 0.77 on a 16:9 phone of 411 x 731 dp; nothing scrolls on any of them. Logged in,
 * the join page and the room with up to three people fit at full size or close to it.
 *
 * On a wide screen (a tablet, a foldable, a phone on its side) the column stays at a readable 560dp of
 * content, centred, as since 2.10 (owner 2026-11-17: «Make it automatically adapt to the size of the
 * screen»); that was MainActivity's job until 2.15.
 */
class FitLayout @JvmOverloads constructor(ctx: Context, attrs: AttributeSet? = null) : ViewGroup(ctx, attrs) {
    companion object {
        const val FLOOR = 0.75f // never smaller than this: 16sp text is 12sp then, a 54dp button 40dp
    }

    private val maxColumn = (600 * resources.displayMetrics.density).toInt() // 560dp of content + the column's 20dp on each side

    /** How much smaller the page is drawn now: 1 = full size. What sits on the page is that much smaller
     *  on the screen than its own width and height say (RoomPicker, BirdsView). */
    var scale = 1f
        private set

    /** Parts of the page that fold open and shut (Options' body; 2.18 the calls you rang). Their height is left
     *  out when the page's size is chosen: opening one never makes the page smaller. */
    var folding: List<View> = emptyList()
        set(v) {
            if (field != v) {
                field = v
                requestLayout()
            }
        }

    /** How much of the column's height the folding parts take as they were just measured: their own height
     *  and margins (Options' body sits 12dp up into its head and keeps 18dp under it). 0 for one that is shut. */
    private fun unfolded(): Int = folding.sumOf { v ->
        if (v.visibility == View.GONE) 0 else {
            val lp = v.layoutParams as? ViewGroup.MarginLayoutParams
            (v.measuredHeight + (lp?.topMargin ?: 0) + (lp?.bottomMargin ?: 0)).coerceAtLeast(0)
        }
    }

    /** How far the keyboard reaches above the navigation bar, px. */
    var keyboard = 0
        set(v) {
            if (field != v) {
                field = v
                requestLayout()
            }
        }

    private fun exactly(px: Int) = MeasureSpec.makeMeasureSpec(px, MeasureSpec.EXACTLY)

    /** The column's own width when the page is drawn at [s]: the screen's width at that size, at most 560dp of content. */
    private fun columnWidth(w: Int, s: Float) = min(ceil(w / s).toInt(), maxColumn)

    /** How tall the column wants to be at [s]. */
    private fun natural(col: View, w: Int, s: Float): Int {
        col.measure(exactly(columnWidth(w, s)), MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED))
        return col.measuredHeight
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val col = getChildAt(0)
        val w = MeasureSpec.getSize(widthMeasureSpec)
        if (col == null) {
            setMeasuredDimension(w, 0)
            return
        }
        if (MeasureSpec.getMode(heightMeasureSpec) == MeasureSpec.EXACTLY) {
            // the scroll view stretches a page that is shorter than the screen: keep the size just chosen
            val h = MeasureSpec.getSize(heightMeasureSpec)
            col.measure(exactly(columnWidth(w, scale)), exactly(ceil(h / scale).toInt()))
            setMeasuredDimension(w, h)
            return
        }
        // the scroll view asks how tall the page wants to be; the size it passes along is the room it has
        val room = MeasureSpec.getSize(heightMeasureSpec) + keyboard
        // the size is chosen for the page with its folding part shut; with it open the page keeps that
        // size and is as tall as it then is: the scroll view scrolls for the rest
        val s = fitScale(room, FLOOR) { at -> natural(col, w, at) - unfolded() }
        val h = natural(col, w, s)
        scale = s
        setMeasuredDimension(w, ceil(h * s).toInt())
    }

    override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) {
        val col = getChildAt(0) ?: return
        val left = ((r - l - col.measuredWidth * scale) / 2f).roundToInt().coerceAtLeast(0) // centred when narrower than the screen
        col.layout(left, 0, left + col.measuredWidth, col.measuredHeight)
        col.pivotX = 0f
        col.pivotY = 0f
        col.scaleX = scale
        col.scaleY = scale
    }
}


/**
 * How much smaller a page is drawn so that it fits: 1 when it fits as it is, else down to [floor].
 * [room]: how tall the screen's room for the page is (0: not known, no shrinking). [tall]: how tall the
 * page is at a size; drawn smaller it is laid out wider, so it is never taller at a smaller size.
 */
internal fun fitScale(room: Int, floor: Float, tall: (Float) -> Int): Float {
    val h = tall(1f)
    if (room <= 0 || h <= room) return 1f
    // at this size it fits for certain (or the floor is reached)
    val s = (room.toFloat() / h).coerceAtLeast(floor)
    // the wider column may be shorter: then a little less shrinking does it. Taken only if it still fits.
    val s2 = (room.toFloat() / tall(s)).coerceIn(s, 1f)
    return if (s2 > s + 0.004f && tall(s2) * s2 <= room) s2 else s
}
