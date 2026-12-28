package dev.samuelba.temoto.core.link

import android.content.Context
import android.graphics.Point
import android.hardware.display.DisplayManager
import android.os.Build
import android.view.Display
import dagger.hilt.android.qualifiers.ApplicationContext
import dev.samuelba.temoto.core.link.wire.FromPhone
import dev.samuelba.temoto.core.link.wire.KNOWS
import dev.samuelba.temoto.core.link.wire.PROTOCOL_VERSION
import java.security.KeyStore
import javax.inject.Inject
import kotlin.math.roundToInt

internal class AndroidPhoneCard @Inject constructor(@ApplicationContext private val context: Context) : PhoneCard {

    override fun identity(): KeyStore = PhoneIdentity.load()

    override fun fingerprint(): String = PhoneIdentity.fingerprint()

    override fun forget() = PhoneIdentity.forget()

    override fun hello(): FromPhone.Hello {
        val screen = screen()
        return FromPhone.Hello(
            version = PROTOCOL_VERSION,
            app = context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty(),
            device = name(),
            width = minOf(screen.x, screen.y),
            height = maxOf(screen.x, screen.y),
            knows = KNOWS,
        )
    }

    private fun name(): String {
        val maker = Build.MANUFACTURER.replaceFirstChar(Char::uppercase)
        return if (Build.MODEL.startsWith(maker, ignoreCase = true)) Build.MODEL else "$maker ${Build.MODEL}"
    }

    /** The whole screen in dp, which the deck fills. */
    @Suppress("DEPRECATION") // Only this one works without a window on every version.
    private fun screen(): Point {
        val size = Point()
        context.getSystemService(DisplayManager::class.java).getDisplay(Display.DEFAULT_DISPLAY).getRealSize(size)
        val density = context.resources.displayMetrics.density
        return Point((size.x / density).roundToInt(), (size.y / density).roundToInt())
    }
}
