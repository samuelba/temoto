package dev.samuelba.temoto.core.designsystem

import android.content.Context
import android.media.AudioAttributes
import android.os.VibrationEffect
import android.os.Vibrator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.platform.LocalContext

/**
 * What the phone's motor does, unless the user turned it off in Temoto. It runs the motor itself, because the
 * feedback of Android's views says nothing when "Touch feedback" is off in the phone's settings.
 */
class Feel(private val vibrator: Vibrator?) {
    fun press() = perform(VibrationEffect.EFFECT_CLICK)
    fun longPress() = perform(VibrationEffect.EFFECT_HEAVY_CLICK)
    fun step() = perform(VibrationEffect.EFFECT_TICK)
    fun refuse() = perform(VibrationEffect.EFFECT_DOUBLE_CLICK)

    @Suppress("DEPRECATION") // The replacement needs Android 13.
    private fun perform(effect: Int) {
        vibrator?.vibrate(VibrationEffect.createPredefined(effect), NOT_AS_TOUCH_FEEDBACK)
    }

    private companion object {
        val NOT_AS_TOUCH_FEEDBACK: AudioAttributes =
            AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).build()
    }
}

val LocalFeel = staticCompositionLocalOf { Feel(vibrator = null) }

@Composable
fun rememberFeel(isOn: Boolean): Feel {
    val context = LocalContext.current
    return remember(context, isOn) {
        @Suppress("DEPRECATION") // The replacement needs Android 12.
        val vibrator = context.getSystemService(Context.VIBRATOR_SERVICE) as Vibrator?
        Feel(vibrator.takeIf { isOn })
    }
}
