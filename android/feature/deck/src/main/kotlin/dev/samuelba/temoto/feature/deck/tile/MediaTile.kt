package dev.samuelba.temoto.feature.deck.tile

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.samuelba.temoto.core.designsystem.LocalFeel
import dev.samuelba.temoto.core.designsystem.LocalPalette
import dev.samuelba.temoto.core.model.ComponentState
import dev.samuelba.temoto.core.model.Gesture
import dev.samuelba.temoto.feature.deck.R
import dev.samuelba.temoto.core.designsystem.R as Design

/** Only play and pause when it is small; the buttons next to it, the title and the cover as it grows. */
@Composable
internal fun MediaTile(
    face: TileFace,
    media: ComponentState.Media?,
    cover: ImageBitmap?,
    onGesture: (Gesture) -> Unit,
    modifier: Modifier,
) {
    val (width, height) = face.size.width to face.size.height
    val isTall = height >= width && height >= 220.dp
    val hasButtons = width >= 150.dp || isTall
    if (!hasButtons) {
        PlayTile(face, media, onGesture, modifier)
        return
    }
    Tile(face, action = null, modifier) {
        when {
            isTall -> Column(
                Modifier.fillMaxSize().padding(14.dp),
                Arrangement.spacedBy(10.dp),
                Alignment.CenterHorizontally,
            ) {
                Box(Modifier.weight(1f), Alignment.Center) {
                    Cover(face, cover, Modifier.aspectRatio(1f, matchHeightConstraintsFirst = true))
                }
                Track(face, media, TextAlign.Center, Modifier.fillMaxWidth())
                if (height >= 270.dp) SeekBar(face, media?.progress, onGesture)
                Buttons(media, onGesture, 48.dp, face.foreground)
            }
            height >= 120.dp -> Row(
                Modifier.fillMaxSize().padding(14.dp),
                Arrangement.spacedBy(14.dp),
                Alignment.CenterVertically,
            ) {
                if (width >= 260.dp) Cover(face, cover, Modifier.size(minOf(height - 28.dp, width / 2)))
                Column(Modifier.weight(1f).fillMaxHeight(), Arrangement.SpaceEvenly, Alignment.CenterHorizontally) {
                    Track(face, media, TextAlign.Center, Modifier.fillMaxWidth())
                    if (height >= 160.dp) SeekBar(face, media?.progress, onGesture)
                    Buttons(media, onGesture, 48.dp, face.foreground)
                }
            }
            width >= 260.dp && height >= 56.dp -> SingleRow(face, media, cover, onGesture)
            width >= 260.dp -> Row(
                Modifier.fillMaxSize().padding(start = 14.dp, end = 6.dp),
                Arrangement.spacedBy(8.dp),
                Alignment.CenterVertically,
            ) {
                Track(face, media, TextAlign.Start, Modifier.weight(1f))
                Buttons(media, onGesture, 44.dp, face.foreground)
            }
            else -> Buttons(media, onGesture, 44.dp, face.foreground)
        }
    }
}

/** The buttons are beside the track or below it. Where there is no room for either, the cover plays and pauses. */
@Composable
private fun SingleRow(
    face: TileFace,
    media: ComponentState.Media?,
    cover: ImageBitmap?,
    onGesture: (Gesture) -> Unit,
) {
    val side = minOf(face.size.height - 16.dp, 96.dp)
    val isLong = face.size.width >= 340.dp
    val trackHeight = 46.dp * LocalDensity.current.fontScale
    val isStacked = !isLong && face.size.height >= trackHeight + 34.dp
    Row(
        Modifier.fillMaxSize().padding(horizontal = 8.dp),
        Arrangement.spacedBy(8.dp),
        Alignment.CenterVertically,
    ) {
        Box(Modifier.size(side), Alignment.Center) {
            Cover(face, cover, Modifier.fillMaxSize(), hasIcon = isLong || isStacked)
            if (!isLong && !isStacked) PlayButton(media, onGesture, minOf(side, 44.dp), face.foreground)
        }
        if (isStacked) {
            Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
                Track(face, media, TextAlign.Center, Modifier.fillMaxWidth())
                Buttons(media, onGesture, minOf(face.size.height - trackHeight, 40.dp), face.foreground)
            }
            return@Row
        }
        Track(face, media, TextAlign.Start, Modifier.weight(1f))
        if (isLong) {
            Buttons(media, onGesture, 44.dp, face.foreground)
        } else {
            Row {
                PreviousButton(media, onGesture, 44.dp, face.foreground)
                NextButton(media, onGesture, 44.dp, face.foreground)
            }
        }
    }
}

@Composable
private fun PlayTile(
    face: TileFace,
    media: ComponentState.Media?,
    onGesture: (Gesture) -> Unit,
    modifier: Modifier,
) {
    val isPlaying = media?.isPlaying == true
    val name = stringResource(if (isPlaying) R.string.tile_pause else R.string.tile_play)
    val state = media?.title ?: stringResource(R.string.tile_nothing_plays)
    val action = TileAction(name, state, media != null) { onGesture(Gesture.PlayPause) }
    Tile(face, action, modifier) {
        PictureAndText(face) { side ->
            val icon = if (isPlaying) Design.drawable.ic_pause else Design.drawable.ic_play
            Icon(painterResource(icon), null, Modifier.size(side), if (media == null) face.quiet else face.foreground)
        }
    }
}

@Composable
private fun Cover(face: TileFace, cover: ImageBitmap?, modifier: Modifier, hasIcon: Boolean = true) {
    val shape = RoundedCornerShape(10.dp)
    if (cover != null) {
        Image(cover, null, modifier.clip(shape), contentScale = ContentScale.Crop)
    } else {
        Box(modifier.background(face.foreground.copy(alpha = 0.06f), shape), Alignment.Center) {
            if (hasIcon) FaceIcon(face, 32.dp, face.quiet)
        }
    }
}

@Composable
private fun Track(face: TileFace, media: ComponentState.Media?, align: TextAlign, modifier: Modifier) {
    val typography = MaterialTheme.typography
    Column(modifier) {
        Text(
            media?.title?.ifEmpty { null } ?: face.label ?: stringResource(R.string.tile_nothing_plays),
            Modifier.fillMaxWidth(),
            color = if (media == null) face.quiet else face.foreground,
            style = typography.titleMedium,
            textAlign = align,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        if (!media?.artist.isNullOrEmpty()) {
            Text(
                media.artist,
                Modifier.fillMaxWidth(),
                color = face.quiet,
                style = typography.labelMedium,
                textAlign = align,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
private fun Buttons(media: ComponentState.Media?, onGesture: (Gesture) -> Unit, side: Dp, color: Color) {
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
        PreviousButton(media, onGesture, side, color)
        PlayButton(media, onGesture, side, color)
        NextButton(media, onGesture, side, color)
    }
}

@Composable
private fun PreviousButton(media: ComponentState.Media?, onGesture: (Gesture) -> Unit, side: Dp, color: Color) =
    MediaButton(Design.drawable.ic_skip_back, R.string.tile_previous, side, color, media?.canPrevious == true) {
        onGesture(Gesture.Previous)
    }

@Composable
private fun NextButton(media: ComponentState.Media?, onGesture: (Gesture) -> Unit, side: Dp, color: Color) =
    MediaButton(Design.drawable.ic_skip_forward, R.string.tile_next, side, color, media?.canNext == true) {
        onGesture(Gesture.Next)
    }

@Composable
private fun PlayButton(media: ComponentState.Media?, onGesture: (Gesture) -> Unit, side: Dp, color: Color) {
    val palette = LocalPalette.current
    val isPlaying = media?.isPlaying == true
    MediaButton(
        if (isPlaying) Design.drawable.ic_pause else Design.drawable.ic_play,
        if (isPlaying) R.string.tile_pause else R.string.tile_play,
        side,
        if (media == null) color else palette.onAccent,
        isEnabled = media != null,
        Modifier.background(if (media == null) color.copy(alpha = 0.06f) else palette.accent, CircleShape),
    ) { onGesture(Gesture.PlayPause) }
}

@Composable
private fun MediaButton(
    @DrawableRes icon: Int,
    @StringRes name: Int,
    side: Dp,
    color: Color,
    isEnabled: Boolean,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val feel = LocalFeel.current
    IconButton(
        onClick = {
            feel.press()
            onClick()
        },
        modifier = modifier.size(side),
        enabled = isEnabled,
    ) {
        val tint = if (isEnabled) color else color.copy(alpha = 0.3f)
        Icon(painterResource(icon), stringResource(name), Modifier.size(side * 0.45f), tint)
    }
}
