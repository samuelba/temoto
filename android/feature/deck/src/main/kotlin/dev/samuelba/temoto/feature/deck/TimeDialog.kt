package dev.samuelba.temoto.feature.deck

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.snapping.rememberSnapFlingBehavior
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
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
import dev.samuelba.temoto.core.model.Control
import dev.samuelba.temoto.core.model.Placed
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

private val ROW = 44.dp
private val WHEELS_WIDTH = 280.dp

/** As far as the editor on the desktop goes. */
private const val LAST_HOUR = 24
private const val LAST_OF_SIXTY = 59

/** Gives a countdown another time on this phone. */
@Composable
internal fun TimeDialog(placed: Placed, onEvent: (DeckEvent) -> Unit) {
    val countdown = placed.control as? Control.Countdown ?: return
    val hours = rememberLazyListState((countdown.seconds / 3_600).toInt().coerceIn(0, LAST_HOUR))
    val minutes = rememberLazyListState((countdown.seconds / 60 % 60).toInt())
    val seconds = rememberLazyListState((countdown.seconds % 60).toInt())
    val row = with(LocalDensity.current) { ROW.toPx() }
    val chosen by remember(row) {
        derivedStateOf { hours.chosen(row) * 3_600L + minutes.chosen(row) * 60L + seconds.chosen(row) }
    }
    AlertDialog(
        onDismissRequest = { onEvent(DeckEvent.Dismissed) },
        confirmButton = {
            TextButton({ onEvent(DeckEvent.TimeChosen(chosen)) }, enabled = chosen > 0) {
                Text(stringResource(R.string.deck_time_set))
            }
        },
        dismissButton = {
            TextButton({ onEvent(DeckEvent.Dismissed) }) { Text(stringResource(R.string.deck_cancel)) }
        },
        title = { Text(placed.face.label ?: stringResource(R.string.tile_countdown)) },
        text = {
            Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
                Row(Modifier.widthIn(max = WHEELS_WIDTH), Arrangement.spacedBy(8.dp)) {
                    Wheel(hours, LAST_HOUR, stringResource(R.string.deck_time_hours), Modifier.weight(1f))
                    Wheel(minutes, LAST_OF_SIXTY, stringResource(R.string.deck_time_minutes), Modifier.weight(1f))
                    Wheel(seconds, LAST_OF_SIXTY, stringResource(R.string.deck_time_seconds), Modifier.weight(1f))
                }
                if (countdown.seconds != countdown.usual) {
                    TextButton({ onEvent(DeckEvent.TimeChosen(countdown.usual)) }) {
                        Text(stringResource(R.string.deck_time_usual, formatDuration(countdown.usual * 1_000)))
                    }
                }
            }
        },
    )
}

/** The number in the middle, where [row] is the height of one in pixels. */
private fun LazyListState.chosen(row: Float): Int =
    firstVisibleItemIndex + (firstVisibleItemScrollOffset / row).roundToInt()

/** Numbers from 0 to [last] to scroll through. A tap on one goes there. */
@Composable
private fun Wheel(state: LazyListState, last: Int, name: String, modifier: Modifier) {
    val palette = LocalPalette.current
    val feel = LocalFeel.current
    val scope = rememberCoroutineScope()
    val row = with(LocalDensity.current) { ROW.toPx() }
    val chosen by remember(state, row) { derivedStateOf { state.chosen(row) } }
    LaunchedEffect(state, row, feel) { snapshotFlow { state.chosen(row) }.drop(1).collect { feel.step() } }
    Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        Box(
            Modifier.fillMaxWidth().height(ROW * 3).clearAndSetSemantics {
                contentDescription = name
                stateDescription = chosen.toString()
                progressBarRangeInfo = ProgressBarRangeInfo(chosen.toFloat(), 0f..last.toFloat(), last - 1)
                setProgress { value ->
                    scope.launch { state.scrollToItem(value.roundToInt().coerceIn(0, last)) }
                    true
                }
            },
            Alignment.Center,
        ) {
            Box(Modifier.fillMaxWidth().height(ROW).background(palette.surfaceHighest, RoundedCornerShape(12.dp)))
            LazyColumn(
                Modifier.fillMaxWidth().height(ROW * 3),
                state,
                contentPadding = PaddingValues(vertical = ROW),
                horizontalAlignment = Alignment.CenterHorizontally,
                flingBehavior = rememberSnapFlingBehavior(state),
            ) {
                items(last + 1) { number ->
                    Box(
                        Modifier.fillMaxWidth().height(ROW).clickable(interactionSource = null, indication = null) {
                            scope.launch { state.animateScrollToItem(number) }
                        },
                        Alignment.Center,
                    ) {
                        Text(
                            number.toString().padStart(2, '0'),
                            color = if (number == chosen) palette.text else palette.muted.copy(alpha = 0.6f),
                            style = MaterialTheme.typography.titleLarge.copy(fontFeatureSettings = "tnum"),
                            maxLines = 1,
                        )
                    }
                }
            }
        }
        Text(name, color = palette.muted, style = MaterialTheme.typography.labelMedium, maxLines = 1)
    }
}
