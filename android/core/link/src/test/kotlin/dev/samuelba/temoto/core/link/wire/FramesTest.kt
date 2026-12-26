package dev.samuelba.temoto.core.link.wire

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.io.EOFException

class FramesTest {

    private fun reader(vararg bytes: Int) = FrameReader(ByteArray(bytes.size) { bytes[it].toByte() }.inputStream())

    @Test
    fun `a message looks the same as from the desktop`() {
        val written = ByteArrayOutputStream().apply { writeMessage("{}".toByteArray()) }.toByteArray()
        assertArrayEquals(byteArrayOf(0, 0, 0, 3, 1, '{'.code.toByte(), '}'.code.toByte()), written)
        val read = FrameReader(written.inputStream()).read() as Frame.Message
        assertEquals("{}", read.json.decodeToString())
    }

    @Test
    fun `a picture carries its id`() {
        val blob = reader(0, 0, 0, 19, 2, *IntArray(16) { 0xAB }, 1, 2).read() as Frame.Blob
        assertEquals("ab".repeat(16), blob.id)
        assertArrayEquals(byteArrayOf(1, 2), blob.bytes)
    }

    @Test
    fun `nonsense and oversized frames are refused`() {
        listOf(
            reader(0, 0, 0, 0, 1),
            reader(0, 0, 0, 1, 9),
            reader(0, 0, 0, 3, 2, 1, 2),
            reader(0xFF, 0xFF, 0xFF, 0xFF, 1),
            reader(0x7F, 0xFF, 0xFF, 0xFF, 1),
        ).forEach { assertThrows(FrameException::class.java) { it.read() } }
        assertThrows(EOFException::class.java) { reader(0, 0).read() }
    }
}
