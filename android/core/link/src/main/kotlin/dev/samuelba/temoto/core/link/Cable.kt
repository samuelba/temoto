package dev.samuelba.temoto.core.link

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.hardware.usb.UsbAccessory
import android.hardware.usb.UsbManager
import android.os.ParcelFileDescriptor
import dagger.hilt.android.qualifiers.ApplicationContext
import java.io.IOException
import javax.inject.Inject
import javax.inject.Singleton

/** The desktop at the other end of the USB cable. */
internal interface Cable {
    /** Whether Temoto runs there. */
    fun isPlugged(): Boolean

    /** Opens the connection, or returns null when there is none that may be used. */
    fun open(): StreamSocket?
}

@Singleton
internal class UsbCable @Inject constructor(@ApplicationContext private val context: Context) : Cable {

    private val usb: UsbManager? = context.getSystemService(UsbManager::class.java)
    private var asked = false

    @Synchronized
    override fun isPlugged(): Boolean = (accessory() != null).also { if (!it) asked = false }

    /** Asks the user for the permission once per plugging in. */
    @Synchronized
    override fun open(): StreamSocket? {
        val accessory = accessory()
        if (accessory == null) asked = false
        if (accessory == null || usb == null) return null
        if (!usb.hasPermission(accessory)) {
            if (!asked) ask(accessory)
            return null
        }
        val descriptor = usb.openAccessory(accessory) ?: throw IOException("Android did not open the USB connection")
        val input = ParcelFileDescriptor.AutoCloseInputStream(descriptor)
        val output = ParcelFileDescriptor.AutoCloseOutputStream(descriptor)
        return StreamSocket(AccessoryInputStream(input), output, onClose = {
            // Closing the streams, unlike the descriptor, wakes up a thread that waits on them.
            runCatching(input::close)
            runCatching(output::close)
        })
    }

    private fun accessory(): UsbAccessory? =
        usb?.accessoryList?.firstOrNull { it.manufacturer == MANUFACTURER && it.model == MODEL }

    private fun ask(accessory: UsbAccessory) {
        asked = true
        val intent = Intent(ANSWERED).setPackage(context.packageName)
        // Nobody listens for the answer: the permission is looked up before every use.
        usb?.requestPermission(accessory, PendingIntent.getBroadcast(context, 0, intent, PendingIntent.FLAG_IMMUTABLE))
    }

    private companion object {
        const val MANUFACTURER = "Samuel Bachmann"
        const val MODEL = "Temoto"
        const val ANSWERED = "dev.samuelba.temoto.USB_ANSWERED"
    }
}
