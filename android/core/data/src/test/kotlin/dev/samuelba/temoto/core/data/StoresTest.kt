package dev.samuelba.temoto.core.data

import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import dev.samuelba.temoto.core.model.Address
import dev.samuelba.temoto.core.model.ChosenTime
import dev.samuelba.temoto.core.model.ComponentId
import dev.samuelba.temoto.core.model.DimAfter
import dev.samuelba.temoto.core.model.PairedDesktop
import dev.samuelba.temoto.core.model.Run
import dev.samuelba.temoto.core.model.Settings
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class StoresTest {

    @get:Rule
    val folder = TemporaryFolder()

    private fun TestScope.store(name: String = "test") =
        PreferenceDataStoreFactory.create(scope = backgroundScope) { folder.root.resolve("$name.preferences_pb") }

    @Test
    fun `settings start as usual and are kept`() = runTest {
        val settings = StoredSettings(store())
        assertEquals(Settings(), settings.settings.first())
        settings.update { it.copy(haptics = false) }
        assertEquals(Settings(haptics = false), settings.settings.first())
        settings.update { it.copy(dimAfter = DimAfter.NEVER) }
        assertEquals(Settings(haptics = false, dimAfter = DimAfter.NEVER), settings.settings.first())
    }

    @Test
    fun `a desktop is kept and forgotten`() = runTest {
        val desktops = StoredDesktops(store())
        val desktop = PairedDesktop("ab".repeat(32), "Workshop", listOf(Address("192.168.1.20", 47810)), "0.2.0")
        assertNull(desktops.desktop.first())
        desktops.save(desktop)
        assertEquals(desktop, desktops.desktop.first())
        assertEquals("Attic", desktops.update(desktop.fingerprint) { it.copy(name = "Attic") }?.name)
        assertNull("another one", desktops.update("cd".repeat(32)) { it.copy(name = "Cellar") })
        assertEquals("Attic", desktops.desktop.first()?.name)
        desktops.save(null)
        assertNull("a forgotten one", desktops.update(desktop.fingerprint) { it })
        assertNull(desktops.desktop.first())
    }

    @Test
    fun `timers are kept one by one`() = runTest {
        val timers = StoredTimers(store())
        timers.update(ComponentId(1)) { Run(startedAt = 5_000) }
        timers.update(ComponentId(2)) { Run(startedAt = null, collected = 300) }
        timers.update(ComponentId(1)) { before -> before?.copy(collected = 7) }
        assertEquals(
            mapOf(ComponentId(1) to Run(5_000, 7), ComponentId(2) to Run(null, 300)),
            timers.runs.first(),
        )
        timers.update(ComponentId(1)) { null }
        assertEquals(setOf(ComponentId(2)), timers.runs.first().keys)
    }

    @Test
    fun `chosen times are kept until the desktop decides again`() = runTest {
        val timers = StoredTimers(store())
        assertEquals(emptyMap<ComponentId, ChosenTime>(), timers.times.first())
        timers.choose(ComponentId(1), ChosenTime(90, insteadOf = 300))
        timers.choose(ComponentId(2), ChosenTime(60, insteadOf = 300))
        timers.choose(ComponentId(2), null)
        assertEquals(mapOf(ComponentId(1) to ChosenTime(90, insteadOf = 300)), timers.times.first())
    }

    @Test
    fun `what cannot be read counts as nothing`() = runTest {
        val store = store()
        store.edit {
            it[stringPreferencesKey("desktop")] = "{\"fingerprint\":"
            it[stringPreferencesKey("timers")] = "[]"
        }
        assertNull(StoredDesktops(store).desktop.first())
        assertEquals(emptyMap<ComponentId, Run>(), StoredTimers(store).runs.first())
    }
}
