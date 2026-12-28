package dev.samuelba.temoto.core.data

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.core.handlers.ReplaceFileCorruptionHandler
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.emptyPreferences
import androidx.datastore.preferences.preferencesDataStoreFile
import dagger.Binds
import dagger.Module
import dagger.Provides
import dagger.hilt.InstallIn
import dagger.hilt.android.qualifiers.ApplicationContext
import dagger.hilt.components.SingletonComponent
import dev.samuelba.temoto.core.domain.Alarm
import dev.samuelba.temoto.core.domain.BatteryRepository
import dev.samuelba.temoto.core.domain.Bell
import dev.samuelba.temoto.core.domain.Clock
import dev.samuelba.temoto.core.domain.DesktopRepository
import dev.samuelba.temoto.core.domain.Presence
import dev.samuelba.temoto.core.domain.SettingsRepository
import dev.samuelba.temoto.core.domain.TimerRepository
import javax.inject.Singleton

@Module
@InstallIn(SingletonComponent::class)
internal abstract class DataBindings {
    @Binds
    abstract fun settings(impl: StoredSettings): SettingsRepository

    @Binds
    abstract fun desktops(impl: StoredDesktops): DesktopRepository

    @Binds
    abstract fun timers(impl: StoredTimers): TimerRepository

    @Binds
    abstract fun battery(impl: SystemBattery): BatteryRepository

    @Binds
    abstract fun presence(impl: SystemPresence): Presence

    @Binds
    abstract fun bell(impl: SystemBell): Bell

    @Binds
    abstract fun alarm(impl: SystemAlarm): Alarm
}

@Module
@InstallIn(SingletonComponent::class)
internal object DataProviders {
    @Provides
    @Singleton
    fun preferences(@ApplicationContext context: Context): DataStore<Preferences> = PreferenceDataStoreFactory.create(
        corruptionHandler = ReplaceFileCorruptionHandler { emptyPreferences() },
        migrations = listOf(FromOneDesktop),
    ) { context.preferencesDataStoreFile("temoto") }

    @Provides
    fun clock(): Clock = Clock(System::currentTimeMillis)
}
