package dev.samuelba.temoto.core.data

import android.content.Context
import android.media.AudioAttributes
import android.media.Ringtone
import android.media.RingtoneManager
import android.os.VibrationEffect
import android.os.Vibrator
import dagger.hilt.android.qualifiers.ApplicationContext
import dev.samuelba.temoto.core.domain.Alarm
import javax.inject.Inject
import javax.inject.Singleton

/** Rings like an alarm clock, so also when the phone's ringer is off. */
@Singleton
internal class SystemAlarm @Inject constructor(@ApplicationContext private val context: Context) : Alarm {

    private var ringtone: Ringtone? = null

    @Suppress("DEPRECATION") // The replacement needs Android 12.
    private val vibrator = context.getSystemService(Context.VIBRATOR_SERVICE) as Vibrator?

    @Synchronized
    override fun start(withSound: Boolean, withVibration: Boolean) {
        stop()
        if (withSound) {
            val sound = RingtoneManager.getDefaultUri(RingtoneManager.TYPE_ALARM)
            ringtone = RingtoneManager.getRingtone(context, sound)?.apply {
                audioAttributes = LIKE_AN_ALARM
                isLooping = true
                play()
            }
        }
        // Without the attributes Android ignores it while another app is in front.
        @Suppress("DEPRECATION") // The replacement needs Android 13.
        if (withVibration) vibrator?.vibrate(VibrationEffect.createWaveform(PATTERN, 0), LIKE_AN_ALARM)
    }

    @Synchronized
    override fun stop() {
        ringtone?.stop()
        ringtone = null
        vibrator?.cancel()
    }

    companion object {
        val PATTERN = longArrayOf(0, 400, 600)
        private val LIKE_AN_ALARM: AudioAttributes = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_ALARM)
            .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
            .build()
    }
}
