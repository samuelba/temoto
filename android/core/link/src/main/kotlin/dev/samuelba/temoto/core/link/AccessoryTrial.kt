package dev.samuelba.temoto.core.link

import android.hardware.usb.UsbAccessory
import android.hardware.usb.UsbManager
import android.os.ParcelFileDescriptor
import java.io.DataInputStream
import java.io.IOException
import javax.net.ssl.SSLSocket
import kotlin.concurrent.thread
import kotlin.random.Random
import kotlin.system.measureNanoTime

/** Sends blocks of awkward sizes over TLS over USB and checks that the desktop echoes them. */
class AccessoryTrial(private val usb: UsbManager) {

    fun run(accessory: UsbAccessory, report: (String) -> Unit) {
        val descriptor = usb.openAccessory(accessory) ?: throw IOException("Android did not open the USB connection")
        val socket = StreamSocket(
            AccessoryInputStream(ParcelFileDescriptor.AutoCloseInputStream(descriptor)),
            ParcelFileDescriptor.AutoCloseOutputStream(descriptor),
            onClose = descriptor::close,
        )
        socket.use { startTls(it, PhoneIdentity.load(), desktop = null).use { tls -> exchange(tls, report) } }
    }

    private fun exchange(tls: SSLSocket, report: (String) -> Unit) {
        report("TLS is up: ${tls.session.protocol}, ${tls.session.cipherSuite}")
        val input = DataInputStream(tls.inputStream)
        for (size in SIZES) {
            val sent = Random.nextBytes(size)
            val heard = ByteArray(size)
            val nanos = measureNanoTime {
                // The desktop echoes while it still receives, so both directions must keep moving.
                val writer = thread { runCatching { tls.outputStream.write(sent) } }
                input.readFully(heard)
                writer.join()
            }
            check(sent.contentEquals(heard)) { "$size bytes came back changed" }
            report("$size bytes in ${nanos / 1_000} µs")
        }
        report("Done")
    }

    private companion object {
        /** Around USB packet and TLS record sizes, where stalls would show. */
        val SIZES = (1..64) + (480..520) + listOf(1_002, 1_024, 4_096, 16_362, 16_384, 16_385, 100_000, 1_000_000)
    }
}
