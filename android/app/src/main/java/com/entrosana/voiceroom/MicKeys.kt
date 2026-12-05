package com.entrosana.voiceroom

/**
 * The room's keys with a keyboard attached (owner 2026-11-24: «keyboard shortcuts push to talk»,
 * then «Also for the android version»), as on the web page (site/app.js, "keys"): M mutes and
 * unmutes; while you are muted, the space bar talks for as long as it is held.
 *
 * Whose key it is, as on the page: where you type, every key is the field's. Not together with
 * Ctrl, Alt or the Search / Windows key: those are the system's. A button takes the space bar only
 * when the keyboard was walked to it (Tab, the arrow keys); M was never a button's key.
 *
 * That last rule needs saying on Android: the first key pressed after a touch makes the system give
 * the keyboard to some button by itself (it leaves "touch mode"), before the app sees the key. Left
 * to the views, a space bar pressed to talk would press that button. So MainActivity takes the keys
 * before the views get them and says here whether the keyboard was walked to where it is.
 *
 * Nothing in this file is Android's: it is tested on a plain JVM (MicKeysTest).
 */
class MicKeys {
    enum class Key { M, SPACE }

    /** What the room's service is told (VoiceService). */
    enum class Act { FLIP, TALK_DOWN, TALK_UP }

    /** What comes of a key: something for the service or not, and whether the key is taken here
     *  (then the views do not get it). */
    data class Take(val act: Act?, val taken: Boolean)

    /** The space bar's press was taken here, so its release is too, wherever the keyboard is by then. */
    private var held = false

    /**
     * A key went down or came up while you are in a room.
     * [repeat]: the key is held and repeats. [modified]: with Ctrl, Alt or the Search / Windows key.
     * [typing]: a text field has the keyboard. [walked]: the keyboard was walked to a button that
     * has it now.
     */
    fun key(key: Key, down: Boolean, repeat: Boolean, modified: Boolean, typing: Boolean, walked: Boolean): Take {
        if (!down) {
            // a release is never held back by where the keyboard is now: a hold must end
            if (key == Key.SPACE && held) {
                held = false
                return Take(Act.TALK_UP, true)
            }
            return LEFT
        }
        if (modified || typing) return LEFT
        return when (key) {
            Key.M -> Take(if (repeat) null else Act.FLIP, true)
            Key.SPACE -> {
                if (held) return Take(null, true) // it repeats while it is held
                if (walked) return LEFT // the space bar presses that button, as everywhere
                if (repeat) return Take(null, true) // down since before it was ours: no hold begins in the middle, as on the page
                held = true
                Take(Act.TALK_DOWN, true)
            }
        }
    }

    /** The window lost the keyboard (another app, a dialog): the release would go there, so the hold
     *  ends here. Also when the room is left. */
    fun lost(): Act? {
        if (!held) return null
        held = false
        return Act.TALK_UP
    }

    companion object {
        /** The Mute button's hint while a keyboard is attached: the page's own words (its `title`). */
        const val HINT = "M mutes and unmutes. Muted, hold the space bar to talk."
        private val LEFT = Take(null, false)
    }
}

/**
 * The microphone held open by the space bar, as the room's service keeps it (VoiceService.talk):
 * a press opens a muted microphone, the release mutes it again, and only a microphone the press
 * opened. The Mute button and M end a hold: the release then changes nothing. The service asks
 * with the microphone's state in hand, one change at a time, so a short tap ends muted.
 */
class MicHold {
    private var held = false

    /** The space bar went down. True: open the microphone. An open one (the button, M) is left alone. */
    fun down(open: Boolean): Boolean {
        if (held || open) return false
        held = true
        return true
    }

    /** The space bar came up. True: mute the microphone (if it is open). */
    fun up(): Boolean {
        if (!held) return false
        held = false
        return true
    }

    /** The Mute button, M, or the room is over: the microphone is theirs now. */
    fun clear() {
        held = false
    }
}
