package dev.samuelba.temoto.feature.deck.tile

import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.systemGestureExclusion
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.AbsoluteAlignment
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.scale
import androidx.compose.ui.input.pointer.AwaitPointerEventScope
import androidx.compose.ui.input.pointer.PointerEvent
import androidx.compose.ui.input.pointer.PointerId
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.changedToDown
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.coerceIn
import androidx.compose.ui.unit.dp
import dev.samuelba.temoto.core.designsystem.Feel
import dev.samuelba.temoto.core.designsystem.LocalFeel
import dev.samuelba.temoto.core.designsystem.LocalPalette
import dev.samuelba.temoto.core.model.ComponentState
import dev.samuelba.temoto.core.model.Gesture
import dev.samuelba.temoto.core.model.PointerButton
import dev.samuelba.temoto.feature.deck.R
import dev.samuelba.temoto.feature.deck.TouchpadGestures
import dev.samuelba.temoto.core.designsystem.R as Design

/** Narrower ones have no room for arrows, and leave some of the page to swipe on. */
private val ROOM_FOR_ARROWS = 120.dp

/**
 * Moves the pointer of the computer. While it [isReady] it keeps all touches to itself, so [onTurn] is there
 * to get to the other pages.
 */
@Composable
internal fun TouchpadTile(
    face: TileFace,
    state: ComponentState?,
    hasButtons: Boolean,
    isReady: Boolean,
    onGesture: (Gesture) -> Unit,
    onTurn: ((pages: Int) -> Unit)?,
    modifier: Modifier,
) {
    val feel = LocalFeel.current
    val say by rememberUpdatedState { gesture: Gesture ->
        feel.of(gesture)
        onGesture(gesture)
    }
    var pressed by remember { mutableStateOf<PointerButton?>(null) }
    val strip = if (hasButtons) (face.size.height * 0.16f).coerceIn(28.dp, 72.dp) else 0.dp
    val name = face.label ?: stringResource(R.string.tile_touchpad)
    val hint = if (state == ComponentState.Unavailable) stringResource(R.string.tile_touchpad_not_allowed) else null
    val rightClick = stringResource(R.string.tile_touchpad_right_click)
    val pad = if (!isReady) modifier else modifier
        .semantics {
            contentDescription = name
            onClick {
                say(Gesture.Click(PointerButton.LEFT))
                true
            }
            customActions = listOf(
                CustomAccessibilityAction(rightClick) {
                    say(Gesture.Click(PointerButton.RIGHT))
                    true
                },
            )
        }
        .systemGestureExclusion()
        .pointerInput(strip) { followFingers(strip, { say(it) }, { pressed = it }) }
    val refused = TileAction(name, hint, isEnabled = hint == null) { onGesture(Gesture.Click(PointerButton.LEFT)) }
    Tile(face, refused.takeUnless { isReady }, pad) {
        Box(Modifier.fillMaxSize().padding(bottom = strip)) {
            PictureAndText(face, detail = hint) { side -> FaceIcon(face, side) }
        }
        // Left is left on a mouse, whichever way people write.
        CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
            if (hasButtons) Buttons(strip, pressed)
            if (onTurn != null && face.size.width >= ROOM_FOR_ARROWS) {
                Arrow(R.string.tile_page_previous, Modifier.align(AbsoluteAlignment.TopLeft), isMirrored = true) { onTurn(-1) }
                Arrow(R.string.tile_page_next, Modifier.align(AbsoluteAlignment.TopRight)) { onTurn(1) }
            }
        }
    }
}

private fun Feel.of(gesture: Gesture) = when (gesture) {
    is Gesture.Press, is Gesture.Click -> press()
    is Gesture.Zoom -> step()
    is Gesture.Swipe -> longPress()
    else -> Unit
}

/** The touches on them are found by their place, as another finger moves the pointer meanwhile. */
@Composable
private fun BoxScope.Buttons(height: Dp, pressed: PointerButton?) {
    val palette = LocalPalette.current
    Row(Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(height)) {
        for (button in listOf(PointerButton.LEFT, PointerButton.RIGHT)) {
            val color = if (button == pressed) palette.surfaceHighest else palette.surfaceHighest.copy(alpha = 0f)
            Box(Modifier.weight(1f).fillMaxHeight().background(color))
        }
    }
    Box(Modifier.align(Alignment.BottomCenter).padding(bottom = height).fillMaxWidth().height(1.dp).background(palette.border))
    Box(Modifier.align(Alignment.BottomCenter).height(height).width(1.dp).background(palette.border))
}

@Composable
private fun Arrow(@StringRes name: Int, modifier: Modifier, isMirrored: Boolean = false, onClick: () -> Unit) {
    val feel = LocalFeel.current
    val pressAndTurn = {
        feel.press()
        onClick()
    }
    IconButton(pressAndTurn, modifier.size(44.dp)) {
        Icon(
            painterResource(Design.drawable.ic_chevron_right),
            stringResource(name),
            Modifier.size(20.dp).scale(scaleX = if (isMirrored) -1f else 1f, scaleY = 1f),
            LocalPalette.current.muted,
        )
    }
}

/** Tells what fingers do until the touchpad is gone. Those in the [strip] at the bottom hold a button down. */
private suspend fun PointerInputScope.followFingers(
    strip: Dp,
    say: (Gesture) -> Unit,
    onPressed: (PointerButton?) -> Unit,
) {
    val gestures = TouchpadGestures(say)
    fun letAllGo() {
        gestures.cancel()
        onPressed(null)
    }
    try {
        awaitPointerEventScope {
            var onPad = emptySet<PointerId>()
            var onStrip = emptySet<PointerId>()
            var onButton: PointerId? = null
            var now = 0L
            while (true) {
                val due = gestures.due
                val changes = nextEvent(within = due?.minus(now))?.changes
                if (changes == null) {
                    now = due ?: now
                    gestures.pass(now)
                    continue
                }
                now = changes.maxOf { it.uptimeMillis }
                val (landedOnButton, landedOnPad) = changes.filter(PointerInputChange::changedToDown)
                    .partition { it.position.y >= size.height - strip.toPx() }
                val ours = changes.filter { it.id in onPad || it.id in onStrip }
                if (ours.any { !it.pressed && it.isConsumed }) {
                    // Android took the touch away, for a gesture of its own.
                    onPad = emptySet()
                    onStrip = emptySet()
                    onButton = null
                    letAllGo()
                    continue
                }
                if (ours.any { it.id == onButton && !it.pressed }) {
                    onButton = null
                    gestures.letGo()
                    onPressed(null)
                }
                landedOnButton.lastOrNull()?.let {
                    val button = if (it.position.x < size.width / 2) PointerButton.LEFT else PointerButton.RIGHT
                    onButton = it.id
                    gestures.hold(button)
                    onPressed(button)
                }
                val touching = changes.filter { it.pressed && (it.id in onPad || it in landedOnPad) }
                onPad = touching.mapTo(HashSet()) { it.id }
                onStrip = changes.filter { it.pressed && (it.id in onStrip || it in landedOnButton) }.mapTo(HashSet()) { it.id }
                gestures.touch(touching.associate { it.id.value to it.position / density }, now)
                (ours + landedOnButton + landedOnPad).forEach(PointerInputChange::consume)
            }
        }
    } finally {
        letAllGo()
    }
}

/** Nothing if there was none [within] these milliseconds. */
private suspend fun AwaitPointerEventScope.nextEvent(within: Long?): PointerEvent? =
    if (within == null) awaitPointerEvent() else withTimeoutOrNull(within.coerceAtLeast(1)) { awaitPointerEvent() }
