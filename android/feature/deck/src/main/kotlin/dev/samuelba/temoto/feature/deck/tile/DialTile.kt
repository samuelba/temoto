package dev.samuelba.temoto.feature.deck.tile

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.samuelba.temoto.core.designsystem.LocalPalette
import dev.samuelba.temoto.core.designsystem.Palette
import dev.samuelba.temoto.core.model.Control
import dev.samuelba.temoto.core.model.Dial
import java.time.Instant
import java.time.LocalTime
import java.time.ZoneId

/** The second hand of a station goes around in this time, and waits at the top for the next minute. */
private const val STATION_ROUND = 58_500f

/** How far out the disc of the second hand is, so that it ends just before the marks of the hours. */
private const val STATION_DISC = 29f

/** Behind the marks on a dark deck: darker than the tile, but not black. */
internal val StationNight = Color(0xFF101216)
internal val StationRed = Color(0xFFEB0000)

/** How often a hand that never stands still is drawn, in milliseconds. */
private const val SWEEP = 40L
private const val MINUTE = 60_000L

/** Where the hands point, in degrees from the top. */
internal data class Hands(val hour: Float, val minute: Float, val second: Float)

internal fun handsAt(time: LocalTime, dial: Dial): Hands {
    val hour = (time.hour % 12 + time.minute / 60f) * 30
    return when (dial) {
        Dial.PLAIN -> Hands(hour, (time.minute + time.second / 60f) * 6, time.second * 6f)
        Dial.STATION -> {
            val millis = time.second * 1_000 + time.nano / 1_000_000
            Hands(hour, time.minute * 6f, (millis / STATION_ROUND).coerceAtMost(1f) * 360)
        }
    }
}

/** The [accent] is that of the second hand, and the [plate] lies behind the marks. */
internal data class DialColors(val ink: Color, val accent: Color, val plate: Color? = null)

internal fun stationColors(palette: Palette) =
    if (palette.isLight) DialColors(Color.Black, StationRed, Color.White) else DialColors(palette.text, StationRed, StationNight)

/** A clock with hands. Lengths are in hundredths of its diameter, as in the desktop's `dial.rs`. */
@Composable
internal fun DialPicture(dial: Dial, colors: DialColors, withSeconds: Boolean, modifier: Modifier = Modifier) {
    val sweeps = dial == Dial.STATION && withSeconds
    // Only read while drawing, so that nothing else is done again when a hand moves.
    val now by ticksFrom(phase = 0, every = if (sweeps) SWEEP else 1_000)
    val minute = Instant.ofEpochMilli(secondsFrom(phase = 0, every = MINUTE)).atZone(ZoneId.systemDefault())
    val time = rememberTimeFormat(withSeconds = false).format(minute)
    Canvas(modifier.aspectRatio(1f, matchHeightConstraintsFirst = true).semantics { contentDescription = time }) {
        val hands = handsAt(Instant.ofEpochMilli(now).atZone(ZoneId.systemDefault()).toLocalTime(), dial)
        colors.plate?.let { drawCircle(it) }
        when (dial) {
            Dial.PLAIN -> drawPlain(hands, withSeconds, colors)
            Dial.STATION -> drawStation(hands, withSeconds, colors)
        }
    }
}

@Composable
internal fun DialTile(face: TileFace, clock: Control.Clock, dial: Dial, modifier: Modifier) {
    val minute = Instant.ofEpochMilli(secondsFrom(phase = 0, every = MINUTE)).atZone(ZoneId.systemDefault())
    val palette = LocalPalette.current
    val colors = when (dial) {
        Dial.PLAIN -> DialColors(face.foreground, palette.accent)
        Dial.STATION -> stationColors(palette)
    }
    val isBelow = clock.withDate && !face.isWide && face.size.height >= 110.dp
    val isBeside = clock.withDate && !isBelow && face.size.width > face.size.height * 1.4f
    val isLong = if (isBeside) face.size.width - face.size.height >= 160.dp else face.size.width >= 200.dp
    val lines = when {
        isBeside && !isLong -> listOf("EEE", "dMMM")
        else -> listOf(if (isLong) "EEEEdMMMM" else "EEEdMMM")
    }
    val date = lines.map { rememberFormat(it).format(minute) }.joinToString("\n")
    Tile(face, action = null, modifier) {
        if (isBeside) {
            Row(
                Modifier.fillMaxSize().padding(8.dp),
                Arrangement.spacedBy(14.dp, Alignment.CenterHorizontally),
                Alignment.CenterVertically,
            ) {
                DialPicture(dial, colors, clock.withSeconds, Modifier.fillMaxHeight())
                Day(date, face.quiet, Modifier.weight(1f, fill = false), maxLines = 2)
            }
        } else {
            Column(
                Modifier.fillMaxSize().padding(8.dp),
                Arrangement.spacedBy(4.dp, Alignment.CenterVertically),
                Alignment.CenterHorizontally,
            ) {
                DialPicture(dial, colors, clock.withSeconds, Modifier.weight(1f, fill = false))
                if (isBelow) Day(date, face.quiet)
            }
        }
    }
}

@Composable
private fun Day(date: String, color: Color, modifier: Modifier = Modifier, maxLines: Int = 1) = Text(
    date,
    modifier,
    color = color,
    autoSize = TextAutoSize.StepBased(minFontSize = 9.sp, maxFontSize = MaterialTheme.typography.labelLarge.fontSize),
    style = MaterialTheme.typography.labelLarge,
    textAlign = TextAlign.Center,
    maxLines = maxLines,
    overflow = TextOverflow.Ellipsis,
)

private fun DrawScope.drawPlain(hands: Hands, withSeconds: Boolean, colors: DialColors) {
    val (ink, accent) = colors
    repeat(12) { hour ->
        if (hour % 3 == 0) line(hour * 30f, 39f, 48f, 2.6f, ink) else line(hour * 30f, 42f, 48f, 1.6f, ink)
    }
    line(hands.hour, 0f, 25f, 4.6f, ink)
    line(hands.minute, 0f, 38f, 3.2f, ink)
    if (withSeconds) line(hands.second, -9f, 42f, 1.2f, accent)
    drawCircle(if (withSeconds) accent else ink, 3 * unit)
}

private fun DrawScope.drawStation(hands: Hands, withSeconds: Boolean, colors: DialColors) {
    val (ink, accent) = colors
    repeat(60) { minute ->
        val isHour = minute % 5 == 0
        if (isHour) block(minute * 6f, 35.5f, 47.5f, 3.5f, ink) else block(minute * 6f, 44f, 47.5f, 1.4f, ink)
    }
    block(hands.hour, -12f, 32f, 6.4f, ink, tip = 5.2f)
    block(hands.minute, -12f, 46f, 5.2f, ink, tip = 3.6f)
    if (withSeconds) {
        block(hands.second, -16.5f, STATION_DISC, 1.4f, accent)
        rotate(hands.second) { drawCircle(accent, 5.25f * unit, up(STATION_DISC)) }
    }
}

private val DrawScope.unit get() = size.minDimension / 100

/** So far from the center towards the top. */
private fun DrawScope.up(length: Float, aside: Float = 0f) = center + Offset(aside * unit, -length * unit)

/** With round ends. */
private fun DrawScope.line(degrees: Float, from: Float, to: Float, width: Float, color: Color) =
    rotate(degrees) { drawLine(color, up(from), up(to), width * unit, StrokeCap.Round) }

/** With square ends, and [tip] wide at the outer one. */
private fun DrawScope.block(
    degrees: Float,
    from: Float,
    to: Float,
    width: Float,
    color: Color,
    tip: Float = width,
) = rotate(degrees) {
    val corners = listOf(up(from, -width / 2), up(to, -tip / 2), up(to, tip / 2), up(from, width / 2))
    val shape = Path().apply {
        corners.forEachIndexed { index, (x, y) -> if (index == 0) moveTo(x, y) else lineTo(x, y) }
        close()
    }
    drawPath(shape, color)
}
