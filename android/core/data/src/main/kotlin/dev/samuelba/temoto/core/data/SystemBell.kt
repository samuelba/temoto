package dev.samuelba.temoto.core.data

import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.media.AudioAttributes
import android.media.RingtoneManager
import android.os.Build
import androidx.core.content.getSystemService
import androidx.core.net.toUri
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.MutablePreferences
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import dagger.hilt.android.qualifiers.ApplicationContext
import dev.samuelba.temoto.core.domain.Bell
import dev.samuelba.temoto.core.domain.Bell.Readiness
import dev.samuelba.temoto.core.domain.Clock
import dev.samuelba.temoto.core.domain.Presence
import dev.samuelba.temoto.core.domain.SettingsRepository
import dev.samuelba.temoto.core.domain.TimerRepository
import dev.samuelba.temoto.core.model.ComponentId
import dev.samuelba.temoto.core.model.CountdownEnd
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.Serializable
import javax.inject.Inject
import javax.inject.Singleton

@Serializable
private data class StoredEnd(val at: Long, val seconds: Long, val label: String? = null)

/**
 * Notifications that ring like an alarm clock. The ends are stored, because by then the app may be closed or the
 * phone may have been restarted.
 */
@Singleton
internal class SystemBell @Inject constructor(
    @ApplicationContext private val context: Context,
    private val store: DataStore<Preferences>,
    private val settings: SettingsRepository,
    private val timers: TimerRepository,
    private val presence: Presence,
    private val clock: Clock,
) : Bell {

    private val alarms = checkNotNull(context.getSystemService<AlarmManager>())
    private val notifications = checkNotNull(context.getSystemService<NotificationManager>())
    private val lock = Mutex()

    override suspend fun plan(ends: Map<ComponentId, CountdownEnd>) = lock.withLock {
        val now = clock.now()
        store.edit { preferences -> preferences.put(ends.filterValues { it.at > now }) }
        waitForNext()
    }

    /** Rings for what has ended since, and waits for what is next. */
    suspend fun ringDue() = lock.withLock {
        val now = clock.now()
        var due = emptyMap<ComponentId, CountdownEnd>()
        store.edit { preferences ->
            val all = preferences.ends()
            due = all.filterValues { it.at <= now }
            preferences.put(all - due.keys)
        }
        val withSound = settings.settings.first().countdownSound
        if (!presence.isInFront.value) {
            due.filterValues { now - it.at < OF_INTEREST }.forEach { (id, end) -> ring(id, end, withSound) }
        }
        waitForNext()
    }

    suspend fun stop(component: ComponentId) {
        notifications.cancel(component.tag, NOTIFICATION)
        timers.update(component) { null }
    }

    override fun hush() = notifications.cancelAll()

    override fun readiness(): Readiness = when {
        !notifications.areNotificationsEnabled() -> Readiness.MUTED
        !mayBeExact() -> Readiness.LATE
        else -> Readiness.READY
    }

    private fun mayBeExact() = Build.VERSION.SDK_INT < Build.VERSION_CODES.S || alarms.canScheduleExactAlarms()

    private suspend fun waitForNext() {
        val next = store.data.first().ends().values.minOfOrNull { it.at }
        val intent = receiving(RingReceiver.RING, "temoto:next")
        when {
            next == null -> alarms.cancel(intent)
            mayBeExact() -> alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, next, intent)
            else -> alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, next, intent)
        }
    }

    private fun ring(component: ComponentId, end: CountdownEnd, withSound: Boolean) {
        val stop = Notification.Action.Builder(
            null,
            context.getString(R.string.bell_stop),
            receiving(RingReceiver.STOP, "temoto:${component.tag}"),
        ).build()
        val notification = Notification.Builder(context, channel(withSound))
            .setSmallIcon(R.drawable.ic_hourglass)
            .setContentTitle(end.label ?: context.getString(R.string.bell_countdown))
            .setContentText(context.getString(R.string.bell_ended))
            .setCategory(Notification.CATEGORY_ALARM)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setWhen(end.at)
            .setShowWhen(true)
            .setContentIntent(opening())
            .setAutoCancel(true)
            .setTimeoutAfter(RINGS_FOR)
            .addAction(stop)
            .build()
        notification.flags = notification.flags or Notification.FLAG_INSISTENT
        notifications.notify(component.tag, NOTIFICATION, notification)
    }

    /** What a channel does belongs to the user once it is there, so the sound cannot be switched off in it. */
    private fun channel(withSound: Boolean): String {
        val (id, name) = if (withSound) "ring" to R.string.bell_channel else "quiet" to R.string.bell_channel_quiet
        val channel = NotificationChannel(id, context.getString(name), NotificationManager.IMPORTANCE_HIGH).apply {
            enableVibration(true)
            vibrationPattern = SystemAlarm.PATTERN
            val likeAnAlarm = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ALARM).build()
            setSound(RingtoneManager.getDefaultUri(RingtoneManager.TYPE_ALARM).takeIf { withSound }, likeAnAlarm)
        }
        notifications.createNotificationChannel(channel)
        return id
    }

    private fun opening(): PendingIntent? = context.packageManager.getLaunchIntentForPackage(context.packageName)
        ?.let { PendingIntent.getActivity(context, 0, it, FLAGS) }

    /** Intents that only differ in what they carry are the same to Android, so each has its own [address]. */
    private fun receiving(action: String, address: String): PendingIntent {
        val intent = Intent(action, address.toUri(), context, RingReceiver::class.java)
        return PendingIntent.getBroadcast(context, 0, intent, FLAGS)
    }

    private val ComponentId.tag get() = value.toString()

    private fun Preferences.ends(): Map<ComponentId, CountdownEnd> =
        this[ENDS]?.stored<Map<Long, StoredEnd>>().orEmpty()
            .entries.associate { (id, end) -> ComponentId(id) to CountdownEnd(end.at, end.seconds, end.label) }

    private fun MutablePreferences.put(ends: Map<ComponentId, CountdownEnd>) {
        this[ENDS] = StoredJson.encodeToString(
            ends.entries.associate { (id, end) -> id.value to StoredEnd(end.at, end.seconds, end.label) },
        )
    }

    private companion object {
        val ENDS = stringPreferencesKey("countdown_ends")
        const val NOTIFICATION = 1
        const val RINGS_FOR = 60_000L

        /** The phone may have been off when it ended. */
        const val OF_INTEREST = 60 * 60_000L
        const val FLAGS = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
    }
}
