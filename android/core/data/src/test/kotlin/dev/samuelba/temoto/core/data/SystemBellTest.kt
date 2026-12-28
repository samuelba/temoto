package dev.samuelba.temoto.core.data

import android.Manifest
import android.app.AlarmManager
import android.app.Application
import android.app.Notification
import android.app.NotificationManager
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import dev.samuelba.temoto.core.domain.Bell.Readiness
import dev.samuelba.temoto.core.domain.Clock
import dev.samuelba.temoto.core.model.ComponentId
import dev.samuelba.temoto.core.model.CountdownEnd
import dev.samuelba.temoto.core.model.CountdownEnds
import dev.samuelba.temoto.core.model.PairedDesktop
import dev.samuelba.temoto.core.model.Run
import dev.samuelba.temoto.core.model.Settings
import dev.samuelba.temoto.core.testing.FakePresence
import dev.samuelba.temoto.core.testing.FakeSettingsRepository
import dev.samuelba.temoto.core.testing.FakeTimerRepository
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowAlarmManager

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class SystemBellTest {

    @get:Rule
    val folder = TemporaryFolder()

    private val tea = ComponentId(3)
    private val pasta = ComponentId(4)
    private val app: Application = RuntimeEnvironment.getApplication()
    private val alarms = shadowOf(app.getSystemService(AlarmManager::class.java))
    private val notifications = shadowOf(app.getSystemService(NotificationManager::class.java))
    private val timers = FakeTimerRepository("ab", mapOf(tea to Run(0), pasta to Run(0)))
    private val settings = FakeSettingsRepository()
    private val presence = FakePresence(isInFront = false)
    private lateinit var desktops: StoredDesktops
    private var now = 0L

    private suspend fun TestScope.bell(): SystemBell {
        val store = PreferenceDataStoreFactory.create(scope = backgroundScope) { folder.root.resolve("a.preferences_pb") }
        desktops = StoredDesktops(store)
        desktops.save(PairedDesktop("cd", "Attic", emptyList()))
        desktops.save(PairedDesktop("ab", "Workshop", emptyList()))
        return SystemBell(app, store, settings, timers, presence, Clock { now })
    }

    @Before
    fun allow() {
        ShadowAlarmManager.setCanScheduleExactAlarms(true)
        shadowOf(app).grantPermissions(Manifest.permission.POST_NOTIFICATIONS)
    }

    private val next get() = alarms.scheduledAlarms.singleOrNull()?.triggerAtMs
    private fun shown(component: ComponentId, desktop: String = "ab"): Notification? =
        notifications.getNotification("$desktop/${component.value}", 1)

    private val both =
        CountdownEnds("ab", mapOf(tea to CountdownEnd(60_000, 60, "Tea"), pasta to CountdownEnd(90_000, 90)))

    @Test
    fun `rings for one after the other`() = runTest {
        val bell = bell()
        bell.plan(both)
        assertEquals(60_000L, next)
        now = 60_010
        bell.ringDue()
        val ringing = checkNotNull(shown(tea))
        assertEquals("Tea", ringing.extras.getString(Notification.EXTRA_TITLE))
        assertTrue("it goes on", ringing.flags and Notification.FLAG_INSISTENT != 0)
        assertNull(shown(pasta))
        assertEquals(90_000L, next)
        bell.stop(checkNotNull(Ringing.parse("ab/3")))
        assertNull(shown(tea))
        assertEquals(setOf(pasta), timers.runs.value.keys)
        now = 90_010
        bell.ringDue()
        assertNotNull(shown(pasta))
        assertNull(next)
    }

    @Test
    fun `is quiet while the app rings by itself`() = runTest {
        val bell = bell()
        bell.plan(both)
        presence.isInFront.value = true
        now = 60_010
        bell.ringDue()
        assertNull(shown(tea))
        assertEquals("the other one may end after it was left", 90_000L, next)
    }

    @Test
    fun `forgets what no longer runs, and what ended long ago`() = runTest {
        val bell = bell()
        bell.plan(both)
        bell.plan(both.copy(byComponent = both.byComponent - tea))
        assertEquals(90_000L, next)
        now = 24 * 60 * 60_000
        bell.ringDue()
        assertNull(shown(pasta))
        bell.plan(both)
        assertNull("the app has shown it", next)
    }

    @Test
    fun `rings for a computer that the app does not show`() = runTest {
        val bell = bell()
        bell.plan(both)
        bell.plan(CountdownEnds("cd", mapOf(tea to CountdownEnd(50_000, 50))))
        assertEquals("both are waited for", 50_000L, next)
        presence.isInFront.value = true
        now = 60_010
        bell.ringDue()
        assertNull(shown(tea))
        assertNotNull(shown(tea, "cd"))
        bell.hush("ab")
        assertNotNull(shown(tea, "cd"))
        bell.hush("cd")
        assertNull(shown(tea, "cd"))
        desktops.forget("ab")
        now = 90_010
        presence.isInFront.value = false
        bell.ringDue()
        assertNull("nobody knows it any more", shown(pasta))
    }

    @Test
    fun `makes no sound if there shall be none`() = runTest {
        val bell = bell()
        settings.settings.value = Settings(countdownSound = false)
        bell.plan(both)
        now = 60_010
        bell.ringDue()
        val channel = app.getSystemService(NotificationManager::class.java)
            .getNotificationChannel(checkNotNull(shown(tea)).channelId)
        assertNull(channel.sound)
        assertTrue(channel.shouldVibrate())
    }

    @Test
    fun `knows what it may do`() = runTest {
        val bell = bell()
        assertEquals(Readiness.READY, bell.readiness())
        ShadowAlarmManager.setCanScheduleExactAlarms(false)
        assertEquals(Readiness.LATE, bell.readiness())
        bell.plan(both)
        assertEquals("late is better than never", 60_000L, next)
        notifications.setNotificationsEnabled(false)
        assertEquals(Readiness.MUTED, bell.readiness())
    }
}
