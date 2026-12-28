package dev.samuelba.temoto.core.data

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.MutablePreferences
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import dev.samuelba.temoto.core.domain.TimerRepository
import dev.samuelba.temoto.core.model.ChosenTime
import dev.samuelba.temoto.core.model.ComponentId
import dev.samuelba.temoto.core.model.Run
import dev.samuelba.temoto.core.model.Timers
import kotlinx.coroutines.flow.Flow
import kotlinx.serialization.Serializable
import javax.inject.Inject

@Serializable
private data class StoredRun(val startedAt: Long? = null, val collected: Long = 0)

@Serializable
private data class StoredTime(val seconds: Long, val insteadOf: Long)

internal class StoredTimers @Inject constructor(private val store: DataStore<Preferences>) : TimerRepository {

    override val timers: Flow<Timers?> = store.read { preferences ->
        preferences.pairings().desktop?.fingerprint?.let { Timers(it, preferences.runs(it), preferences.times(it)) }
    }

    override suspend fun update(desktop: String, component: ComponentId, change: (Run?) -> Run?) =
        edit(desktop) { preferences ->
            val before = preferences.runs(desktop)
            val run = change(before[component])
            val now = if (run == null) before - component else before + (component to run)
            preferences[OfOneDesktop.RUNS.of(desktop)] = StoredJson.encodeToString(
                now.entries.associate { (id, run) -> id.value to StoredRun(run.startedAt, run.collected) },
            )
        }

    override suspend fun choose(desktop: String, component: ComponentId, time: ChosenTime?) =
        edit(desktop) { preferences ->
            val before = preferences.times(desktop)
            val now = if (time == null) before - component else before + (component to time)
            preferences[OfOneDesktop.TIMES.of(desktop)] = StoredJson.encodeToString(
                now.entries.associate { (id, time) -> id.value to StoredTime(time.seconds, time.insteadOf) },
            )
        }

    /** Nothing is kept for a desktop that was forgotten meanwhile. */
    private suspend fun edit(desktop: String, change: (MutablePreferences) -> Unit) {
        store.edit { preferences ->
            if (preferences.pairings().all.any { it.fingerprint == desktop }) change(preferences)
        }
    }

    private fun Preferences.runs(desktop: String): Map<ComponentId, Run> =
        this[OfOneDesktop.RUNS.of(desktop)]?.stored<Map<Long, StoredRun>>().orEmpty()
            .entries.associate { (id, run) -> ComponentId(id) to Run(run.startedAt, run.collected) }

    private fun Preferences.times(desktop: String): Map<ComponentId, ChosenTime> =
        this[OfOneDesktop.TIMES.of(desktop)]?.stored<Map<Long, StoredTime>>().orEmpty()
            .entries.associate { (id, time) -> ComponentId(id) to ChosenTime(time.seconds, time.insteadOf) }
}
