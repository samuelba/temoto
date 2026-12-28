package dev.samuelba.temoto.feature.deck.tile

import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import dev.samuelba.temoto.core.designsystem.LocalFeel
import dev.samuelba.temoto.core.designsystem.LocalPalette
import dev.samuelba.temoto.core.model.Gesture
import dev.samuelba.temoto.core.model.Progress
import dev.samuelba.temoto.feature.deck.R
import dev.samuelba.temoto.feature.deck.formatDuration
import kotlinx.coroutines.delay

private val HEIGHT = 32.dp
private val TIMES_FROM = 150.dp

/** Players take a moment to go elsewhere. */
private const val BELIEVED_AFTER_MILLIS = 1_500L

/** How far the track is. A tap or a drag goes elsewhere in it, once the finger is lifted. */
@Composable
internal fun SeekBar(face: TileFace, progress: Progress?, onGesture: (Gesture) -> Unit) {
    if (progress == null) return
    val now = secondsFrom(progress.since - progress.position, isRunning = progress.speed > 0)
    var wanted by remember { mutableStateOf<Float?>(null) }
    var isDragging by remember { mutableStateOf(false) }
    LaunchedEffect(progress) {
        if (!isDragging) wanted = null
    }
    LaunchedEffect(isDragging, wanted) {
        if (isDragging || wanted == null) return@LaunchedEffect
        delay(BELIEVED_AFTER_MILLIS)
        wanted = null
    }
    val length = progress.length
    val position = wanted?.let { (it * length).toLong() } ?: progress.at(now)
    BoxWithConstraints(Modifier.fillMaxWidth().height(HEIGHT)) {
        val hasTimes = maxWidth >= TIMES_FROM
        Row(Modifier.fillMaxHeight(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            if (hasTimes) Time(position, face)
            Bar(
                face,
                position,
                length,
                progress.canSeek,
                onDrag = {
                    isDragging = true
                    wanted = it
                },
                onSeek = {
                    isDragging = false
                    wanted = it
                    onGesture(Gesture.Set(it))
                },
                Modifier.weight(1f),
            )
            if (hasTimes) Time(length, face)
        }
    }
}

@Composable
private fun Time(millis: Long, face: TileFace) {
    Text(
        formatDuration(millis),
        Modifier.clearAndSetSemantics {},
        color = face.quiet,
        style = MaterialTheme.typography.labelSmall,
        maxLines = 1,
    )
}

@Composable
private fun Bar(
    face: TileFace,
    position: Long,
    length: Long,
    canSeek: Boolean,
    onDrag: (Float) -> Unit,
    onSeek: (Float) -> Unit,
    modifier: Modifier,
) {
    val feel = LocalFeel.current
    val accent = LocalPalette.current.accent
    val rest = face.foreground.copy(alpha = 0.14f)
    val share = position.toFloat() / length
    var width by remember { mutableFloatStateOf(1f) }
    var finger by remember { mutableFloatStateOf(0f) }
    val seek by rememberUpdatedState(onSeek)
    val drag = rememberDraggableState { delta ->
        finger += delta
        onDrag((finger / width).coerceIn(0f, 1f))
    }
    val name = stringResource(R.string.tile_position)
    val state = stringResource(R.string.tile_position_of, formatDuration(position), formatDuration(length))
    val touch = if (canSeek) {
        Modifier
            .pointerInput(Unit) {
                detectTapGestures {
                    feel.press()
                    seek((it.x / size.width).coerceIn(0f, 1f))
                }
            }
            .draggable(
                drag,
                Orientation.Horizontal,
                onDragStarted = {
                    finger = it.x
                    feel.press()
                },
                onDragStopped = { seek((finger / width).coerceIn(0f, 1f)) },
            )
    } else {
        Modifier
    }
    Spacer(
        modifier
            .fillMaxHeight()
            .onSizeChanged { width = it.width.coerceAtLeast(1).toFloat() }
            .clearAndSetSemantics {
                contentDescription = name
                stateDescription = state
                progressBarRangeInfo = ProgressBarRangeInfo(share, 0f..1f)
                if (canSeek) {
                    setProgress { target ->
                        seek(target.coerceIn(0f, 1f))
                        true
                    }
                }
            }
            .then(touch)
            .drawBehind {
                val thick = 4.dp.toPx()
                val top = (size.height - thick) / 2
                val round = CornerRadius(thick / 2)
                drawRoundRect(rest, Offset(0f, top), Size(size.width, thick), round)
                drawRoundRect(accent, Offset(0f, top), Size(size.width * share, thick), round)
                if (canSeek) {
                    val radius = 6.dp.toPx()
                    val x = (size.width * share).coerceIn(radius, (size.width - radius).coerceAtLeast(radius))
                    drawCircle(accent, radius, Offset(x, size.height / 2))
                }
            },
    )
}
