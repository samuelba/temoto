package dev.samuelba.temoto.core.designsystem

import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance

/** The same colors as on the desktop, in `crates/temoto-ui/src/lib.rs`. */
@Immutable
data class Palette(
    val isLight: Boolean,
    val background: Color,
    val surface: Color,
    val surfaceHigh: Color,
    val surfaceHighest: Color,
    val border: Color,
    val text: Color,
    val muted: Color,
    val accent: Color,
    val onAccent: Color,
    val success: Color,
    val danger: Color,
    val warning: Color,
) {
    /** For a second value beside one in the accent, which may be of any color. */
    val second: Color
        get() = when {
            accent.blue > accent.red -> warning
            isLight -> Color(0xFF2F74C0)
            else -> Color(0xFF5BA8F5)
        }

    companion object {
        /** Shu, the vermilion of a hanko seal. */
        val Shu = Color(0xFFE4572E)

        val Dark = Palette(
            isLight = false,
            background = Color(0xFF16181D),
            surface = Color(0xFF1D2027),
            surfaceHigh = Color(0xFF242832),
            surfaceHighest = Color(0xFF2C313C),
            border = Color(0x14FFFFFF),
            text = Color(0xFFE6E8EE),
            muted = Color(0xFF9AA1AE),
            accent = Shu,
            onAccent = Color(0xFFFFF8F2),
            success = Color(0xFF4CC38A),
            danger = Color(0xFFEF5B5B),
            warning = Color(0xFFFFC861),
        )

        val Light = Palette(
            isLight = true,
            background = Color(0xFFF4EFE6),
            surface = Color(0xFFFBF8F2),
            surfaceHigh = Color(0xFFEFE8DC),
            surfaceHighest = Color(0xFFE6DDCE),
            border = Color(0x1F1F1D1A),
            text = Color(0xFF1F1D1A),
            muted = Color(0xFF6B655C),
            accent = Shu,
            onAccent = Color(0xFFFFF8F2),
            success = Color(0xFF2F9E6B),
            danger = Color(0xFFD43F3F),
            warning = Color(0xFFB7790B),
        )
    }
}

/** Whether large text in [color] can be read on [background], by WCAG. */
fun isReadable(color: Color, background: Color): Boolean {
    val (one, other) = listOf(color, background).map { it.luminance() + 0.05f }
    return maxOf(one, other) / minOf(one, other) >= 3f
}

/** Dark or light text, whichever reads better on [background]. */
fun readableOn(background: Color): Color =
    if (background.luminance() > 0.4f) Palette.Light.text else Palette.Dark.text

val LocalPalette = staticCompositionLocalOf { Palette.Dark }
