package dev.samuelba.temoto.feature.deck.tile

import androidx.annotation.StringRes
import androidx.compose.material3.Icon
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import dev.samuelba.temoto.core.designsystem.LocalPalette
import dev.samuelba.temoto.core.model.ComponentState
import dev.samuelba.temoto.feature.deck.R
import dev.samuelba.temoto.core.designsystem.R as Design

/** Turns the volume up or down by a step. */
@Composable
internal fun StepTile(
    face: TileFace,
    audio: ComponentState.Audio?,
    @StringRes name: Int,
    onTap: () -> Unit,
    modifier: Modifier,
) {
    val action = TileAction(face.label ?: stringResource(name), audio.describe(), audio != null, onClick = onTap)
    Tile(face, action, modifier) {
        PictureAndText(face) { side -> FaceIcon(face, side, fallback = Design.drawable.ic_volume_2) }
    }
}

@Composable
internal fun MuteTile(face: TileFace, audio: ComponentState.Audio?, onTap: () -> Unit, modifier: Modifier) =
    OnOffTile(
        face,
        audio,
        name = face.label ?: stringResource(R.string.tile_mute),
        text = face.label,
        mutedIcon = Design.drawable.ic_volume_x,
        liveIcon = Design.drawable.ic_volume_2,
        onTap,
        modifier,
    )

/** Muted stands out, because talking to nobody is what one must notice. */
@Composable
internal fun MicrophoneTile(face: TileFace, audio: ComponentState.Audio?, onTap: () -> Unit, modifier: Modifier) =
    OnOffTile(
        face,
        audio,
        name = face.label ?: stringResource(R.string.tile_microphone),
        text = face.label ?: audio?.let {
            stringResource(if (it.isMuted) R.string.tile_muted else R.string.tile_microphone_live)
        },
        mutedIcon = Design.drawable.ic_mic_off,
        liveIcon = Design.drawable.ic_mic,
        onTap,
        modifier,
    )

@Composable
private fun OnOffTile(
    face: TileFace,
    audio: ComponentState.Audio?,
    name: String,
    text: String?,
    mutedIcon: Int,
    liveIcon: Int,
    onTap: () -> Unit,
    modifier: Modifier,
) {
    val palette = LocalPalette.current
    val isMuted = audio?.isMuted == true
    val color = if (isMuted) palette.onAccent else face.foreground
    val action = TileAction(name, audio.describe(), audio != null, onClick = onTap)
    Tile(face, action, modifier, background = if (isMuted) palette.danger else face.background) {
        PictureAndText(face, text, color = if (audio == null) face.quiet else color) { side ->
            when {
                isMuted -> Icon(painterResource(mutedIcon), null, Modifier.size(side), color)
                audio == null -> FaceIcon(face, side, face.quiet, liveIcon)
                else -> FaceIcon(face, side, color, liveIcon)
            }
        }
    }
}

@Composable
internal fun ComponentState.Audio?.describe(): String = when {
    this == null -> stringResource(R.string.tile_unavailable)
    isMuted -> stringResource(R.string.tile_muted)
    else -> stringResource(R.string.tile_percent, percent(level))
}

internal fun percent(fraction: Float) = Math.round(fraction * 100)
