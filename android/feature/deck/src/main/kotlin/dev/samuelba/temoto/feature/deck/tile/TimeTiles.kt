package dev.samuelba.temoto.feature.deck.tile

import android.text.format.DateFormat
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.withFrameMillis
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.samuelba.temoto.core.designsystem.LocalFeel
import dev.samuelba.temoto.core.designsystem.LocalPalette
import dev.samuelba.temoto.core.model.Control
import dev.samuelba.temoto.core.model.Run
import dev.samuelba.temoto.feature.deck.R
import dev.samuelba.temoto.feature.deck.formatDuration
import dev.samuelba.temoto.feature.deck.formatPrecisely
import dev.samuelba.temoto.feature.deck.formatRemaining
import kotlinx.coroutines.delay
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import dev.samuelba.temoto.core.designsystem.R as Design

/** The wall clock in milliseconds, which tests stop. */
internal val LocalNow = staticCompositionLocalOf<() -> Long> { System::currentTimeMillis }

/** The time, looked at again just after every full second counted from [phase], or after [every] so many milliseconds. */
@Composable
internal fun secondsFrom(phase: Long, isRunning: Boolean = true, every: Long = 1_000): Long =
    ticksFrom(phase, isRunning, every).value

/** The same, to be read only where it matters. */
@Composable
internal fun ticksFrom(phase: Long, isRunning: Boolean = true, every: Long = 1_000): State<Long> {
    val clock = LocalNow.current
    return key(phase, isRunning, every, clock) {
        produceState(clock()) {
            while (isRunning) {
                delay(every - Math.floorMod(value - phase, every))
                value = clock()
            }
        }
    }
}

/** The time, looked at again for every picture the screen shows. */
@Composable
private fun framesOf(isRunning: Boolean): Long {
    val clock = LocalNow.current
    val now by key(isRunning, clock) {
        produceState(clock()) {
            while (isRunning) withFrameMillis { value = clock() }
        }
    }
    return now
}

/** The time of day as the phone shows it, with 12 or 24 hours. */
@Composable
internal fun rememberTimeFormat(withSeconds: Boolean): DateTimeFormatter {
    val context = LocalContext.current
    val locale = LocalConfiguration.current.locales[0]
    return remember(locale, withSeconds) {
        val hour = if (DateFormat.is24HourFormat(context)) "Hm" else "hm"
        formatOf(locale, if (withSeconds) "${hour}s" else hour)
    }
}

private fun formatOf(locale: Locale, skeleton: String) =
    DateTimeFormatter.ofPattern(DateFormat.getBestDateTimePattern(locale, skeleton), locale)

@Composable
internal fun rememberFormat(skeleton: String): DateTimeFormatter {
    val locale = LocalConfiguration.current.locales[0]
    return remember(locale, skeleton) { formatOf(locale, skeleton) }
}

@Composable
internal fun ClockTile(face: TileFace, clock: Control.Clock, modifier: Modifier) {
    val now = secondsFrom(phase = 0)
    val time = rememberTimeFormat(clock.withSeconds)
    val date = rememberFormat(if (face.size.width >= 200.dp) "EEEEdMMMM" else "EEEdMMM")
    val moment = Instant.ofEpochMilli(now).atZone(ZoneId.systemDefault())
    Tile(face, action = null, modifier) {
        Column(
            Modifier.fillMaxSize().padding(horizontal = 14.dp, vertical = 8.dp),
            Arrangement.Center,
            Alignment.CenterHorizontally,
        ) {
            FittingText(time.format(moment), face.foreground, Modifier.weight(1f, fill = false))
            if (clock.withDate && face.size.height >= 60.dp) {
                Text(
                    date.format(moment),
                    color = face.quiet,
                    style = MaterialTheme.typography.labelLarge,
                    textAlign = TextAlign.Center,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/**
 * A tap starts and pauses it, a long press puts it back, or gives it another time if it was not started. It empties
 * as time runs out.
 */
@Composable
internal fun CountdownTile(
    face: TileFace,
    total: Long,
    run: Run?,
    onToggle: () -> Unit,
    onReset: () -> Unit,
    onSetTime: () -> Unit,
    modifier: Modifier,
) {
    val palette = LocalPalette.current
    val now = secondsFrom(phase = run?.endsAt(total) ?: 0, isRunning = run?.isRunning == true)
    val left = (total - (run?.elapsed(now) ?: 0)).coerceAtLeast(0)
    val hasEnded = left == 0L
    val flash = if (hasEnded) flashing() else 0f
    val fill = if (total > 0) left.toFloat() / total else 0f
    TimerTile(
        face = face,
        name = face.label ?: stringResource(R.string.tile_countdown),
        time = formatRemaining(left),
        run = run,
        onToggle = onToggle,
        onReset = onReset,
        modifier = modifier,
        background = if (hasEnded) lerp(palette.accent, face.background, flash) else face.background,
        onSetTime = onSetTime,
    ) {
        if (run != null && !hasEnded) {
            val color = palette.accent.copy(alpha = if (run.isRunning) 0.35f else 0.15f)
            Box(
                Modifier.fillMaxSize().drawBehind {
                    drawRect(color, Offset(0f, size.height * (1 - fill)), Size(size.width, size.height * fill))
                },
            )
        }
    }
}

@Composable
private fun flashing(): Float {
    val transition = rememberInfiniteTransition(label = "ended")
    val flash by transition.animateFloat(
        initialValue = 0f,
        targetValue = 0.7f,
        animationSpec = infiniteRepeatable(tween(600), RepeatMode.Reverse),
        label = "flash",
    )
    return flash
}

@Composable
internal fun StopwatchTile(
    face: TileFace,
    withMillis: Boolean,
    run: Run?,
    onToggle: () -> Unit,
    onReset: () -> Unit,
    modifier: Modifier,
) {
    val phase = run?.startedAt?.minus(run.collected) ?: 0
    val now = secondsFrom(phase, isRunning = run?.isRunning == true)
    val time = formatDuration(run?.elapsed(now) ?: 0)
    TimerTile(
        face = face,
        name = face.label ?: stringResource(R.string.tile_stopwatch),
        time = time,
        run = run,
        onToggle = onToggle,
        onReset = onReset,
        modifier = modifier,
        shownTime = if (withMillis) {
            { formatPrecisely(run?.elapsed(framesOf(run.isRunning)) ?: 0) }
        } else {
            { time }
        },
    )
}

@Composable
private fun TimerTile(
    face: TileFace,
    name: String,
    time: String,
    run: Run?,
    onToggle: () -> Unit,
    onReset: () -> Unit,
    modifier: Modifier,
    background: Color = face.background,
    shownTime: @Composable () -> String = { time },
    onSetTime: (() -> Unit)? = null,
    behind: @Composable BoxScope.() -> Unit = {},
) {
    val isPaused = run != null && !run.isRunning
    val setTime = onSetTime.takeIf { run == null }
    val action = TileAction(
        name = name,
        state = time,
        onLongClick = setTime ?: onReset,
        longClickName = stringResource(if (setTime == null) R.string.tile_reset else R.string.tile_set_time),
        onClick = onToggle,
    )
    Tile(face, action, modifier, background) {
        behind()
        Column(
            Modifier.fillMaxSize().padding(horizontal = 10.dp, vertical = 8.dp),
            Arrangement.spacedBy(4.dp, Alignment.CenterVertically),
            Alignment.CenterHorizontally,
        ) {
            val tint = if (run?.isRunning == true) LocalPalette.current.accent else face.quiet
            if (face.size.height >= 90.dp) FaceIcon(face, (face.shortSide * 0.22f).coerceAtMost(28.dp), tint)
            Digits(shownTime, if (isPaused) face.quiet else face.foreground, Modifier.weight(1f, fill = false))
            if (face.label != null && face.size.height >= 110.dp) {
                Text(face.label, color = face.quiet, style = MaterialTheme.typography.labelMedium, maxLines = 1)
            }
        }
        if (isPaused && face.shortSide >= 120.dp) {
            val feel = LocalFeel.current
            IconButton(
                {
                    feel.press()
                    onReset()
                },
                Modifier.align(Alignment.TopEnd).size(44.dp),
            ) {
                val label = stringResource(R.string.tile_reset)
                Icon(painterResource(Design.drawable.ic_rotate_ccw), label, Modifier.size(18.dp), face.quiet)
            }
        }
    }
}

/** Of its own, so that nothing else is drawn again when only the time has changed. */
@Composable
private fun Digits(time: @Composable () -> String, color: Color, modifier: Modifier) =
    FittingText(time(), color, modifier, max = 48.sp)
