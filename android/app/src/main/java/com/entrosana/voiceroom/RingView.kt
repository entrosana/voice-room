package com.entrosana.voiceroom

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Typeface
import android.util.AttributeSet
import android.util.TypedValue
import android.view.View
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.min
import kotlin.math.sin

/**
 * A person's avatar with the ring of frequency bars around it (app.js draw()):
 * a quiet line at rest, brighter and with bars when they talk, warm when muted.
 */
class RingView @JvmOverloads constructor(ctx: Context, attrs: AttributeSet? = null) : View(ctx, attrs) {
    private val dp = resources.displayMetrics.density
    private val seal = ctx.getColor(R.color.seal)
    private val warn = ctx.getColor(R.color.warn)
    private val line2 = 0xFF525C70.toInt()

    private val avFill = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFF24404C.toInt() } // seal 14 % on surface
    private val avLine = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE; strokeWidth = dp; color = 0x472BD4E8
    }
    private val text = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = ctx.getColor(R.color.seal2)
        textAlign = Paint.Align.CENTER
        textSize = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, 15f, resources.displayMetrics)
        typeface = Typeface.create(Typeface.MONOSPACE, Typeface.BOLD)
    }
    private val ring = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeWidth = dp }
    private val bars = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE; strokeCap = Paint.Cap.ROUND; strokeWidth = 1.7f * dp; color = seal
    }
    private val glow = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE; strokeCap = Paint.Cap.ROUND; strokeWidth = 4.5f * dp; color = seal
    }

    // the bar directions: top to bottom on the right, mirrored on the left
    private val cosA = FloatArray(Meter.HALF * 2)
    private val sinA = FloatArray(Meter.HALF * 2)

    init {
        for (k in 0 until Meter.HALF) {
            val a = -PI / 2 + ((k + 0.5) / Meter.HALF) * PI
            cosA[2 * k] = cos(a).toFloat(); sinA[2 * k] = sin(a).toFloat()
            cosA[2 * k + 1] = cos(PI - a).toFloat(); sinA[2 * k + 1] = sin(PI - a).toFloat()
        }
    }

    private var initials = ""
    private var muted = false
    private var lvl: FloatArray? = null
    private var avg = 0f

    fun show(initials: String, muted: Boolean, meter: Meter?) {
        this.initials = initials
        this.muted = muted
        lvl = meter?.lvl
        avg = if (muted) 0f else meter?.avg ?: 0f
        invalidate()
    }

    override fun onDraw(c: Canvas) {
        val cx = width / 2f
        val cy = height / 2f
        val a = if (muted) 140 else 255
        avFill.alpha = a
        avLine.alpha = 0x47 * a / 255
        text.alpha = a
        c.drawCircle(cx, cy, 21 * dp, avFill)
        c.drawCircle(cx, cy, 21 * dp - dp / 2, avLine)
        val fm = text.fontMetrics
        c.drawText(initials, cx, cy - (fm.ascent + fm.descent) / 2, text)

        val rr = 23.5f * dp
        ring.color = if (muted) warn else if (avg > 0.02f) seal else line2
        ring.alpha = if (muted) 140 else (255 * min(1f, 0.45f + avg * 2)).toInt()
        c.drawCircle(cx, cy, rr, ring)

        val l = lvl ?: return
        if (muted) return
        val strength = min(1f, 0.35f + avg * 2.2f)
        glow.alpha = (255 * strength * min(0.35f, 0.08f + avg * 0.6f)).toInt()
        bars.alpha = (255 * strength).toInt()
        val r0 = rr + 2 * dp
        for (p in arrayOf(glow, bars)) {
            for (k in 0 until Meter.HALF) {
                val len = (0.6f + l[k] * 7f) * dp
                for (m in 0..1) {
                    val co = cosA[2 * k + m]
                    val si = sinA[2 * k + m]
                    c.drawLine(cx + co * r0, cy + si * r0, cx + co * (r0 + len), cy + si * (r0 + len), p)
                }
            }
        }
    }
}
