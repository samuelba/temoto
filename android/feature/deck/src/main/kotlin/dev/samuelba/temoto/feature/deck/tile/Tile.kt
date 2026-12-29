package dev.samuelba.temoto.feature.deck.tile

import androidx.annotation.DrawableRes
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.text.modifiers.TextAutoSizeLayoutScope
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.coerceIn
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.samuelba.temoto.core.designsystem.LocalFeel
import dev.samuelba.temoto.core.designsystem.LocalPalette
import dev.samuelba.temoto.core.designsystem.readableOn
import dev.samuelba.temoto.core.model.Face
import dev.samuelba.temoto.core.model.PictureId
import dev.samuelba.temoto.core.model.Rgb
import dev.samuelba.temoto.feature.deck.toColor

internal val TileShape = RoundedCornerShape(16.dp)

/** How a tile looks, with everything the desktop left out filled in. */
@Immutable
internal data class TileFace(
    val label: String?,
    val icon: ImageBitmap?,
    val isIconTinted: Boolean,
    val background: Color,
    val foreground: Color,
    /** The colors while the component is on. */
    val onBackground: Color,
    val onForeground: Color,
    val size: DpSize,
) {
    /** For what matters less. */
    val quiet get() = foreground.copy(alpha = 0.65f)
    val isWide get() = size.width > size.height * 1.7f
    val shortSide get() = minOf(size.width, size.height)
}

/** [heated] is the background of a gauge that measures as much as it does now, if that gives it one. */
@Composable
internal fun tileFace(face: Face, pictures: Map<PictureId, ImageBitmap>, size: DpSize, heated: Rgb? = null): TileFace {
    val palette = LocalPalette.current
    val background = (heated ?: face.background)?.toColor()
    val onBackground = face.onBackground?.toColor()
    return TileFace(
        label = face.label,
        icon = face.icon?.let { pictures[it.picture] },
        isIconTinted = face.icon?.isTinted ?: true,
        background = background ?: palette.surface,
        foreground = face.foreground?.toColor() ?: background?.let(::readableOn) ?: palette.text,
        onBackground = onBackground ?: palette.accent,
        onForeground = face.onForeground?.toColor() ?: onBackground?.let(::readableOn) ?: palette.onAccent,
        size = size,
    )
}

/** What a tile says to a screen reader, and what a touch does. */
@Immutable
internal data class TileAction(
    val name: String,
    val state: String? = null,
    val isEnabled: Boolean = true,
    val onLongClick: (() -> Unit)? = null,
    val longClickName: String? = null,
    val onClick: () -> Unit,
)

@Composable
internal fun Tile(
    face: TileFace,
    action: TileAction?,
    modifier: Modifier = Modifier,
    background: Color = face.background,
    content: @Composable BoxScope.() -> Unit,
) {
    val feel = LocalFeel.current
    val touches = remember { MutableInteractionSource() }
    val isPressed by touches.collectIsPressedAsState()
    val scale by animateFloatAsState(if (isPressed) 0.96f else 1f, label = "press")
    val color by animateColorAsState(background, label = "background")
    val clicks = if (action == null) Modifier else Modifier
        .semantics {
            contentDescription = action.name
            action.state?.let { stateDescription = it }
        }
        .combinedClickable(
            interactionSource = touches,
            indication = null,
            enabled = action.isEnabled,
            role = Role.Button,
            onLongClickLabel = action.longClickName,
            hapticFeedbackEnabled = false,
            onLongClick = action.onLongClick?.let { reset ->
                {
                    feel.longPress()
                    reset()
                }
            },
            onClick = {
                feel.press()
                action.onClick()
            },
        )
    Box(
        modifier
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(TileShape)
            .background(color)
            .border(1.dp, LocalPalette.current.border, TileShape)
            .then(clicks),
        contentAlignment = Alignment.Center,
        content = content,
    )
}

/** The usual inside of a tile: the picture above the text, or before it when there is more width than height. */
@Composable
internal fun PictureAndText(
    face: TileFace,
    text: String? = face.label,
    detail: String? = null,
    color: Color = face.foreground,
    picture: @Composable (Dp) -> Unit,
) {
    val hasText = text != null || detail != null
    val side = (face.shortSide * if (face.isWide || !hasText) 0.44f else 0.36f).coerceIn(18.dp, 64.dp)
    if (face.isWide) {
        Row(
            Modifier.fillMaxSize().padding(horizontal = 16.dp),
            Arrangement.spacedBy(12.dp, Alignment.CenterHorizontally),
            Alignment.CenterVertically,
        ) {
            picture(side)
            if (hasText) Column { Lines(text, detail, color, TextAlign.Start) }
        }
    } else {
        Column(
            Modifier.fillMaxSize().padding(6.dp),
            Arrangement.spacedBy(face.shortSide * 0.06f, Alignment.CenterVertically),
            Alignment.CenterHorizontally,
        ) {
            picture(side)
            if (hasText && face.size.height >= 64.dp) {
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    Lines(text, detail, color, TextAlign.Center)
                }
            }
        }
    }
}

@Composable
private fun Lines(text: String?, detail: String?, color: Color, align: TextAlign) {
    val typography = MaterialTheme.typography
    if (text != null) {
        Text(
            text,
            color = color,
            style = typography.labelLarge,
            textAlign = align,
            maxLines = if (detail == null) 2 else 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
    if (detail != null) {
        Text(detail, color = color.copy(alpha = 0.65f), style = typography.labelMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** The icon the desktop sent, or [fallback] until it has come. */
@Composable
internal fun FaceIcon(
    face: TileFace,
    side: Dp,
    tint: Color = face.foreground,
    @DrawableRes fallback: Int? = null,
) {
    val icon = face.icon
    if (icon != null) {
        // An app's own icon has its margins built in.
        val drawn = if (face.isIconTinted) side else side * 1.25f
        Image(icon, null, Modifier.size(drawn), colorFilter = ColorFilter.tint(tint).takeIf { face.isIconTinted })
    } else if (fallback != null) {
        Icon(painterResource(fallback), null, Modifier.size(side), tint)
    } else {
        Box(Modifier.size(side))
    }
}

/** One line of text, as large as it fits. */
@Composable
internal fun FittingText(
    text: String,
    color: Color,
    modifier: Modifier = Modifier,
    min: TextUnit = 10.sp,
    max: TextUnit = 72.sp,
    align: TextAlign = TextAlign.Center,
    style: TextStyle = MaterialTheme.typography.displaySmall,
) = FittingText(AnnotatedString(text), color, modifier, min, max, align, style)

@Composable
internal fun FittingText(
    text: AnnotatedString,
    color: Color,
    modifier: Modifier = Modifier,
    min: TextUnit = 10.sp,
    max: TextUnit = 72.sp,
    align: TextAlign = TextAlign.Center,
    style: TextStyle = MaterialTheme.typography.displaySmall,
) = Text(
    text,
    modifier,
    color = color,
    style = style.copy(fontFeatureSettings = "tnum", lineHeight = TextUnit.Unspecified),
    autoSize = remember(min, max, style, LocalDensity.current) { SizeByShape(min, max) },
    textAlign = align,
    maxLines = 1,
    softWrap = false,
)

/** Looks for the size only once for all times of the same shape, as all digits are equally wide. */
private class SizeByShape(min: TextUnit, max: TextUnit) : TextAutoSize {
    private val search = TextAutoSize.StepBased(minFontSize = min, maxFontSize = max, stepSize = 1.sp)
    private var found: Triple<Constraints, String, TextUnit>? = null

    override fun TextAutoSizeLayoutScope.getFontSize(constraints: Constraints, text: AnnotatedString): TextUnit {
        val shape = text.text.map { if (it.isDigit()) '0' else it }.joinToString("")
        found?.let { (room, before, size) -> if (room == constraints && before == shape) return size }
        val size = with(search) { getFontSize(constraints, text) }
        found = Triple(constraints, shape, size)
        return size
    }

    override fun equals(other: Any?) = this === other
    override fun hashCode() = System.identityHashCode(this)
}
