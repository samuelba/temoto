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
import dagger.hilt.android.qualifiers.ApplicationContext
import dev.samuelba.temoto.core.domain.Bell
import dev.samuelba.temoto.core.domain.Bell.Readiness
import dev.samuelba.temoto.core.domain.Clock
import dev.samuelba.temoto.core.domain.Presence
import dev.samuelba.temoto.core.domain.SettingsRepository
import dev.samuelba.temoto.core.domain.TimerRepository
import dev.samuelba.temoto.core.model.ComponentId
import dev.samuelba.temoto.core.model.CountdownEnd
import dev.samuelba.temoto.core.model.CountdownEnds
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.Serializable
import javax.inject.Inject
import javax.inject.Singleton

@Serializable
private data class StoredEnd(val at: Long, val seconds: Long, val label: String? = null)

/** Which countdown a notification is about. */
internal data class Ringing(val desktop: String, val component: ComponentId) {
    val tag get() = "$desktop/${component.value}"

    companion object {
        fun parse(tag: String?): Ringing? {
            val component = tag?.substringAfter('/', "")?.toLongOrNull() ?: return null
            return Ringing(tag.substringBefore('/'), ComponentId(component))
        }
    }
}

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

    override suspend fun plan(ends: CountdownEnds) = lock.withLock {
        val now = clock.now()
        store.edit { it.put(ends.copy(byComponent = ends.byComponent.filterValues { end -> end.at > now })) }
        waitForNext()
    }

    /** Rings for what has ended since, and waits for what is next. */
    suspend fun ringDue() = lock.withLock {
        val now = clock.now()
        val shown = store.data.first().pairings().desktop?.fingerprint.takeIf { presence.isInFront.value }
        val withSound = settings.settings.first().countdownSound
        var due = emptyList<CountdownEnds>()
        store.edit { preferences ->
            val all = preferences.ends()
            due = all.map { ends -> ends.copy(byComponent = ends.byComponent.filterValues { it.at <= now }) }
            all.forEach { ends -> preferences.put(ends.copy(byComponent = ends.byComponent.filterValues { it.at > now })) }
        }
        due.filter { it.desktop != shown }.forEach { (desktop, ends) ->
            ends.filterValues { now - it.at < OF_INTEREST }
                .forEach { (component, end) -> ring(Ringing(desktop, component), end, withSound) }
        }
        waitForNext()
    }

    suspend fun stop(ringing: Ringing) {
        notifications.cancel(ringing.tag, NOTIFICATION)
        timers.update(ringing.desktop, ringing.component) { null }
    }

    override fun hush(desktop: String) = notifications.activeNotifications
        .filter { Ringing.parse(it.tag)?.desktop == desktop }
        .forEach { notifications.cancel(it.tag, it.id) }

    override fun readiness(): Readiness = when {
        !notifications.areNotificationsEnabled() -> Readiness.MUTED
        !mayBeExact() -> Readiness.LATE
        else -> Readiness.READY
    }

    private fun mayBeExact() = Build.VERSION.SDK_INT < Build.VERSION_CODES.S || alarms.canScheduleExactAlarms()

    private suspend fun waitForNext() {
        val next = store.data.first().ends().flatMap { it.byComponent.values }.minOfOrNull { it.at }
        val intent = receiving(RingReceiver.RING, "next")
        when {
            next == null -> alarms.cancel(intent)
            mayBeExact() -> alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, next, intent)
            else -> alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, next, intent)
        }
    }

    private fun ring(ringing: Ringing, end: CountdownEnd, withSound: Boolean) {
        val stop = Notification.Action.Builder(
            null,
            context.getString(R.string.bell_stop),
            receiving(RingReceiver.STOP, ringing.tag),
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
        notifications.notify(ringing.tag, NOTIFICATION, notification)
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

    /** Intents that only differ in their extras are the same to Android, so each says [about] in its address. */
    private fun receiving(action: String, about: String): PendingIntent {
        val intent = Intent(action, "temoto:$about".toUri(), context, RingReceiver::class.java)
        return PendingIntent.getBroadcast(context, 0, intent, FLAGS)
    }

    private fun Preferences.ends(): List<CountdownEnds> = pairings().all.map { desktop ->
        val stored = this[OfOneDesktop.ENDS.of(desktop.fingerprint)]?.stored<Map<Long, StoredEnd>>().orEmpty()
        val ends = stored.entries.associate { (id, end) ->
            ComponentId(id) to CountdownEnd(end.at, end.seconds, end.label)
        }
        CountdownEnds(desktop.fingerprint, ends)
    }

    private fun MutablePreferences.put(ends: CountdownEnds) {
        if (pairings().all.none { it.fingerprint == ends.desktop }) return
        this[OfOneDesktop.ENDS.of(ends.desktop)] = StoredJson.encodeToString(
            ends.byComponent.entries.associate { (id, end) -> id.value to StoredEnd(end.at, end.seconds, end.label) },
        )
    }

    private companion object {
        const val NOTIFICATION = 1
        const val RINGS_FOR = 60_000L

        /** The phone may have been off when it ended. */
        const val OF_INTEREST = 60 * 60_000L
        const val FLAGS = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
    }
}
