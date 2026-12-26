package dev.samuelba.temoto.core.link

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.InputStream

class AccessoryInputStreamTest {

    /** Hands out one transfer per read and, like the kernel, drops what does not fit. */
    private class Transfers(vararg transfers: ByteArray) : InputStream() {
        private val pending = ArrayDeque(transfers.toList())

        override fun read(): Int = error("a one-byte read would drop the rest of the transfer")

        override fun read(target: ByteArray, offset: Int, length: Int): Int {
            val transfer = pending.removeFirstOrNull() ?: return -1
            val count = minOf(length, transfer.size)
            transfer.copyInto(target, offset, 0, count)
            return count
        }
    }

    @Test
    fun `small reads lose nothing of a large transfer`() {
        val sent = ByteArray(16 * 1024) { it.toByte() }
        val stream = AccessoryInputStream(Transfers(sent, byteArrayOf(-1)))
        val heard = ArrayList<Byte>()
        val piece = ByteArray(5)
        while (true) {
            val count = stream.read(piece)
            if (count < 0) break
            assertTrue(count > 0)
            heard += piece.take(count)
        }
        assertArrayEquals(sent + byteArrayOf(-1), heard.toByteArray())
    }

    @Test
    fun `empty transfers are skipped and bytes are unsigned`() {
        val stream = AccessoryInputStream(Transfers(ByteArray(0), byteArrayOf(-1)))
        assertEquals(255, stream.read())
        assertEquals(-1, stream.read())
    }
}
