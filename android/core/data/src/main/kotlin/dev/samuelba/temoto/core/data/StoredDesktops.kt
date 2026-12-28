package dev.samuelba.temoto.core.data

import androidx.datastore.core.DataMigration
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.MutablePreferences
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import dev.samuelba.temoto.core.domain.DesktopRepository
import dev.samuelba.temoto.core.model.Address
import dev.samuelba.temoto.core.model.PairedDesktop
import kotlinx.coroutines.flow.Flow
import kotlinx.serialization.Serializable
import javax.inject.Inject

@Serializable
private data class StoredDesktop(
    val fingerprint: String,
    val name: String,
    val addresses: List<StoredAddress>,
    val version: String? = null,
)

@Serializable
private data class StoredAddress(val host: String, val port: Int)

@Serializable
private data class StoredPairings(val chosen: String, val desktops: List<StoredDesktop>)

/** Whichever is [chosen], or the first if that one is gone. */
internal data class Pairings(private val chosen: String?, val all: List<PairedDesktop>) {
    val desktop = all.find { it.fingerprint == chosen } ?: all.firstOrNull()
}

internal class StoredDesktops @Inject constructor(private val store: DataStore<Preferences>) : DesktopRepository {

    override val desktops: Flow<List<PairedDesktop>> = store.read { it.pairings().all }

    override val desktop: Flow<PairedDesktop?> = store.read { it.pairings().desktop }

    override suspend fun save(desktop: PairedDesktop) = change { before ->
        val isKnown = before.all.any { it.fingerprint == desktop.fingerprint }
        val all = if (isKnown) before.all.with(desktop.fingerprint) { desktop } else before.all + desktop
        Pairings(desktop.fingerprint, all)
    }

    override suspend fun choose(fingerprint: String) = change { it.copy(chosen = fingerprint) }

    override suspend fun forget(fingerprint: String) {
        store.edit { preferences ->
            val before = preferences.pairings()
            preferences.put(before.copy(all = before.all.filter { it.fingerprint != fingerprint }))
            OF_ONE_DESKTOP.forEach { preferences -= it.of(fingerprint) }
        }
    }

    override suspend fun update(fingerprint: String, change: (PairedDesktop) -> PairedDesktop): PairedDesktop? =
        store.edit { preferences ->
            val before = preferences.pairings()
            preferences.put(before.copy(all = before.all.with(fingerprint, change)))
        }.pairings().all.find { it.fingerprint == fingerprint }

    private suspend fun change(change: (Pairings) -> Pairings) {
        store.edit { it.put(change(it.pairings())) }
    }

    private fun List<PairedDesktop>.with(fingerprint: String, change: (PairedDesktop) -> PairedDesktop) =
        map { if (it.fingerprint == fingerprint) change(it) else it }
}

private val PAIRINGS = stringPreferencesKey("desktops")

internal fun Preferences.pairings(): Pairings =
    this[PAIRINGS]?.stored<StoredPairings>()?.let { Pairings(it.chosen, it.desktops.map(StoredDesktop::toModel)) }
        ?: Pairings(null, emptyList())

private fun MutablePreferences.put(pairings: Pairings) {
    val chosen = pairings.desktop
    if (chosen == null) {
        this -= PAIRINGS
    } else {
        val stored = StoredPairings(chosen.fingerprint, pairings.all.map(PairedDesktop::toStored))
        this[PAIRINGS] = StoredJson.encodeToString(stored)
    }
}

private fun StoredDesktop.toModel() =
    PairedDesktop(fingerprint, name, addresses.map { Address(it.host, it.port) }, version)

private fun PairedDesktop.toStored() =
    StoredDesktop(fingerprint, name, addresses.map { StoredAddress(it.host, it.port) }, version)

/** What is kept for each desktop by itself, because components of two desktops can have the same ID. */
internal enum class OfOneDesktop(private val key: String) {
    RUNS("timers"),
    TIMES("countdown_times"),
    ENDS("countdown_ends"),
    ;

    /** Where it was kept while there could only be one. */
    val alone = stringPreferencesKey(key)

    fun of(fingerprint: String) = stringPreferencesKey("$key:$fingerprint")
}

private val OF_ONE_DESKTOP = OfOneDesktop.entries

/** Up to 0.3.1 a phone was paired with one desktop. */
internal object FromOneDesktop : DataMigration<Preferences> {

    private val DESKTOP = stringPreferencesKey("desktop")

    override suspend fun shouldMigrate(currentData: Preferences) = DESKTOP in currentData

    override suspend fun migrate(currentData: Preferences): Preferences = currentData.toMutablePreferences().apply {
        this[DESKTOP]?.stored<StoredDesktop>()?.toModel()?.let { desktop ->
            put(Pairings(desktop.fingerprint, listOf(desktop)))
            OF_ONE_DESKTOP.forEach { kept -> this[kept.alone]?.let { this[kept.of(desktop.fingerprint)] = it } }
        }
        OF_ONE_DESKTOP.forEach { this -= it.alone }
        this -= DESKTOP
    }

    override suspend fun cleanUp() = Unit
}
