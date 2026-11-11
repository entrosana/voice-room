package com.entrosana.voiceroom

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.util.AttributeSet
import android.view.View
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin

/**
 * The Voice Room ring (index.php's SVG, 64 x 64 units). In the room it talks
 * with whoever is talking: per band the loudest unmuted voice drives the bars,
 * the core swells and the outer ring turns (app.js drawLogo()). Outside the
 * room it is the static logo.
 */
class LogoView @JvmOverloads constructor(ctx: Context, attrs: AttributeSet? = null) : View(ctx, attrs) {
    companion object {
        private const val HALF = 22 // bars per side
        private const val R0 = 18.5f
        private const val BASE = 1.2f
        private const val AMP = 6.3f
    }

    private val env = FloatArray(HALF)
    private val shape = FloatArray(HALF)
    private val band = IntArray(HALF)
    private val cosA = FloatArray(HALF * 2)
    private val sinA = FloatArray(HALF * 2)

    init {
        for (k in 0 until HALF) {
            val u = (k + 0.5) / HALF
            shape[k] = (0.55 * abs(sin(0.55 * k + 0.3)) + 0.45 * abs(sin(1.35 * k + 1.1))).toFloat()
            env[k] = sin(PI * u).pow(0.6).toFloat()
            band[k] = (abs(u - 0.5) * 2 * (Meter.HALF - 1)).roundToInt() // sides = low voice, top/bottom = highs
            val d1 = Math.toRadians(-90 + u * 180)
            val d2 = Math.toRadians(270 - u * 180)
            cosA[2 * k] = cos(d1).toFloat(); sinA[2 * k] = sin(d1).toFloat()
            cosA[2 * k + 1] = cos(d2).toFloat(); sinA[2 * k + 1] = sin(d2).toFloat()
        }
    }

    private val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE; strokeCap = Paint.Cap.ROUND; color = ctx.getColor(R.color.seal)
    }
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL; color = ctx.getColor(R.color.seal) }
    private val outer = RectF(2f, 2f, 62f, 62f)
    private val inner = RectF(32 - 11.5f, 32 - 11.5f, 32 + 11.5f, 32 + 11.5f)
    private val roomLvl = FloatArray(Meter.HALF)
    private var live = false
    private var avg = 0f
    private var spin = 0f

    /** In the room, ~30 times a second: per band the loudest unmuted voice. */
    fun feed(levels: FloatArray, average: Float) {
        System.arraycopy(levels, 0, roomLvl, 0, roomLvl.size)
        avg = average
        live = true
        spin = (spin + avg * 0.8f) % 360f // ~15 deg/s at a normal speaking level
        invalidate()
    }

    fun rest() {
        if (!live && avg == 0f) return
        live = false
        avg = 0f
        spin = 0f
        roomLvl.fill(0f)
        invalidate()
    }

    override fun onDraw(c: Canvas) {
        val s = min(width, height) / 64f
        c.save()
        c.translate((width - 64 * s) / 2, (height - 64 * s) / 2)
        c.scale(s, s)

        // outer broken ring: three 96-degree arcs
        stroke.strokeWidth = 1.3f
        stroke.alpha = 153
        c.save()
        c.rotate(spin, 32f, 32f)
        for (start in floatArrayOf(-78f, 42f, 162f)) c.drawArc(outer, start, 96f, false, stroke)
        c.restore()

        // the voice bars
        stroke.strokeWidth = 1.6f
        stroke.alpha = 255
        for (k in 0 until HALF) {
            val len = if (live) BASE + AMP * env[k] * min(1f, max(0.3f * shape[k], roomLvl[band[k]] * 1.15f))
            else BASE + AMP * env[k] * shape[k]
            for (m in 0..1) {
                val co = cosA[2 * k + m]
                val si = sinA[2 * k + m]
                c.drawLine(32 + R0 * co, 32 + R0 * si, 32 + (R0 + len) * co, 32 + (R0 + len) * si, stroke)
            }
        }

        // ring, dashed inner ring (2 on, 2.2 off), halo, core
        stroke.strokeWidth = 1.5f
        c.drawCircle(32f, 32f, 15.5f, stroke)
        stroke.strokeWidth = 0.8f
        stroke.alpha = 115
        val circ = (2 * PI * 11.5).toFloat()
        var at = 0f
        while (at < circ) {
            val len = min(2f, circ - at)
            c.drawArc(inner, at / circ * 360f, len / circ * 360f, false, stroke)
            at += 4.2f
        }
        fill.alpha = (min(1f, 0.18f + avg * 0.55f) * 255).toInt()
        c.drawCircle(32f, 32f, 8.5f + avg * 5f, fill)
        fill.alpha = 255
        c.drawCircle(32f, 32f, 6.5f + avg * 2f, fill)
        c.restore()
    }
}
