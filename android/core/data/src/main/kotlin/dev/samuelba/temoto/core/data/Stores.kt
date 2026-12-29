package dev.samuelba.temoto.core.data

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.emptyPreferences
import androidx.datastore.preferences.core.stringPreferencesKey
import dev.samuelba.temoto.core.domain.SettingsRepository
import dev.samuelba.temoto.core.model.ClockAfter
import dev.samuelba.temoto.core.model.Dial
import dev.samuelba.temoto.core.model.DimAfter
import dev.samuelba.temoto.core.model.Settings
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import java.io.IOException
import javax.inject.Inject

internal fun <T> DataStore<Preferences>.read(value: (Preferences) -> T): Flow<T> = data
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
            preferences[TOUCH_WHILE_DIM] = now.touchWhileDim
            preferences[CLOCK_AFTER] = now.clockAfter.name
            preferences[CLOCK_DIAL] = now.clockDial?.name.orEmpty()
            preferences[WAKE_ON_TURN] = now.wakeOnTurn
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
            touchWhileDim = this[TOUCH_WHILE_DIM] ?: usual.touchWhileDim,
            clockAfter = ClockAfter.entries.find { it.name == this[CLOCK_AFTER] } ?: usual.clockAfter,
            clockDial = Dial.entries.find { it.name == this[CLOCK_DIAL] },
            wakeOnTurn = this[WAKE_ON_TURN] ?: usual.wakeOnTurn,
            countdownSound = this[COUNTDOWN_SOUND] ?: usual.countdownSound,
            wasAskedToRing = this[WAS_ASKED_TO_RING] ?: usual.wasAskedToRing,
        )
    }

    private companion object {
        val HAPTICS = booleanPreferencesKey("haptics")
        val KEEP_SCREEN_ON = booleanPreferencesKey("keep_screen_on")
        val DIM_AFTER = stringPreferencesKey("dim_after")
        val TOUCH_WHILE_DIM = booleanPreferencesKey("touch_while_dim")
        val CLOCK_AFTER = stringPreferencesKey("clock_after")
        val CLOCK_DIAL = stringPreferencesKey("clock_dial")
        val WAKE_ON_TURN = booleanPreferencesKey("wake_on_turn")
        val COUNTDOWN_SOUND = booleanPreferencesKey("countdown_sound")
        val WAS_ASKED_TO_RING = booleanPreferencesKey("was_asked_to_ring")
    }
}
