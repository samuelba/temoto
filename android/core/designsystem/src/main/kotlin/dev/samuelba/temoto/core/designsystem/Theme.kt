package dev.samuelba.temoto.core.designsystem

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.ExperimentalTextApi
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp

@OptIn(ExperimentalTextApi::class)
private fun manrope(weight: FontWeight) = Font(
    resId = R.font.manrope,
    weight = weight,
    variationSettings = FontVariation.Settings(FontVariation.weight(weight.weight)),
)

private val Manrope = FontFamily(
    manrope(FontWeight.Medium),
    manrope(FontWeight.SemiBold),
    manrope(FontWeight.Bold),
    manrope(FontWeight.ExtraBold),
)

private fun TextStyle.manrope(weight: FontWeight) = copy(fontFamily = Manrope, fontWeight = weight)

private val TemotoTypography = Typography().run {
    Typography(
        displayLarge = displayLarge.manrope(FontWeight.ExtraBold),
        displayMedium = displayMedium.manrope(FontWeight.ExtraBold),
        displaySmall = displaySmall.manrope(FontWeight.ExtraBold),
        headlineLarge = headlineLarge.manrope(FontWeight.ExtraBold),
        headlineMedium = headlineMedium.manrope(FontWeight.ExtraBold),
        headlineSmall = headlineSmall.manrope(FontWeight.Bold),
        titleLarge = titleLarge.manrope(FontWeight.Bold),
        titleMedium = titleMedium.manrope(FontWeight.Bold),
        titleSmall = titleSmall.manrope(FontWeight.SemiBold),
        bodyLarge = bodyLarge.manrope(FontWeight.Medium),
        bodyMedium = bodyMedium.manrope(FontWeight.Medium),
        bodySmall = bodySmall.manrope(FontWeight.Medium),
        labelLarge = labelLarge.manrope(FontWeight.Bold),
        labelMedium = labelMedium.manrope(FontWeight.SemiBold),
        labelSmall = labelSmall.manrope(FontWeight.SemiBold),
    )
}

private val TemotoShapes = Shapes(
    extraSmall = RoundedCornerShape(8.dp),
    small = RoundedCornerShape(8.dp),
    medium = RoundedCornerShape(12.dp),
    large = RoundedCornerShape(16.dp),
    extraLarge = RoundedCornerShape(24.dp),
)

private fun Palette.toColorScheme() = (if (isLight) lightColorScheme() else darkColorScheme()).copy(
    primary = accent,
    onPrimary = onAccent,
    primaryContainer = surfaceHighest,
    onPrimaryContainer = text,
    secondary = muted,
    onSecondary = background,
    secondaryContainer = surfaceHighest,
    onSecondaryContainer = text,
    tertiary = warning,
    background = background,
    onBackground = text,
    surface = background,
    onSurface = text,
    surfaceVariant = surfaceHigh,
    onSurfaceVariant = muted,
    surfaceContainerLowest = background,
    surfaceContainerLow = surface,
    surfaceContainer = surface,
    surfaceContainerHigh = surfaceHigh,
    surfaceContainerHighest = surfaceHighest,
    outline = muted,
    outlineVariant = border,
    error = danger,
    onError = onAccent,
)

/** [accent] replaces the brand's own. */
@Composable
fun TemotoTheme(
    isLight: Boolean = !isSystemInDarkTheme(),
    accent: Color? = null,
    content: @Composable () -> Unit,
) {
    val palette = remember(isLight, accent) {
        val usual = if (isLight) Palette.Light else Palette.Dark
        if (accent == null) usual else usual.copy(accent = accent, onAccent = readableOn(accent))
    }
    CompositionLocalProvider(LocalPalette provides palette) {
        MaterialTheme(
            colorScheme = remember(palette) { palette.toColorScheme() },
            typography = TemotoTypography,
            shapes = TemotoShapes,
            content = content,
        )
    }
}
