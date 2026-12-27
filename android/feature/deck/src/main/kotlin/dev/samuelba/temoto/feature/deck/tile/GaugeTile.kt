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
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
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
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.samuelba.temoto.core.designsystem.LocalPalette
import dev.samuelba.temoto.core.model.ComponentState
import dev.samuelba.temoto.core.model.GaugeView

/** As many points as a graph has when it is full. */
internal const val GRAPH_POINTS = 60

@Composable
internal fun GaugeTile(
    face: TileFace,
    gauge: ComponentState.Gauge?,
    view: GaugeView,
    history: List<Float>,
    modifier: Modifier,
) {
    val text = gauge?.text ?: "–"
    val accent = LocalPalette.current.accent
    Tile(face, action = null, modifier.semantics(mergeDescendants = true) { }) {
        when {
            view == GaugeView.VALUE && face.isWide -> Row(
                Modifier.fillMaxSize().padding(horizontal = 14.dp),
                Arrangement.spacedBy(10.dp),
                Alignment.CenterVertically,
            ) {
                Name(face)
                FittingText(text, face.foreground, max = 28.sp, style = MaterialTheme.typography.titleLarge)
            }
            view == GaugeView.VALUE -> PictureAndText(face, text, face.label) { side -> FaceIcon(face, side) }
            else -> Column(Modifier.fillMaxSize().padding(12.dp), Arrangement.spacedBy(8.dp)) {
                Box(if (view == GaugeView.BAR) Modifier.weight(1f) else Modifier, Alignment.CenterStart) { Head(face, text) }
                if (view == GaugeView.BAR) {
                    Bar(gauge?.fill ?: 0f, accent, face.foreground)
                } else {
                    Graph(history, accent, face.foreground, Modifier.weight(1f).fillMaxWidth())
                }
            }
        }
    }
}

private val TileFace.fitsOneLine get() = size.width >= 160.dp

/** The label beside the value, or above it where there is little room. */
@Composable
private fun Head(face: TileFace, value: String) {
    if (face.fitsOneLine || face.label == null) {
        Row(Modifier.height(24.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Name(face)
            Value(value, face.foreground)
        }
    } else {
        Column {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) { Name(face) }
            Value(value, face.foreground)
        }
    }
}

@Composable
private fun Value(text: String, color: Color) {
    Text(text, color = color, style = MaterialTheme.typography.titleMedium, maxLines = 1)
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
private fun Bar(fill: Float, color: Color, track: Color) {
    val shown by animateFloatAsState(fill, label = "fill")
    Canvas(Modifier.fillMaxWidth().height(8.dp)) {
        val round = CornerRadius(size.height / 2)
        drawRoundRect(track.copy(alpha = 0.12f), cornerRadius = round)
        val length = (size.width * shown).coerceAtLeast(size.height)
        if (shown > 0f) drawRoundRect(color, size = Size(length, size.height), cornerRadius = round)
    }
}

/** The latest value is at the right edge; the scale always goes from nothing to full. */
@Composable
private fun Graph(history: List<Float>, color: Color, grid: Color, modifier: Modifier) {
    Canvas(modifier) {
        val base = size.height - 1.dp.toPx()
        drawLine(grid.copy(alpha = 0.12f), start = center.copy(x = 0f, y = base), end = center.copy(x = size.width, y = base))
        if (history.size < 2) return@Canvas
        val step = size.width / (GRAPH_POINTS - 1)
        val first = size.width - step * (history.size - 1)
        val line = Path()
        history.forEachIndexed { index, value ->
            val x = first + step * index
            val y = base - (base - 2.dp.toPx()) * value
            if (index == 0) line.moveTo(x, y) else line.lineTo(x, y)
        }
        val area = Path().apply {
            addPath(line)
            lineTo(size.width, base)
            lineTo(first, base)
            close()
        }
        drawPath(area, Brush.verticalGradient(listOf(color.copy(alpha = 0.35f), color.copy(alpha = 0.03f))))
        drawPath(line, color, style = Stroke(2.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
    }
}
