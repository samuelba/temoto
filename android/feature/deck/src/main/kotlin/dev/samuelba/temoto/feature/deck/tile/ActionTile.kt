package dev.samuelba.temoto.feature.deck.tile

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import dev.samuelba.temoto.core.designsystem.LocalPalette
import dev.samuelba.temoto.core.model.ActionStatus
import dev.samuelba.temoto.core.model.ComponentState
import dev.samuelba.temoto.feature.deck.R
import dev.samuelba.temoto.core.designsystem.R as Design

/**
 * Starts an app or a command, and shows in its corner how that goes. It is filled while what it switches is on.
 * [onHold] is missing when a long press does nothing else.
 */
@Composable
internal fun ActionTile(
    face: TileFace,
    state: ComponentState.Action?,
    onTap: () -> Unit,
    onHold: (() -> Unit)?,
    modifier: Modifier,
) {
    val status = state?.status ?: ActionStatus.IDLE
    val palette = LocalPalette.current
    val shown = if (state?.isOn == true) {
        face.copy(background = face.onBackground, foreground = face.onForeground)
    } else {
        face
    }
    val progress = when (status) {
        ActionStatus.IDLE -> null
        ActionStatus.RUNNING -> R.string.tile_running
        ActionStatus.DONE -> R.string.tile_done
        ActionStatus.FAILED -> R.string.tile_failed
    }
    val switch = state?.isOn?.let { if (it) R.string.tile_on else R.string.tile_off }
    val words = listOfNotNull(progress, switch).map { stringResource(it) } + listOfNotNull(state?.text)
    val description = words.joinToString(", ").ifEmpty { null }
    val action = TileAction(
        name = face.label ?: stringResource(R.string.deck_run),
        state = description,
        onLongClick = onHold,
        longClickName = onHold?.let { stringResource(R.string.tile_hold) },
        onClick = onTap,
    )
    Tile(shown, action, modifier) {
        PictureAndText(shown, detail = state?.text) { side -> FaceIcon(shown, side) }
        val corner = Modifier.align(Alignment.TopEnd).padding(8.dp).size(16.dp)
        when (status) {
            ActionStatus.IDLE -> Unit
            ActionStatus.RUNNING -> CircularProgressIndicator(corner, shown.foreground, strokeWidth = 2.dp)
            ActionStatus.DONE -> Icon(
                painterResource(Design.drawable.ic_check),
                null,
                corner.background(palette.success, CircleShape).padding(2.dp),
                palette.background,
            )
            ActionStatus.FAILED -> Icon(
                painterResource(Design.drawable.ic_x),
                null,
                corner.background(palette.danger, CircleShape).padding(2.dp),
                palette.onAccent,
            )
        }
    }
}

/** Turns to another page of the deck, for which it needs no computer. [onTap] is missing when that page is gone. */
@Composable
internal fun PageTile(face: TileFace, onTap: (() -> Unit)?, modifier: Modifier) {
    val action = TileAction(
        name = face.label ?: stringResource(R.string.tile_page),
        state = if (onTap == null) stringResource(R.string.tile_page_gone) else null,
        isEnabled = onTap != null,
    ) { onTap?.invoke() }
    Tile(face, action, if (onTap == null) modifier.alpha(0.45f) else modifier) {
        PictureAndText(face) { side -> FaceIcon(face, side) }
    }
}

/** Something that a newer app is needed for. */
@Composable
internal fun UnknownTile(face: TileFace, modifier: Modifier) =
    Tile(face, action = null, modifier.alpha(0.45f)) {
        PictureAndText(face, detail = stringResource(R.string.tile_unknown)) { side -> FaceIcon(face, side) }
    }
