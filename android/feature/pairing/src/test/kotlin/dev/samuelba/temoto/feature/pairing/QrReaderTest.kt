package dev.samuelba.temoto.feature.pairing

import com.google.zxing.BarcodeFormat
import com.google.zxing.LuminanceSource
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.qrcode.QRCodeWriter
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

private const val SIZE = 480

/** Cameras may add bytes at the end of each row. */
private const val STRIDE = 512

class QrReaderTest {

    private val offer = "temoto://pair?v=1&desktop=${"ab".repeat(32)}&secret=${"cd".repeat(16)}&port=47810&at=192.168.1.20"
    private val reader = QrReader()

    private fun picture(dark: Int, light: Int): LuminanceSource {
        val code = QRCodeWriter().encode(offer, BarcodeFormat.QR_CODE, SIZE, SIZE)
        val pixels = ByteArray(STRIDE * SIZE)
        for (y in 0 until SIZE) for (x in 0 until SIZE) {
            pixels[y * STRIDE + x] = (if (code[x, y]) dark else light).toByte()
        }
        return PlanarYUVLuminanceSource(pixels, STRIDE, SIZE, 0, 0, SIZE, SIZE, false)
    }

    @Test
    fun `a code is read`() = assertEquals(offer, reader.read(picture(dark = 20, light = 230)))

    @Test
    fun `a light code on dark is read`() = assertEquals(offer, reader.read(picture(dark = 230, light = 20)))

    @Test
    fun `nothing is seen where nothing is, and the next picture works`() {
        assertNull(reader.read(picture(dark = 128, light = 128)))
        assertEquals(offer, reader.read(picture(dark = 20, light = 230)))
    }
}
