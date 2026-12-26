package dev.samuelba.temoto.feature.deck.tile

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.samuelba.temoto.core.designsystem.LocalFeel
import dev.samuelba.temoto.core.designsystem.LocalPalette
import dev.samuelba.temoto.core.model.ComponentState
import dev.samuelba.temoto.core.model.Gesture
import dev.samuelba.temoto.feature.deck.R
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.flow.filterNotNull
import kotlin.math.abs
import kotlin.math.roundToInt
import dev.samuelba.temoto.core.designsystem.R as Design

/** The desktop takes about 60 a second. */
private const val SAID_EVERY_MILLIS = 33L
private const val BELIEVED_AFTER_MILLIS = 700L
private const val STEPS = 20

/**
 * Fills up like a glass. It follows the finger from where it was, so touching it does not make the
 * volume jump. A tap turns the sound off and on.
 */
@Composable
internal fun SliderTile(
    face: TileFace,
    audio: ComponentState.Audio?,
    onGesture: (Gesture) -> Unit,
    modifier: Modifier,
) {
    val palette = LocalPalette.current
    val feel = LocalFeel.current
    val isVertical = face.size.height >= face.size.width
    val level = audio?.level ?: 0f
    val latest by rememberUpdatedState(level)
    val say by rememberUpdatedState(onGesture)

    var wanted by remember { mutableStateOf<Float?>(null) }
    var isDragging by remember { mutableStateOf(false) }
    var start by remember { mutableFloatStateOf(0f) }
    LaunchedEffect(Unit) {
        snapshotFlow { wanted }.filterNotNull().conflate().collect {
            say(Gesture.Set(it))
            delay(SAID_EVERY_MILLIS)
        }
    }
    // What the finger chose stays until the desktop says the same, or long enough to know that it will not.
    LaunchedEffect(isDragging, level) {
        val chosen = wanted
        if (isDragging || chosen == null) return@LaunchedEffect
        if (abs(chosen - level) > 0.01f) delay(BELIEVED_AFTER_MILLIS)
        wanted = null
    }
    val length = with(LocalDensity.current) { (if (isVertical) face.size.height else face.size.width).toPx() }
    val drag = rememberDraggableState { delta ->
        val before = wanted ?: start
        val now = (before + (if (isVertical) -delta else delta) / length).coerceIn(0f, 1f)
        if ((before * STEPS).toInt() != (now * STEPS).toInt()) feel.step()
        wanted = now
    }
    val shown = wanted ?: level
    val fill by animateFloatAsState(shown, if (isDragging) snap() else spring(), label = "level")
    val isMuted = audio?.isMuted == true
    val color = if (isMuted) palette.muted.copy(alpha = 0.35f) else palette.accent
    val action = TileAction(
        name = face.label ?: stringResource(R.string.tile_volume),
        state = audio.describe(),
        isEnabled = audio != null,
        onClick = { onGesture(Gesture.Tap) },
    )
    Tile(
        face,
        action,
        modifier
            .semantics {
                progressBarRangeInfo = ProgressBarRangeInfo(shown, 0f..1f)
                setProgress { target ->
                    say(Gesture.Set(target.coerceIn(0f, 1f)))
                    true
                }
            }
            .draggable(
                drag,
                if (isVertical) Orientation.Vertical else Orientation.Horizontal,
                enabled = audio != null,
                onDragStarted = {
                    start = latest
                    isDragging = true
                },
                onDragStopped = { isDragging = false },
            ),
    ) {
        Box(
            Modifier.fillMaxSize().drawBehind {
                if (isVertical) {
                    drawRect(color, Offset(0f, size.height * (1 - fill)), Size(size.width, size.height * fill))
                } else {
                    drawRect(color, size = Size(size.width * fill, size.height))
                }
            },
        )
        val text = if (audio == null) "–" else "${(shown * 100).roundToInt()}"
        val side = if (face.shortSide < 90.dp) 24.dp else 30.dp
        val icon = @Composable {
            if (isMuted) {
                Icon(painterResource(Design.drawable.ic_volume_x), null, Modifier.size(side), face.foreground)
            } else {
                FaceIcon(face, side, fallback = Design.drawable.ic_volume_2)
            }
        }
        val number = @Composable {
            FittingText(text, face.foreground, max = 24.sp, style = MaterialTheme.typography.titleLarge)
        }
        if (isVertical) {
            Column(
                Modifier.fillMaxSize().padding(vertical = 14.dp, horizontal = 4.dp),
                Arrangement.SpaceBetween,
                Alignment.CenterHorizontally,
            ) {
                number()
                icon()
            }
        } else {
            Row(
                Modifier.fillMaxSize().padding(horizontal = 18.dp),
                Arrangement.SpaceBetween,
                Alignment.CenterVertically,
            ) {
                icon()
                number()
            }
        }
    }
}
