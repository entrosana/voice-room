package com.entrosana.voiceroom

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.os.SystemClock
import android.view.View
import androidx.core.graphics.PathParser
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.ln
import kotlin.math.sin

/**
 * The birds of whoever whistles (2.15, an Easter egg; the web page's birds.js and style.css .bird, heard
 * by Whistle.kt). A bird is a small filled silhouette seen from the side (owner 2026-11-23, with a picture
 * of a flock against the sky: «should be more in this style with flapping wings»): body, head and tail,
 * and two long wings that beat. A whistle's birds leave the ring one after the other and fly off together,
 * all the same way, up and towards the far side of the screen, in two loose lines that drift apart; they
 * get smaller with the distance and fade. The higher the whistle, the steeper the flock climbs.
 *
 * This view lies over the whole screen, draws only while birds are in the air and takes no touches.
 */
class BirdsView(ctx: Context) : View(ctx) {
    companion object {
        const val GAP = 150L // ms between two birds of one whistle
        private const val MAX = 22 // birds in the air per person

        // the web page's three SVG paths, in a 32 x 30 box, the bird facing right
        private const val BODY = "M7.5 17L5.8 14.7L11 15.2C13.6 13.8 17.6 13.4 20.6 14.1C21.9 13 24 12.9 25.2 14L28.2 15.2L25.4 16.1C24.6 17.3 22.8 17.8 21.2 17.3C18.2 18.6 13.8 18.4 11 17.3Z"
        private const val WING_FAR = "M17 14.5C18 10 20.6 5.4 24.8 1.8C24.9 6.4 23.6 11 21.6 14.4Z"
        private const val WING = "M13.6 14.9C12.6 10.4 9.6 4.8 4.4 0.6C11.4 2.6 17.8 8.4 20 14.5Z"
        private const val SHOULDER = 15.4f // the wings beat about this line: up above the body, then down below it
    }

    private class Bird(
        val who: String, val t0: Long, val dur: Float,
        val cx: Float, val cy: Float, val r0: Float, val ux: Float, val uy: Float, val dir: Float, val far: Float,
        val apart: Float, val sway: Float, val turns: Float, val lift: Float, val size: Float, val tilt: Float,
        val flap: Float, val lag: Float, val pale: Boolean,
    )

    private val dp = resources.displayMetrics.density
    private val seal = ctx.getColor(R.color.seal)
    private val seal2 = ctx.getColor(R.color.seal2)
    private val birds = ArrayList<Bird>()
    private val body = PathParser.createPathFromPathData(BODY)
    private val wingFar = PathParser.createPathFromPathData(WING_FAR)
    private val wing = PathParser.createPathFromPathData(WING)
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val from = IntArray(2)
    private val here = IntArray(2)

    init {
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
        isClickable = false
        isFocusable = false
    }

    /** How much smaller [v] is on the screen than its own size says: the page may be drawn smaller (FitLayout, 2.16). */
    private fun shrunk(v: View): Float {
        var s = 1f
        var p: Any? = v
        while (p is View) {
            s *= p.scaleX
            p = p.parent
        }
        return s
    }

    /** Which way a flock out of [ring] flies: 1 to the right, -1 to the left, towards the side with more room. */
    fun side(ring: View): Float {
        ring.getLocationInWindow(from)
        getLocationInWindow(here)
        return if (from[0] - here[0] + ring.width * shrunk(ring) / 2f < width * 0.6f) 1f else -1f
    }

    /** A bird out of [ring], the avatar of [who], for a whistle at [hz]: flying to [dir] (see [side]) in
     *  the flock's line [lane] (1 or -1, in turn), [delay] ms later. None when the phone has animations
     *  switched off. */
    fun fly(ring: View, who: String, hz: Float, dir: Float, lane: Int, delay: Long) {
        if (!ValueAnimator.areAnimatorsEnabled()) return
        if (width == 0 || !ring.isShown || birds.count { it.who == who } >= MAX) return
        ring.getLocationInWindow(from)
        getLocationInWindow(here)
        val k = shrunk(ring)
        val cx = from[0] - here[0] + ring.width * k / 2f
        val cy = from[1] - here[1] + ring.height * k / 2f
        if (cy < 0f || cy > height) return // their row is out of sight
        val high = (ln(hz / Whistle.F_LO) / ln(Whistle.F_HI / Whistle.F_LO)).coerceIn(0f, 1f) // 0 a low whistle .. 1 a high one
        val a = 0.45f + 0.5f * high + lane * 0.11f + (rnd() - 0.5f) * 0.1f // rad above level: 26 to 54 degrees, the lines 12 apart
        val room = (if (dir > 0f) width - cx else cx) / cos(a) - 30 * dp // as far as the screen's edge
        birds += Bird(
            who, SystemClock.uptimeMillis() + delay, 2600f + 800f * rnd(),
            cx, cy, 24f * dp * k, dir * cos(a), -sin(a), dir, room.coerceIn(200 * dp, 460 * dp) * (0.8f + 0.3f * rnd()),
            lane * (5f + 9f * rnd()) * dp, (1.5f + 2f * rnd()) * dp * (if (rnd() < 0.5f) -1f else 1f), 1f + rnd(),
            (10f + 22f * rnd()) * dp, 0.75f + 0.45f * rnd(), -dir * a * 0.6f * 180f / PI.toFloat(), // nose up, a little less than its path
            0.11f + 0.06f * rnd(), 0.3f * rnd(), rnd() < 0.3f,
        )
        postInvalidateOnAnimation()
    }

    private fun rnd() = Math.random().toFloat()

    /** Where a wing is in its beat: 1 raised .. -0.8 lowered, [flap] s each way, eased at both ends. */
    private fun beat(seconds: Float, flap: Float): Float {
        var u = (seconds / flap) % 2f
        if (u > 1f) u = 2f - u
        u = u * u * (3f - 2f * u)
        return 1f - 1.8f * u
    }

    override fun onDraw(c: Canvas) {
        if (birds.isEmpty()) return
        val now = SystemClock.uptimeMillis()
        val it = birds.iterator()
        while (it.hasNext()) {
            val b = it.next()
            val u = (now - b.t0) / b.dur
            if (u >= 1f) {
                it.remove()
                continue
            }
            if (u < 0f) continue // the second of a whistle's first two leaves a moment later
            val t = 0.75f * u + 0.25f * (1f - (1f - u) * (1f - u)) // out of the ring briskly, then steady
            val d = b.r0 + b.far * t // it starts on the ring (RingView: the avatar is 21dp, the ring 23.5dp)
            val s = (b.apart + sin(t * b.turns * 2f * PI.toFloat()) * b.sway) * t // its line drifts off the other
            val x = b.cx + b.ux * d - b.uy * s * b.dir
            val y = b.cy + b.uy * d + b.ux * s * b.dir - b.lift * t * t // it keeps climbing: the path bends upward
            val grow = b.size * (if (t < 0.05f) 0.35f + 13f * t else 1f - 0.55f * (t - 0.05f)) // small in the distance
            val alpha = if (t < 0.03f) t / 0.03f else if (t > 0.72f) (1f - t) / 0.28f else 1f // fully there within about 0.1 s
            val age = (now - b.t0) / 1000f + b.lag
            fill.color = if (b.pale) seal2 else seal
            fill.alpha = (255 * alpha).toInt()
            val k = grow * dp * 24f / 32f // 24dp wide at full size, as on the web page
            c.save()
            c.translate(x, y)
            c.rotate(b.tilt)
            c.scale(b.dir * k, k)
            c.translate(-16f, -15f)
            c.save()
            c.scale(1f, beat(age + 0.03f, b.flap), 0f, SHOULDER) // the far wing a touch ahead
            c.drawPath(wingFar, fill)
            c.restore()
            c.save()
            c.scale(1f, beat(age, b.flap), 0f, SHOULDER)
            c.drawPath(wing, fill)
            c.restore()
            c.drawPath(body, fill)
            c.restore()
        }
        if (birds.isNotEmpty()) postInvalidateOnAnimation()
    }
}
