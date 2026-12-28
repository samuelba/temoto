package dev.samuelba.temoto.core.data

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.MutablePreferences
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.emptyPreferences
import androidx.datastore.preferences.core.stringPreferencesKey
import dev.samuelba.temoto.core.domain.DesktopRepository
import dev.samuelba.temoto.core.domain.SettingsRepository
import dev.samuelba.temoto.core.domain.TimerRepository
import dev.samuelba.temoto.core.model.Address
import dev.samuelba.temoto.core.model.ChosenTime
import dev.samuelba.temoto.core.model.ComponentId
import dev.samuelba.temoto.core.model.DimAfter
import dev.samuelba.temoto.core.model.PairedDesktop
import dev.samuelba.temoto.core.model.Run
import dev.samuelba.temoto.core.model.Settings
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.serialization.SerializationException
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import java.io.IOException
import javax.inject.Inject

private fun <T> DataStore<Preferences>.read(value: (Preferences) -> T): Flow<T> = data
    .catch { error -> if (error is IOException) emit(emptyPreferences()) else throw error }
    .map(value)
    .distinctUntilChanged()

internal val StoredJson = Json { ignoreUnknownKeys = true }

internal inline fun <reified T> String.stored(): T? = try {
    StoredJson.decodeFromString<T>(this)
} catch (_: SerializationException) {
    null
}

internal class StoredSettings @Inject constructor(private val store: DataStore<Preferences>) : SettingsRepository {

    override val settings: Flow<Settings> = store.read { it.settings() }

    override suspend fun update(change: (Settings) -> Settings) {
        store.edit { preferences ->
            val now = change(preferences.settings())
            preferences[HAPTICS] = now.haptics
            preferences[KEEP_SCREEN_ON] = now.keepScreenOn
            preferences[DIM_AFTER] = now.dimAfter.name
            preferences[COUNTDOWN_SOUND] = now.countdownSound
            preferences[WAS_ASKED_TO_RING] = now.wasAskedToRing
        }
    }

    private fun Preferences.settings(): Settings {
        val usual = Settings()
        return Settings(
            haptics = this[HAPTICS] ?: usual.haptics,
            keepScreenOn = this[KEEP_SCREEN_ON] ?: usual.keepScreenOn,
            dimAfter = DimAfter.entries.find { it.name == this[DIM_AFTER] } ?: usual.dimAfter,
            countdownSound = this[COUNTDOWN_SOUND] ?: usual.countdownSound,
            wasAskedToRing = this[WAS_ASKED_TO_RING] ?: usual.wasAskedToRing,
        )
    }

    private companion object {
        val HAPTICS = booleanPreferencesKey("haptics")
        val KEEP_SCREEN_ON = booleanPreferencesKey("keep_screen_on")
        val DIM_AFTER = stringPreferencesKey("dim_after")
        val COUNTDOWN_SOUND = booleanPreferencesKey("countdown_sound")
        val WAS_ASKED_TO_RING = booleanPreferencesKey("was_asked_to_ring")
    }
}

@Serializable
private data class StoredDesktop(
    val fingerprint: String,
    val name: String,
    val addresses: List<StoredAddress>,
    val version: String? = null,
)

@Serializable
private data class StoredAddress(val host: String, val port: Int)

internal class StoredDesktops @Inject constructor(private val store: DataStore<Preferences>) : DesktopRepository {

    override val desktop: Flow<PairedDesktop?> = store.read { it.desktop() }

    override suspend fun save(desktop: PairedDesktop?) {
        store.edit { it.put(desktop) }
    }

    override suspend fun update(fingerprint: String, change: (PairedDesktop) -> PairedDesktop): PairedDesktop? =
        store.edit { preferences ->
            preferences.desktop()?.takeIf { it.fingerprint == fingerprint }?.let { preferences.put(change(it)) }
        }.desktop()?.takeIf { it.fingerprint == fingerprint }

    private fun Preferences.desktop(): PairedDesktop? = this[DESKTOP]?.stored<StoredDesktop>()?.run {
        PairedDesktop(fingerprint, name, addresses.map { Address(it.host, it.port) }, version)
    }

    private fun MutablePreferences.put(desktop: PairedDesktop?) {
        if (desktop == null) {
            this -= DESKTOP
        } else {
            val addresses = desktop.addresses.map { StoredAddress(it.host, it.port) }
            val stored = StoredDesktop(desktop.fingerprint, desktop.name, addresses, desktop.version)
            this[DESKTOP] = StoredJson.encodeToString(stored)
        }
    }

    private companion object {
        val DESKTOP = stringPreferencesKey("desktop")
    }
}

@Serializable
private data class StoredRun(val startedAt: Long? = null, val collected: Long = 0)

@Serializable
private data class StoredTime(val seconds: Long, val insteadOf: Long)

internal class StoredTimers @Inject constructor(private val store: DataStore<Preferences>) : TimerRepository {

    override val runs: Flow<Map<ComponentId, Run>> = store.read { it.runs() }

    override suspend fun update(component: ComponentId, change: (Run?) -> Run?) {
        store.edit { preferences ->
            val before = preferences.runs()
            val run = change(before[component])
            val now = if (run == null) before - component else before + (component to run)
            preferences[RUNS] = StoredJson.encodeToString(
                now.entries.associate { (id, run) -> id.value to StoredRun(run.startedAt, run.collected) },
            )
        }
    }

    private fun Preferences.runs(): Map<ComponentId, Run> =
        this[RUNS]?.stored<Map<Long, StoredRun>>().orEmpty()
            .entries.associate { (id, run) -> ComponentId(id) to Run(run.startedAt, run.collected) }

    override val times: Flow<Map<ComponentId, ChosenTime>> = store.read { it.times() }

    override suspend fun choose(component: ComponentId, time: ChosenTime?) {
        store.edit { preferences ->
            val before = preferences.times()
            val now = if (time == null) before - component else before + (component to time)
            preferences[TIMES] = StoredJson.encodeToString(
                now.entries.associate { (id, time) -> id.value to StoredTime(time.seconds, time.insteadOf) },
            )
        }
    }

    private fun Preferences.times(): Map<ComponentId, ChosenTime> =
        this[TIMES]?.stored<Map<Long, StoredTime>>().orEmpty()
            .entries.associate { (id, time) -> ComponentId(id) to ChosenTime(time.seconds, time.insteadOf) }

    private companion object {
        val RUNS = stringPreferencesKey("timers")
        val TIMES = stringPreferencesKey("countdown_times")
    }
}
