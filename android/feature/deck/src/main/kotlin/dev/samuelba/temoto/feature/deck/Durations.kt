package dev.samuelba.temoto.feature.deck

import java.util.Locale

/** `4:07`, or `1:04:07` from an hour on. */
internal fun formatDuration(millis: Long): String {
    val seconds = millis / 1_000
    val (hours, minutes) = seconds / 3_600 to seconds / 60 % 60
    return if (hours > 0) {
        String.format(Locale.ROOT, "%d:%02d:%02d", hours, minutes, seconds % 60)
    } else {
        String.format(Locale.ROOT, "%d:%02d", minutes, seconds % 60)
    }
}

/** The same with thousandths, such as `4:07.123`. */
internal fun formatPrecisely(millis: Long): String =
    formatDuration(millis) + String.format(Locale.ROOT, ".%03d", millis % 1_000)

/** What is left of a countdown. It shows 0:00 only once it has ended. */
internal fun formatRemaining(millis: Long): String = formatDuration((millis.coerceAtLeast(0) + 999) / 1_000 * 1_000)
