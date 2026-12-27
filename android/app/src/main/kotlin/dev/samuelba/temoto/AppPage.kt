package dev.samuelba.temoto

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.os.Build
import android.widget.Toast
import androidx.core.net.toUri

private const val PLAY_STORE = "com.android.vending"
private const val RELEASES = "https://github.com/samuelba/temoto/releases/latest"

/** Leads to where this app came from. Temoto itself never asks the internet for anything. */
internal fun Context.openAppPage() {
    val page = if (installer() == PLAY_STORE) "market://details?id=$packageName" else RELEASES
    try {
        startActivity(Intent(Intent.ACTION_VIEW, page.toUri()).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    } catch (_: ActivityNotFoundException) {
        Toast.makeText(this, page, Toast.LENGTH_LONG).show()
    }
}

private fun Context.installer(): String? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
    packageManager.getInstallSourceInfo(packageName).installingPackageName
} else {
    @Suppress("DEPRECATION")
    packageManager.getInstallerPackageName(packageName)
}
