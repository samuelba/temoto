package dev.samuelba.temoto.core.data

import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import dev.samuelba.temoto.core.model.Address
import dev.samuelba.temoto.core.model.ChosenTime
import dev.samuelba.temoto.core.model.ClockAfter
import dev.samuelba.temoto.core.model.ComponentId
import dev.samuelba.temoto.core.model.Dial
import dev.samuelba.temoto.core.model.DimAfter
import dev.samuelba.temoto.core.model.PairedDesktop
import dev.samuelba.temoto.core.model.Run
import dev.samuelba.temoto.core.model.Settings
import dev.samuelba.temoto.core.model.Timers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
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
        val clock = Settings(
            touchWhileDim = false, clockAfter = ClockAfter.ONE_HOUR, clockDial = Dial.STATION, wakeOnTurn = false,
        )
        settings.update { clock }
        assertEquals(clock, settings.settings.first())
        settings.update { it.copy(clockDial = null) }
        assertEquals(clock.copy(clockDial = null), settings.settings.first())
    }

    private val workshop =
        PairedDesktop("ab".repeat(32), "Workshop", listOf(Address("192.168.1.20", 47810)), "0.2.0")
    private val attic = PairedDesktop("cd".repeat(32), "Attic", emptyList())

    @Test
    fun `desktops are kept and forgotten one by one`() = runTest {
        val desktops = StoredDesktops(store())
        assertNull(desktops.desktop.first())
        desktops.save(workshop)
        desktops.save(attic)
        assertEquals(listOf(workshop, attic), desktops.desktops.first())
        assertEquals("the latest is chosen", attic, desktops.desktop.first())
        desktops.choose(workshop.fingerprint)
        assertEquals(workshop, desktops.desktop.first())
        assertEquals("Cellar", desktops.update(attic.fingerprint) { it.copy(name = "Cellar") }?.name)
        assertEquals("that does not choose it", workshop, desktops.desktop.first())
        desktops.save(workshop.copy(name = "Garage"))
        assertEquals(listOf("Garage", "Cellar"), desktops.desktops.first().map { it.name })
        desktops.forget(workshop.fingerprint)
        assertEquals("the other one is left", "Cellar", desktops.desktop.first()?.name)
        assertNull("a forgotten one", desktops.update(workshop.fingerprint) { it })
        desktops.forget(attic.fingerprint)
        assertNull(desktops.desktop.first())
    }

    @Test
    fun `timers are kept one by one`() = runTest {
        val store = store()
        StoredDesktops(store).save(workshop)
        val timers = StoredTimers(store)
        val desktop = workshop.fingerprint
        timers.update(desktop, ComponentId(1)) { Run(startedAt = 5_000) }
        timers.update(desktop, ComponentId(2)) { Run(startedAt = null, collected = 300) }
        timers.update(desktop, ComponentId(1)) { before -> before?.copy(collected = 7) }
        val runs = mapOf(ComponentId(1) to Run(5_000, 7), ComponentId(2) to Run(null, 300))
        assertEquals(Timers(desktop, runs), timers.timers.first())
        timers.update(desktop, ComponentId(1)) { null }
        assertEquals(setOf(ComponentId(2)), timers.timers.first()?.runs?.keys)
    }

    @Test
    fun `chosen times are kept until the desktop decides again`() = runTest {
        val store = store()
        StoredDesktops(store).save(workshop)
        val timers = StoredTimers(store)
        val desktop = workshop.fingerprint
        assertEquals(Timers(desktop), timers.timers.first())
        timers.choose(desktop, ComponentId(1), ChosenTime(90, insteadOf = 300))
        timers.choose(desktop, ComponentId(2), ChosenTime(60, insteadOf = 300))
        timers.choose(desktop, ComponentId(2), null)
        assertEquals(mapOf(ComponentId(1) to ChosenTime(90, insteadOf = 300)), timers.timers.first()?.times)
    }

    @Test
    fun `each desktop has its own timers, until it is forgotten`() = runTest {
        val store = store()
        val desktops = StoredDesktops(store)
        val timers = StoredTimers(store)
        assertNull(timers.timers.first())
        desktops.save(workshop)
        desktops.save(attic)
        timers.update(workshop.fingerprint, ComponentId(1)) { Run(startedAt = 5_000) }
        assertEquals(Timers(attic.fingerprint), timers.timers.first())
        desktops.choose(workshop.fingerprint)
        assertEquals(setOf(ComponentId(1)), timers.timers.first()?.runs?.keys)
        desktops.forget(workshop.fingerprint)
        timers.update(workshop.fingerprint, ComponentId(1)) { Run(startedAt = 6_000) }
        desktops.save(workshop)
        assertEquals(Timers(workshop.fingerprint), timers.timers.first())
    }

    @Test
    fun `the only desktop of an older version is taken over`() = runTest {
        val store = store()
        store.edit {
            it[stringPreferencesKey("desktop")] = """{"fingerprint":"${workshop.fingerprint}","name":"Workshop",
                "addresses":[{"host":"192.168.1.20","port":47810}],"version":"0.2.0"}"""
            it[stringPreferencesKey("timers")] = """{"1":{"startedAt":5000,"collected":0}}"""
            it[stringPreferencesKey("countdown_times")] = """{"1":{"seconds":90,"insteadOf":300}}"""
        }
        val before = store.data.first()
        assertTrue(FromOneDesktop.shouldMigrate(before))
        val after = FromOneDesktop.migrate(before)
        assertFalse(FromOneDesktop.shouldMigrate(after))
        store.updateData { after }
        assertEquals(listOf(workshop), StoredDesktops(store).desktops.first())
        val timers = Timers(
            workshop.fingerprint,
            mapOf(ComponentId(1) to Run(5_000)),
            mapOf(ComponentId(1) to ChosenTime(90, insteadOf = 300)),
        )
        assertEquals(timers, StoredTimers(store).timers.first())
    }

    @Test
    fun `what cannot be read counts as nothing`() = runTest {
        val store = store()
        store.edit { it[stringPreferencesKey("desktop")] = "{\"fingerprint\":" }
        store.updateData { FromOneDesktop.migrate(it) }
        assertNull(StoredDesktops(store).desktop.first())
        store.edit { it[stringPreferencesKey("desktops")] = "[]" }
        assertNull(StoredTimers(store).timers.first())
        StoredDesktops(store).save(workshop)
        store.edit { it[stringPreferencesKey("timers:${workshop.fingerprint}")] = "[]" }
        assertEquals(Timers(workshop.fingerprint), StoredTimers(store).timers.first())
    }
}
