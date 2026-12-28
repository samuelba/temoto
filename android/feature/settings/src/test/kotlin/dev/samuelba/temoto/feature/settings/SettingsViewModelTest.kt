package dev.samuelba.temoto.feature.settings

import app.cash.turbine.test
import dev.samuelba.temoto.core.domain.Bell
import dev.samuelba.temoto.core.model.DimAfter
import dev.samuelba.temoto.core.model.PairedDesktop
import dev.samuelba.temoto.core.model.Settings
import dev.samuelba.temoto.core.testing.FakeBell
import dev.samuelba.temoto.core.testing.FakeDesktopRepository
import dev.samuelba.temoto.core.testing.FakePairingRepository
import dev.samuelba.temoto.core.testing.FakeSettingsRepository
import dev.samuelba.temoto.core.testing.MainDispatcherRule
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

class SettingsViewModelTest {

    @get:Rule
    val main = MainDispatcherRule()

    private val settings = FakeSettingsRepository()
    private val pairing = FakePairingRepository()
    private val bell = FakeBell(Bell.Readiness.MUTED)
    private val model by lazy {
        val desktops = FakeDesktopRepository(PairedDesktop("ab", "Workshop", emptyList(), "0.2.0"))
        SettingsViewModel(settings, pairing, bell, desktops)
    }

    @Test
    fun `switches are stored`() {
        model.onEvent(SettingsEvent.HapticsChanged(false))
        model.onEvent(SettingsEvent.KeepScreenOnChanged(false))
        model.onEvent(SettingsEvent.DimAfterChanged(DimAfter.ONE_MINUTE))
        model.onEvent(SettingsEvent.CountdownSoundChanged(false))
        val changed = Settings(
            haptics = false, keepScreenOn = false, dimAfter = DimAfter.ONE_MINUTE, countdownSound = false,
        )
        assertEquals(changed, settings.settings.value)
    }

    @Test
    fun `looks again at what is allowed`() = runTest {
        model.state.test {
            assertEquals(Bell.Readiness.MUTED, expectMostRecentItem().readiness)
            bell.readiness = Bell.Readiness.LATE
            model.onEvent(SettingsEvent.Shown)
            assertEquals(Bell.Readiness.LATE, awaitItem().readiness)
        }
    }

    @Test
    fun `the computer is forgotten only after asking`() = runTest {
        model.state.test {
            val first = expectMostRecentItem()
            assertEquals("Workshop" to "0.2.0", first.desktop to first.desktopVersion)
            model.onEvent(SettingsEvent.ForgetAsked)
            assertTrue(awaitItem().isForgetting)
            model.onEvent(SettingsEvent.ForgetCancelled)
            assertFalse(awaitItem().isForgetting)
            assertFalse(pairing.isForgotten)
            model.onEvent(SettingsEvent.ForgetAsked)
            awaitItem()
            model.onEvent(SettingsEvent.ForgetConfirmed)
            assertFalse(awaitItem().isForgetting)
            assertTrue(pairing.isForgotten)
        }
    }
}
