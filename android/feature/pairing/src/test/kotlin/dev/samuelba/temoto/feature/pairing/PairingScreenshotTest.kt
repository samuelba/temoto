package dev.samuelba.temoto.feature.pairing

import android.graphics.Bitmap
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import dev.samuelba.temoto.core.model.Address
import dev.samuelba.temoto.core.model.FoundDesktop
import dev.samuelba.temoto.core.model.PairingFailure
import dev.samuelba.temoto.core.model.PairingStep
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File

/** Draws the pairing into `build/screenshots`, to be looked at, and touches it. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w393dp-h851dp-night-xhdpi")
class PairingScreenshotTest {

    @get:Rule
    val compose = createComposeRule()

    private val events = mutableListOf<PairingEvent>()
    private val workshop = FoundDesktop.OnNetwork("Workshop", listOf(Address("192.168.1.20", 47810)))

    /** A turning circle never stands still, so the test moves the clock by hand. */
    private fun shoot(name: String, state: PairingUiState) {
        compose.mainClock.autoAdvance = false
        compose.setContent { PairingScreen(state, events::add, {}) }
        compose.mainClock.advanceTimeBy(500)
        val directory = File("build/screenshots").apply { mkdirs() }
        val picture = compose.onRoot().captureToImage().asAndroidBitmap()
        File(directory, "$name.png").outputStream().use { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    @Test
    fun choice() {
        shoot("choice", PairingUiState(found = listOf(FoundDesktop.OnUsb, workshop)))
        compose.onNodeWithText("Workshop").performClick()
        assertEquals(PairingEvent.Chosen(workshop), events.last())
    }

    @Test
    fun theCableIsExplainedUntilItIsThere() {
        var found by mutableStateOf(listOf<FoundDesktop>(workshop))
        compose.setContent { PairingScreen(PairingUiState(found = found), events::add, {}) }
        compose.onNodeWithText("Pair over USB", substring = true).assertExists()
        found = listOf(FoundDesktop.OnUsb, workshop)
        compose.onNodeWithText("Pair over USB", substring = true).assertDoesNotExist()
    }

    @Test
    @Config(qualifiers = "w851dp-h393dp-land-notnight-xhdpi")
    fun searching() = shoot("searching_light_turned", PairingUiState())

    @Test
    fun digits() {
        shoot("digits", PairingUiState(step = PairingStep.CompareDigits("048213")))
        compose.onNodeWithText("Yes, the same").performClick()
        assertEquals(PairingEvent.DigitsConfirmed, events.last())
    }

    @Test
    fun failed() = shoot("failed", PairingUiState(step = PairingStep.Failed(PairingFailure.Unreachable)))

    @Test
    fun paired() = shoot("paired", PairingUiState(step = PairingStep.Paired("Workshop")))
}
