package dev.samuelba.temoto.core.link

import java.io.InputStream

/**
 * Reads the USB accessory. The kernel drops what does not fit the buffer it is given, so every read
 * asks for the largest transfer the desktop may send and keeps the rest for later.
 */
internal class AccessoryInputStream(private val source: InputStream) : InputStream() {

    private val buffer = ByteArray(TRANSFER_SIZE)
    private var position = 0
    private var limit = 0

    override fun read(): Int {
        val single = ByteArray(1)
        return if (read(single, 0, 1) < 0) -1 else single[0].toInt() and 0xFF
    }

    override fun read(target: ByteArray, offset: Int, length: Int): Int {
        if (length == 0) return 0
        while (position == limit) {
            // An empty packet only marks the end of a transfer.
            val count = source.read(buffer)
            if (count < 0) return -1
            position = 0
            limit = count
        }
        val count = minOf(length, limit - position)
        buffer.copyInto(target, offset, position, position + count)
        position += count
        return count
    }

    override fun available() = limit - position

    override fun close() = source.close()

    private companion object {
        const val TRANSFER_SIZE = 16 * 1024
    }
}
