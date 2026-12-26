package dev.samuelba.temoto.core.designsystem

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.RequestPermission
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.platform.LocalContext
import kotlinx.coroutines.delay
import kotlin.time.Duration

/** Android 17 and later ask before an app may talk to the local network. */
@Composable
fun AskForNetwork(after: Duration = Duration.ZERO, onAnswer: () -> Unit = {}) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.CINNAMON_BUN) return
    val context = LocalContext.current
    val permission = Manifest.permission.ACCESS_LOCAL_NETWORK
    val ask = rememberLauncherForActivityResult(RequestPermission()) { onAnswer() }
    LaunchedEffect(Unit) {
        delay(after)
        if (context.checkSelfPermission(permission) != PackageManager.PERMISSION_GRANTED) {
            ask.launch(permission)
        }
    }
}
