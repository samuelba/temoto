package dev.samuelba.temoto.feature.deck

import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.absoluteOffset
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import dev.samuelba.temoto.core.designsystem.LocalPalette
import dev.samuelba.temoto.core.model.Area
import dev.samuelba.temoto.core.model.ComponentState
import dev.samuelba.temoto.core.model.Control
import dev.samuelba.temoto.core.model.Gesture
import dev.samuelba.temoto.core.model.Grid
import dev.samuelba.temoto.core.model.Layout
import dev.samuelba.temoto.core.model.Page
import dev.samuelba.temoto.core.model.PageId
import dev.samuelba.temoto.core.model.Placed
import dev.samuelba.temoto.core.model.VolumeControl
import dev.samuelba.temoto.feature.deck.tile.ActionTile
import dev.samuelba.temoto.feature.deck.tile.ClockTile
import dev.samuelba.temoto.feature.deck.tile.CountdownTile
import dev.samuelba.temoto.feature.deck.tile.DialTile
import dev.samuelba.temoto.feature.deck.tile.GaugeTile
import dev.samuelba.temoto.feature.deck.tile.MediaTile
import dev.samuelba.temoto.feature.deck.tile.MicrophoneTile
import dev.samuelba.temoto.feature.deck.tile.MuteTile
import dev.samuelba.temoto.feature.deck.tile.PageTile
import dev.samuelba.temoto.feature.deck.tile.SliderTile
import dev.samuelba.temoto.feature.deck.tile.StepTile
import dev.samuelba.temoto.feature.deck.tile.StopwatchTile
import dev.samuelba.temoto.feature.deck.tile.TileFace
import dev.samuelba.temoto.feature.deck.tile.TouchpadTile
import dev.samuelba.temoto.feature.deck.tile.UnknownTile
import dev.samuelba.temoto.feature.deck.tile.tileFace

private val EDGE = 12.dp

/** Between cells, unless a fine grid leaves less room: a gap is never wider than a cell. */
private val GAP = 10.dp

/** Where the cells of a page are. They fill it, whatever shape that gives them. */
internal class CellGrid(width: Dp, height: Dp, grid: Grid) {
    private val gap =
        minOf(GAP, width / (2 * grid.columns - 1), height / (2 * grid.rows - 1)).coerceAtLeast(0.dp)
    private val cell = DpSize((width + gap) / grid.columns - gap, (height + gap) / grid.rows - gap)

    fun x(area: Area): Dp = (cell.width + gap) * area.column
    fun y(area: Area): Dp = (cell.height + gap) * area.row
    fun size(area: Area) = DpSize(
        (cell.width + gap) * area.width - gap,
        (cell.height + gap) * area.height - gap,
    )
}

@Composable
internal fun DeckPage(
    page: Page,
    layout: Layout,
    state: DeckUiState,
    onEvent: (DeckEvent) -> Unit,
    onGoTo: (PageId) -> Unit,
    onTurn: ((pages: Int) -> Unit)?,
    modifier: Modifier = Modifier,
) {
    BoxWithConstraints(modifier.padding(EDGE)) {
        if (page.components.isEmpty()) {
            Text(
                stringResource(R.string.deck_empty_page),
                Modifier.align(Alignment.Center).padding(32.dp),
                color = LocalPalette.current.muted,
                style = MaterialTheme.typography.bodyMedium,
                textAlign = TextAlign.Center,
            )
        }
        val grid = CellGrid(maxWidth, maxHeight, page.grid ?: layout.grid)
        page.components.forEach { placed ->
            key(placed.id, placed.area) {
                val size = grid.size(placed.area)
                Component(
                    placed,
                    state,
                    onEvent,
                    onGoTo,
                    onTurn,
                    size,
                    Modifier.absoluteOffset(grid.x(placed.area), grid.y(placed.area)).size(size),
                )
            }
        }
    }
}

@Composable
private fun Component(
    placed: Placed,
    state: DeckUiState,
    onEvent: (DeckEvent) -> Unit,
    onGoTo: (PageId) -> Unit,
    onTurn: ((pages: Int) -> Unit)?,
    size: DpSize,
    modifier: Modifier,
) {
    val now = state.states[placed.id]
    val face: TileFace = tileFace(placed.face, state.pictures, size, (now as? ComponentState.Gauge)?.background)
    val onGesture = { gesture: Gesture -> onEvent(DeckEvent.Touched(placed, gesture)) }
    val onTap = { onGesture(Gesture.Tap) }
    val online = modifier.alpha(if (state.takes(placed.control)) 1f else 0.45f)
    when (val control = placed.control) {
        is Control.Volume -> {
            val audio = now as? ComponentState.Audio
            when (control.control) {
                VolumeControl.SLIDER -> SliderTile(face, audio, onGesture, online)
                VolumeControl.UP -> StepTile(face, audio, R.string.tile_volume_up, onTap, online)
                VolumeControl.DOWN -> StepTile(face, audio, R.string.tile_volume_down, onTap, online)
                VolumeControl.MUTE -> MuteTile(face, audio, onTap, online)
            }
        }
        Control.Microphone -> MicrophoneTile(face, now as? ComponentState.Audio, onTap, online)
        Control.Media -> {
            val media = now as? ComponentState.Media
            MediaTile(face, media, media?.cover?.let(state.pictures::get), onGesture, online)
        }
        is Control.Page -> PageTile(face, control.page?.let { page -> { onGoTo(page) } }, modifier)
        is Control.Button -> {
            val onHold = { onGesture(Gesture.Hold) }.takeIf { control.canHold }
            ActionTile(face, now as? ComponentState.Action, onTap, onHold, online)
        }
        is Control.Gauge ->
            GaugeTile(face, now as? ComponentState.Gauge, control.view, state.history[placed.id].orEmpty(), online)
        is Control.PhoneBattery -> {
            val battery = state.battery?.let {
                ComponentState.Gauge(it.charge, stringResource(R.string.tile_percent, (it.charge * 100).toInt()))
            }
            GaugeTile(face, battery, control.view, state.history[placed.id].orEmpty(), modifier)
        }
        is Control.Touchpad -> TouchpadTile(
            face,
            now,
            hasButtons = control.hasButtons,
            isReady = state.takes(control) && now is ComponentState.Action,
            onGesture,
            onTurn.takeIf { control.hasPages },
            online,
        )
        Control.Unknown -> UnknownTile(face, modifier)
        is Control.Clock -> when (val dial = control.dial) {
            null -> ClockTile(face, control, modifier)
            else -> DialTile(face, control, dial, modifier)
        }
        is Control.Countdown -> CountdownTile(
            face,
            total = control.millis,
            run = state.runs[placed.id],
            onToggle = { onEvent(DeckEvent.TimerToggled(placed)) },
            onReset = { onEvent(DeckEvent.TimerReset(placed)) },
            onSetTime = { onEvent(DeckEvent.TimeAsked(placed)) },
            modifier,
        )
        is Control.Stopwatch -> StopwatchTile(
            face,
            withMillis = control.withMillis,
            run = state.runs[placed.id],
            onToggle = { onEvent(DeckEvent.TimerToggled(placed)) },
            onReset = { onEvent(DeckEvent.TimerReset(placed)) },
            modifier,
        )
    }
}
