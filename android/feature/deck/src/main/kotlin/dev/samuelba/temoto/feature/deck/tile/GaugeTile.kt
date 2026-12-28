package dev.samuelba.temoto.feature.deck.tile

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.samuelba.temoto.core.designsystem.LocalPalette
import dev.samuelba.temoto.core.designsystem.isReadable
import dev.samuelba.temoto.core.model.ComponentState
import dev.samuelba.temoto.core.model.GaugeView
import dev.samuelba.temoto.core.model.ValuePair
import dev.samuelba.temoto.feature.deck.GraphPoint
import dev.samuelba.temoto.feature.deck.onOneScale

/** As many points as a graph has when it is full. */
internal const val GRAPH_POINTS = 60

/** While nothing was measured yet. */
private const val NOTHING = "–"

/** Two values are on two lines on a tile narrower than this. */
private val Stacked = 130.dp

@Composable
internal fun GaugeTile(
    face: TileFace,
    gauge: ComponentState.Gauge?,
    view: GaugeView,
    history: List<GraphPoint>,
    modifier: Modifier,
) {
    // The accent may not show on a background that tells how warm it is.
    val accent = if (gauge?.background != null) face.foreground else LocalPalette.current.accent
    val fitsOneLine = face.size.width >= when {
        gauge?.pair != null -> 250.dp
        gauge?.text?.endsWith("bit/s") == true -> 200.dp
        else -> 160.dp
    }
    val said = modifier.clearAndSetSemantics {
        val value = gauge?.pair?.run { "$first, $second $unit".trim() } ?: gauge?.text ?: NOTHING
        contentDescription = listOfNotNull(face.label, value).joinToString(", ")
    }
    Tile(face, action = null, said) {
        if (view == GaugeView.VALUE) {
            ValueOnly(face, gauge, fitsOneLine)
        } else {
            Column(Modifier.fillMaxSize().padding(12.dp), Arrangement.spacedBy(8.dp)) {
                Box(if (view == GaugeView.BAR) Modifier.weight(1f) else Modifier, Alignment.CenterStart) { Head(face, gauge, fitsOneLine) }
                if (view == GaugeView.BAR) {
                    Bars(face, gauge, accent, fitsOneLine)
                } else {
                    Graph(remember(history) { history.onOneScale() }, accent, face, Modifier.weight(1f).fillMaxWidth())
                }
            }
        }
    }
}

@Composable
private fun ValueOnly(face: TileFace, gauge: ComponentState.Gauge?, fitsOneLine: Boolean) {
    val pair = gauge?.pair
    val large = MaterialTheme.typography.titleLarge
    when {
        face.isWide && pair != null && !fitsOneLine -> Column(
            Modifier.fillMaxSize().padding(horizontal = 14.dp),
            Arrangement.Center,
        ) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) { Name(face) }
            FittingText(valueOf(gauge, face), face.foreground, max = 18.sp, style = large)
        }
        face.isWide -> Row(
            Modifier.fillMaxSize().padding(horizontal = 14.dp),
            Arrangement.spacedBy(10.dp),
            Alignment.CenterVertically,
        ) {
            Name(face)
            // Leaves the label its room beside a long value, such as "190 °F".
            val isCut = face.label != null && pair == null
            val room = if (isCut) Modifier.widthIn(max = face.size.width * 0.4f) else Modifier
            FittingText(valueOf(gauge, face), face.foreground, room, max = 28.sp, style = large)
        }
        pair != null -> Column(
            Modifier.fillMaxSize().padding(6.dp),
            Arrangement.spacedBy(4.dp, Alignment.CenterVertically),
            Alignment.CenterHorizontally,
        ) {
            if (face.size.height >= 64.dp) FaceIcon(face, face.shortSide * 0.3f)
            if (face.size.width < Stacked) {
                TwoLines(face, gauge, pair)
            } else {
                FittingText(valueOf(gauge, face), face.foreground, max = 16.sp, style = MaterialTheme.typography.titleMedium)
            }
        }
        else -> PictureAndText(face, gauge?.text ?: NOTHING, face.label) { side -> FaceIcon(face, side) }
    }
}

/** The label beside the value, or above it where there is little room, or none where there is even less. */
@Composable
private fun Head(face: TileFace, gauge: ComponentState.Gauge?, fitsOneLine: Boolean) {
    val pair = gauge?.pair
    val value = valueOf(gauge, face)
    if (pair != null && face.size.width < Stacked) {
        TwoLines(face, gauge, pair)
    } else if (!fitsOneLine && face.size.height < 88.dp) {
        FittingText(value, face.foreground, min = 8.sp, max = 16.sp, style = MaterialTheme.typography.titleMedium)
    } else if (fitsOneLine || face.label == null) {
        Row(Modifier.height(24.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Name(face)
            Value(value, face.foreground)
        }
    } else {
        Column {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) { Name(face) }
            FittingText(value, face.foreground, max = 16.sp, style = MaterialTheme.typography.titleMedium)
        }
    }
}

@Composable
private fun Value(text: AnnotatedString, color: Color) {
    Text(text, color = color, style = MaterialTheme.typography.titleMedium, maxLines = 1)
}

/** Two values below each other, and their unit if there is height for it. */
@Composable
private fun TwoLines(face: TileFace, gauge: ComponentState.Gauge, pair: ValuePair) {
    val (first, second) = colorsOf(face, gauge)
    Column {
        val style = MaterialTheme.typography.labelLarge
        FittingText(pair.first, first, min = 8.sp, max = 14.sp, style = style)
        FittingText(pair.second, second, min = 8.sp, max = 14.sp, style = style)
        if (face.size.height >= 96.dp * LocalDensity.current.fontScale && pair.unit.isNotEmpty()) {
            Text(pair.unit, color = face.quiet, style = MaterialTheme.typography.labelSmall, maxLines = 1)
        }
    }
}

@Composable
private fun valueOf(gauge: ComponentState.Gauge?, face: TileFace): AnnotatedString {
    val pair = gauge?.pair ?: return AnnotatedString(gauge?.text ?: NOTHING)
    val (first, second) = colorsOf(face, gauge)
    return buildAnnotatedString {
        withStyle(SpanStyle(first)) { append(pair.first) }
        withStyle(SpanStyle(face.quiet)) { append(" | ") }
        withStyle(SpanStyle(second)) { append(pair.second) }
        if (pair.unit.isNotEmpty()) append(" ${pair.unit}")
    }
}

/** The colors of two values, which are those of their bars and lines. */
@Composable
private fun colorsOf(face: TileFace, gauge: ComponentState.Gauge): List<Color> {
    val palette = LocalPalette.current
    val second = if (gauge.second != null) palette.second else face.foreground
    return listOf(palette.accent, second).map { if (isReadable(it, face.background)) it else face.foreground }
}

@Composable
private fun RowScope.Name(face: TileFace) {
    if (face.size.width >= 110.dp || face.label == null) FaceIcon(face, 18.dp, face.quiet)
    Text(
        face.label.orEmpty(),
        Modifier.weight(1f),
        color = face.quiet,
        style = MaterialTheme.typography.labelLarge,
        textAlign = TextAlign.Start,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
    )
}

@Composable
private fun Bars(face: TileFace, gauge: ComponentState.Gauge?, color: Color, fitsOneLine: Boolean) {
    val fill = gauge?.fill ?: 0f
    val second = gauge?.second
    if (second == null) {
        Bar(fill, color, face.foreground, 8.dp)
        return
    }
    val (height, gap) = if (fitsOneLine) 6.dp to 4.dp else 3.dp to 2.dp
    Column(verticalArrangement = Arrangement.spacedBy(gap)) {
        Bar(fill, color, face.foreground, height)
        Bar(second, LocalPalette.current.second, face.foreground, height)
    }
}

@Composable
private fun Bar(fill: Float, color: Color, track: Color, height: Dp) {
    val shown by animateFloatAsState(fill, label = "fill")
    Canvas(Modifier.fillMaxWidth().height(height)) {
        val round = CornerRadius(size.height / 2)
        drawRoundRect(track.copy(alpha = 0.12f), cornerRadius = round)
        val length = (size.width * shown).coerceAtLeast(size.height)
        if (shown > 0f) drawRoundRect(color, size = Size(length, size.height), cornerRadius = round)
    }
}

/** The latest value is at the right edge; the scale always goes from nothing to full. */
@Composable
private fun Graph(history: List<GraphPoint>, color: Color, face: TileFace, modifier: Modifier) {
    val other = LocalPalette.current.second
    Canvas(modifier) {
        val base = size.height - 1.dp.toPx()
        drawLine(face.foreground.copy(alpha = 0.12f), start = center.copy(x = 0f, y = base), end = center.copy(x = size.width, y = base))
        if (history.size < 2) return@Canvas
        val step = size.width / (GRAPH_POINTS - 1)
        val first = size.width - step * (history.size - 1)
        fun lineOf(value: (GraphPoint) -> Float?) = Path().apply {
            var isDrawing = false
            history.forEachIndexed { index, point ->
                val x = first + step * index
                val y = value(point)?.let { base - (base - 2.dp.toPx()) * it }
                if (y != null) if (isDrawing) lineTo(x, y) else moveTo(x, y)
                isDrawing = y != null
            }
        }
        val line = lineOf(GraphPoint::fill)
        val area = Path().apply {
            addPath(line)
            lineTo(size.width, base)
            lineTo(first, base)
            close()
        }
        drawPath(area, Brush.verticalGradient(listOf(color.copy(alpha = 0.35f), color.copy(alpha = 0.03f))))
        val stroke = Stroke(2.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round)
        drawPath(lineOf(GraphPoint::second), other, style = stroke)
        drawPath(line, color, style = stroke)
    }
}
