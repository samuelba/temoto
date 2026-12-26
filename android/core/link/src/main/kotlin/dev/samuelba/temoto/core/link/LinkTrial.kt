package dev.samuelba.temoto.core.link

import android.hardware.usb.UsbAccessory
import android.hardware.usb.UsbManager
import android.os.Build
import android.os.ParcelFileDescriptor
import dev.samuelba.temoto.core.link.wire.Frame
import dev.samuelba.temoto.core.link.wire.FromDesktop
import dev.samuelba.temoto.core.link.wire.FromPhone
import dev.samuelba.temoto.core.link.wire.PROTOCOL_VERSION
import java.io.IOException
import java.net.InetSocketAddress
import java.net.Socket
import kotlin.concurrent.thread

/** Greets the desktop, pairs and says that it is alive, until the connection ends. The deck replaces this. */
class LinkTrial {

    fun overUsb(usb: UsbManager, accessory: UsbAccessory, report: (String) -> Unit) {
        val descriptor = usb.openAccessory(accessory) ?: throw IOException("Android did not open the USB connection")
        val socket = StreamSocket(
            AccessoryInputStream(ParcelFileDescriptor.AutoCloseInputStream(descriptor)),
            ParcelFileDescriptor.AutoCloseOutputStream(descriptor),
            onClose = descriptor::close,
        )
        socket.use { talk(it, report) }
    }

    fun overNetwork(host: String, port: Int, report: (String) -> Unit) =
        Socket().use {
            it.connect(InetSocketAddress(host, port), 3_000)
            it.tcpNoDelay = true
            talk(it, report)
        }

    private fun talk(socket: Socket, report: (String) -> Unit) {
        DesktopWire(startTls(socket, PhoneIdentity.load(), desktop = null)).use { wire ->
            val handshake = Handshake(wire, PhoneIdentity.fingerprint())
            val hello = FromPhone.Hello(PROTOCOL_VERSION, "0.1.0", "${Build.MANUFACTURER} ${Build.MODEL}", 411, 914)
            val welcome = handshake.greet(hello) ?: run {
                report("Digits ${handshake.pairWithCode()}")
                handshake.welcome()
            }
            report("Connected to ${welcome.desktop}")
            val speaker = thread {
                runCatching {
                    while (true) {
                        wire.say(FromPhone.Alive)
                        Thread.sleep(5_000)
                    }
                }
            }
            try {
                while (true) if ((wire.hear() as? Frame.Message)?.decode() == FromDesktop.Alive) report("Alive")
            } finally {
                speaker.interrupt()
            }
        }
    }
}
