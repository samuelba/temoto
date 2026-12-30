package dev.samuelba.temoto.feature.deck

import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import dev.samuelba.temoto.core.designsystem.LocalFeel
import kotlin.math.abs

private val FAR_ENOUGH = 16.dp

/**
 * Turns one page for a swipe [along] the strip, and for a tap on either half of it. A touchpad that fills the
 * page leaves no other place to swipe on.
 */
@Composable
internal fun Modifier.turnsPages(along: Orientation, onTurn: (pages: Int) -> Unit): Modifier {
    val feel = LocalFeel.current
    val isMirrored = along == Orientation.Horizontal && LocalLayoutDirection.current == LayoutDirection.Rtl
    val turn by rememberUpdatedState { isOn: Boolean -> onTurn(if (isOn != isMirrored) 1 else -1) }
    val press by rememberUpdatedState(feel::press)
    val farEnough = with(LocalDensity.current) { FAR_ENOUGH.toPx() }
    var moved by remember { mutableStateOf<Float?>(null) }
    val drag = rememberDraggableState { delta ->
        val now = (moved ?: return@rememberDraggableState) + delta
        moved = now.takeIf { abs(it) < farEnough }
        if (moved == null) turn(now < 0)
    }
    return draggable(drag, along, onDragStarted = { moved = 0f })
        .pointerInput(along) {
            detectTapGestures { at ->
                press()
                turn(if (along == Orientation.Horizontal) at.x >= size.width / 2 else at.y >= size.height / 2)
            }
        }
}
