package dev.samuelba.temoto.core.link.wire

import dev.samuelba.temoto.core.model.ActionStatus
import dev.samuelba.temoto.core.model.Area
import dev.samuelba.temoto.core.model.ComponentId
import dev.samuelba.temoto.core.model.ComponentState
import dev.samuelba.temoto.core.model.Control
import dev.samuelba.temoto.core.model.Dial
import dev.samuelba.temoto.core.model.Face
import dev.samuelba.temoto.core.model.GaugeView
import dev.samuelba.temoto.core.model.Gesture
import dev.samuelba.temoto.core.model.Grid
import dev.samuelba.temoto.core.model.Icon
import dev.samuelba.temoto.core.model.Layout
import dev.samuelba.temoto.core.model.Orientation
import dev.samuelba.temoto.core.model.Page
import dev.samuelba.temoto.core.model.PageId
import dev.samuelba.temoto.core.model.PictureId
import dev.samuelba.temoto.core.model.Placed
import dev.samuelba.temoto.core.model.PointerButton
import dev.samuelba.temoto.core.model.Progress
import dev.samuelba.temoto.core.model.Refusal
import dev.samuelba.temoto.core.model.Rgb
import dev.samuelba.temoto.core.model.Side
import dev.samuelba.temoto.core.model.ValuePair
import dev.samuelba.temoto.core.model.VolumeControl

/** The desktop believes no more than that. */
private const val FURTHEST = 4096f

internal fun FromDesktop.Layout.toModel() = Layout(
    grid = WireGrid(columns, rows).toModel(),
    orientation = when (orientation) {
        WireOrientation.PORTRAIT -> Orientation.PORTRAIT
        WireOrientation.LANDSCAPE -> Orientation.LANDSCAPE
    },
    isLight = light,
    accent = Rgb.parse(accent),
    pages = pages.map { page ->
        Page(PageId(page.id), page.name, page.components.map { it.toModel() }, page.grid?.toModel())
    },
)

private fun WirePlaced.toModel() = Placed(
    id = ComponentId(id),
    area = Area(area.column, area.row, area.width, area.height),
    control = control.toModel(),
    face = Face(
        label = face.label,
        icon = face.icon?.let { Icon(PictureId(it.blob), it.tint) },
        background = face.background?.let(Rgb::parse),
        foreground = face.foreground?.let(Rgb::parse),
        onBackground = face.onBackground?.let(Rgb::parse),
        onForeground = face.onForeground?.let(Rgb::parse),
    ),
)

private fun WireControl.toModel(): Control = when (this) {
    is WireControl.Volume -> Control.Volume(
        when (control) {
            WireVolumeControl.SLIDER -> VolumeControl.SLIDER
            WireVolumeControl.UP -> VolumeControl.UP
            WireVolumeControl.DOWN -> VolumeControl.DOWN
            WireVolumeControl.MUTE -> VolumeControl.MUTE
        },
    )
    WireControl.Microphone -> Control.Microphone
    WireControl.Media -> Control.Media
    is WireControl.Clock -> Control.Clock(
        withSeconds = seconds,
        withDate = date,
        dial = when (dial) {
            null -> null
            WireDial.PLAIN -> Dial.PLAIN
            WireDial.STATION -> Dial.STATION
        },
    )
    is WireControl.Countdown -> Control.Countdown(seconds)
    is WireControl.Stopwatch -> Control.Stopwatch(withMillis = millis)
    is WireControl.Page -> Control.Page(page?.let(::PageId))
    is WireControl.Button -> Control.Button(mustConfirm = confirm, canHold = hold == true)
    is WireControl.Gauge -> Control.Gauge(view.toModel())
    is WireControl.PhoneBattery -> Control.PhoneBattery(view.toModel())
    is WireControl.Touchpad -> Control.Touchpad(hasButtons = buttons, hasPages = pages)
    WireControl.Unknown -> Control.Unknown
}

private fun WireView.toModel() = when (this) {
    WireView.VALUE -> GaugeView.VALUE
    WireView.BAR -> GaugeView.BAR
    WireView.GRAPH -> GaugeView.GRAPH
}

/** [now] is when it was heard, in milliseconds since 1970. */
internal fun WireState.toModel(now: Long): ComponentState = when (this) {
    is WireState.Audio -> ComponentState.Audio(level.coerceIn(0f, 1f), muted)
    is WireState.Media ->
        ComponentState.Media(
            playing,
            title,
            artist,
            cover?.let(::PictureId),
            canPrevious,
            canNext,
            progress?.takeIf { it.length > 0 }?.run { Progress(position, length, speed, canSeek, since = now) },
        )
    is WireState.Gauge ->
        ComponentState.Gauge(
            fill.coerceIn(0f, 1f),
            text,
            second?.coerceIn(0f, 1f),
            background?.let(Rgb::parse),
            pair = pair?.run { ValuePair(first, second, unit) } ?: second?.let { pairIn(text) },
            full = full?.takeIf { it.isFinite() && it > 0 },
        )
    is WireState.Action -> ComponentState.Action(
        when (status) {
            WireActionStatus.IDLE -> ActionStatus.IDLE
            WireActionStatus.RUNNING -> ActionStatus.RUNNING
            WireActionStatus.DONE -> ActionStatus.DONE
            WireActionStatus.FAILED -> ActionStatus.FAILED
        },
        isOn = on,
        text = text,
    )
    WireState.Unavailable, WireState.Unknown -> ComponentState.Unavailable
}

/** Desktops up to 0.3.1 only say "12.4 + 1.2 GB". */
private fun pairIn(text: String): ValuePair? {
    val (first, rest) = text.split(" + ").takeIf { it.size == 2 } ?: return null
    return ValuePair(first, rest.substringBefore(' '), rest.substringAfter(' ', missingDelimiterValue = ""))
}

internal fun Gesture.toWire(): WireGesture = when (this) {
    Gesture.Tap -> WireGesture.Tap
    is Gesture.Set -> WireGesture.Set(value.coerceIn(0f, 1f))
    Gesture.Previous -> WireGesture.Previous
    Gesture.PlayPause -> WireGesture.PlayPause
    Gesture.Next -> WireGesture.Next
    Gesture.Hold -> WireGesture.Hold
    is Gesture.Move -> WireGesture.Move(x.toDistance(), y.toDistance())
    is Gesture.Scroll -> WireGesture.Scroll(x.toDistance(), y.toDistance())
    is Gesture.Zoom -> WireGesture.Zoom(steps)
    is Gesture.Click -> WireGesture.Click(button.toWire())
    is Gesture.Press -> WireGesture.Press(button.toWire())
    Gesture.Release -> WireGesture.Release
    is Gesture.Swipe -> WireGesture.Swipe(
        when (to) {
            Side.LEFT -> WireSide.LEFT
            Side.RIGHT -> WireSide.RIGHT
            Side.UP -> WireSide.UP
            Side.DOWN -> WireSide.DOWN
        },
    )
}

/** JSON has no word for what is not a number. */
private fun Float.toDistance() = if (isNaN()) 0f else coerceIn(-FURTHEST, FURTHEST)

private fun PointerButton.toWire() = when (this) {
    PointerButton.LEFT -> WirePointerButton.LEFT
    PointerButton.RIGHT -> WirePointerButton.RIGHT
    PointerButton.MIDDLE -> WirePointerButton.MIDDLE
}

internal fun WireRefusal.toModel() = when (this) {
    WireRefusal.VERSION -> Refusal.VERSION
    WireRefusal.NOT_PAIRED -> Refusal.NOT_PAIRED
    WireRefusal.EXPIRED -> Refusal.EXPIRED
    WireRefusal.DECLINED -> Refusal.DECLINED
    WireRefusal.BUSY -> Refusal.BUSY
}

private fun WireGrid.toModel() = Grid(columns.coerceAtLeast(1), rows.coerceAtLeast(1))
