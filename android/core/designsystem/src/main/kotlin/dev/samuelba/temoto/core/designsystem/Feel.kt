package dev.samuelba.temoto.core.designsystem

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.hapticfeedback.HapticFeedback
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback

/** What the phone's motor does, unless the user turned it off. */
class Feel(private val haptics: HapticFeedback?) {
    fun press() = perform(HapticFeedbackType.ContextClick)
    fun longPress() = perform(HapticFeedbackType.LongPress)
    fun step() = perform(HapticFeedbackType.SegmentTick)
    fun refuse() = perform(HapticFeedbackType.Reject)

    private fun perform(type: HapticFeedbackType) {
        haptics?.performHapticFeedback(type)
    }
}

val LocalFeel = staticCompositionLocalOf { Feel(haptics = null) }

@Composable
fun rememberFeel(isOn: Boolean): Feel {
    val haptics = LocalHapticFeedback.current
    return remember(haptics, isOn) { Feel(haptics.takeIf { isOn }) }
}
