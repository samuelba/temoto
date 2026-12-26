package dev.samuelba.temoto.feature.settings

import android.graphics.Bitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File

/** Draws the settings into `build/screenshots`, to be looked at, and touches them. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w393dp-h851dp-night-xhdpi")
class SettingsScreenshotTest {

    @get:Rule
    val compose = createComposeRule()

    private val events = mutableListOf<SettingsEvent>()

    private fun shoot(name: String, desktop: String? = "Workshop") {
        compose.setContent { SettingsScreen(SettingsUiState(desktop = desktop), "0.1.0", events::add, {}, {}) }
        val directory = File("build/screenshots").apply { mkdirs() }
        val picture = compose.onRoot().captureToImage().asAndroidBitmap()
        File(directory, "$name.png").outputStream().use { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    @Test
    fun dark() {
        shoot("settings_dark")
        compose.onNodeWithText("Vibrate on touch").performClick()
        compose.onNodeWithText("Forget this computer").performClick()
        assertEquals(listOf(SettingsEvent.HapticsChanged(false), SettingsEvent.ForgetAsked), events)
    }

    @Test
    @Config(qualifiers = "w800dp-h1280dp-notnight-hdpi")
    fun `light tablet`() = shoot("settings_light_tablet", desktop = null)
}
