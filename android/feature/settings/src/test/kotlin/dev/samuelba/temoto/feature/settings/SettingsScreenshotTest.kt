package dev.samuelba.temoto.feature.settings

import android.graphics.Bitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import dev.samuelba.temoto.core.domain.Bell.Readiness
import dev.samuelba.temoto.core.model.ClockAfter
import dev.samuelba.temoto.core.model.Dial
import dev.samuelba.temoto.core.model.DimAfter
import dev.samuelba.temoto.core.model.PairedDesktop
import dev.samuelba.temoto.core.model.Settings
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
    private var gets = 0
    private var asks = 0

    private fun shoot(name: String, desktop: String? = "Workshop", version: String? = "0.1.0", settings: Settings = Settings(), readiness: Readiness = Readiness.READY) {
        val paired = desktop?.let { PairedDesktop("ab", it, emptyList(), version) }
        show(name, SettingsUiState(settings, listOfNotNull(paired), paired, readiness = readiness))
    }

    private fun show(name: String, state: SettingsUiState) {
        compose.setContent { SettingsScreen(state, "0.1.0", events::add, {}, {}, { gets++ }, { asks++ }) }
        val directory = File("build/screenshots").apply { mkdirs() }
        val picture = compose.onRoot().captureToImage().asAndroidBitmap()
        File(directory, "$name.png").outputStream().use { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    @Test
    fun `a newer computer`() {
        shoot("settings_update", version = "0.2.0")
        compose.onNodeWithText("Get Temoto 0.2.0").performClick()
        assertEquals(1, gets)
    }

    @Test
    fun dark() {
        shoot("settings_dark")
        compose.onNodeWithText("Update").assertDoesNotExist()
        compose.onNodeWithText("Vibrate on touch").performClick()
        compose.onNodeWithText("Forget this computer").performClick()
        assertEquals(listOf(SettingsEvent.HapticsChanged(false), SettingsEvent.ForgetAsked), events)
    }

    @Test
    @Config(qualifiers = "w800dp-h1280dp-notnight-hdpi")
    fun `light tablet`() = shoot("settings_light_tablet", desktop = null)

    @Test
    fun `the time until it dims is chosen`() {
        shoot("settings_dim")
        compose.onNodeWithText("15 min").performClick()
        assertEquals(listOf(SettingsEvent.DimAfterChanged(DimAfter.FIFTEEN_MINUTES)), events)
    }

    @Test
    fun `whether the first touch does something is chosen`() {
        shoot("settings_touch")
        compose.onNodeWithText("React to the first touch while dimmed").performScrollTo().performClick()
        assertEquals(listOf(SettingsEvent.TouchWhileDimChanged(false)), events)
    }

    @Test
    fun `the time until only a clock is left is chosen`() {
        shoot("settings_clock")
        compose.onNodeWithText("60 min").performScrollTo().performClick()
        compose.onNodeWithText("Wake up when the computer turns the page").performScrollTo().performClick()
        val changed = listOf(SettingsEvent.ClockAfterChanged(ClockAfter.ONE_HOUR), SettingsEvent.WakeOnTurnChanged(false))
        assertEquals(changed, events)
    }

    @Test
    fun `the face of the clock is chosen`() {
        shoot("settings_dial", settings = Settings(clockDial = Dial.STATION))
        compose.onNodeWithText("Mondaine", substring = true).assertExists()
        compose.onNodeWithText("Analog").performScrollTo().performClick()
        compose.onNodeWithText("Digital").performScrollTo().performClick()
        assertEquals(listOf(SettingsEvent.ClockDialChanged(Dial.PLAIN), SettingsEvent.ClockDialChanged(null)), events)
    }

    @Test
    fun `without a clock there is no face to choose`() {
        shoot("settings_no_clock", settings = Settings(clockAfter = ClockAfter.NEVER))
        compose.onNodeWithText("Railway").assertDoesNotExist()
    }

    @Test
    fun `what never dims shows no clock either`() {
        shoot("settings_never_dim", settings = Settings(dimAfter = DimAfter.NEVER))
        compose.onNodeWithText("60 min").assertDoesNotExist()
        compose.onNodeWithText("React to the first touch while dimmed").assertDoesNotExist()
    }

    @Test
    fun `switches between computers`() {
        val desktops = listOf(PairedDesktop("ab", "Workshop", emptyList()), PairedDesktop("cd", "Attic", emptyList()))
        show("settings_computers", SettingsUiState(desktops = desktops, desktop = desktops.last()))
        compose.onNodeWithText("Forget Attic").assertExists()
        compose.onNodeWithText("Workshop").performClick()
        assertEquals(listOf(SettingsEvent.DesktopChosen("ab")), events)
    }

    @Test
    fun `says what countdowns need to ring`() {
        shoot("settings_late", readiness = Readiness.LATE)
        compose.onNodeWithText("Ring on time while Temoto is closed").performScrollTo().performClick()
        assertEquals(1, asks)
    }

    @Test
    fun `nothing dims if the phone turns off its screen`() {
        shoot("settings_screen_off", settings = Settings(keepScreenOn = false))
        compose.onNodeWithText("15 min").assertDoesNotExist()
    }

    @Test
    @Config(qualifiers = "w320dp-h640dp-xhdpi", fontScale = 1.3f)
    fun `fits a small phone`() = shoot("settings_small")
}
