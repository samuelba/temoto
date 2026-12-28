package dev.samuelba.temoto.core.designsystem

import android.Manifest
import android.app.Activity
import android.app.AlarmManager
import android.app.NotificationManager
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.RequestPermission
import androidx.annotation.RequiresApi
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext

/**
 * Asks for what countdowns need to ring while the app is closed, one after the other: first for notifications, and
 * then for alarms at an exact time, which Android only lets users allow in its settings.
 */
@Composable
fun rememberAskToRing(): () -> Unit {
    val context = LocalContext.current
    val activity = LocalActivity.current
    var wasRefused by remember { mutableStateOf(false) }
    val ask = rememberLauncherForActivityResult(RequestPermission()) { isGranted ->
        // After it was refused twice, Android says no without asking.
        val wasAsked = wasRefused || activity?.isRefused() == true
        when {
            isGranted -> context.askForAlarms()
            !wasAsked -> context.openNotificationSettings()
        }
    }
    return {
        val mayNotify = context.getSystemService(NotificationManager::class.java).areNotificationsEnabled()
        when {
            mayNotify -> context.askForAlarms()
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU -> {
                wasRefused = activity?.isRefused() == true
                ask.launch(Manifest.permission.POST_NOTIFICATIONS)
            }
            else -> context.openNotificationSettings()
        }
    }
}

/** Whether it was refused once, so that Android would ask again. */
@RequiresApi(Build.VERSION_CODES.TIRAMISU)
private fun Activity.isRefused() = shouldShowRequestPermissionRationale(Manifest.permission.POST_NOTIFICATIONS)

private fun Context.askForAlarms() {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return
    if (getSystemService(AlarmManager::class.java).canScheduleExactAlarms()) return
    val app = Uri.fromParts("package", packageName, null)
    open(Intent(Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM, app))
}

private fun Context.openNotificationSettings() = open(
    Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, packageName),
)

/** Not every phone has all of these settings. */
private fun Context.open(settings: Intent) = try {
    startActivity(settings)
} catch (_: ActivityNotFoundException) {
}
