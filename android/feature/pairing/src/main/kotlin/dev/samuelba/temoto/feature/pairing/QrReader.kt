package dev.samuelba.temoto.feature.pairing

import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.LuminanceSource
import com.google.zxing.MultiFormatReader
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.ReaderException
import com.google.zxing.common.HybridBinarizer

/** Reads QR codes on the phone itself, light on dark ones too, as a terminal may show them. */
internal class QrReader {

    private val reader = MultiFormatReader().apply {
        setHints(
            mapOf(
                DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE),
                DecodeHintType.TRY_HARDER to true,
                DecodeHintType.ALSO_INVERTED to true,
            ),
        )
    }

    fun read(picture: LuminanceSource): String? = try {
        reader.decodeWithState(BinaryBitmap(HybridBinarizer(picture))).text
    } catch (_: ReaderException) {
        null
    } finally {
        reader.reset()
    }
}

internal class QrAnalyzer(private val onCode: (String) -> Unit) : ImageAnalysis.Analyzer {

    private val reader = QrReader()

    override fun analyze(image: ImageProxy) = image.use {
        // The first plane holds the brightness.
        val plane = it.planes[0]
        val brightness = ByteArray(plane.buffer.remaining()).also(plane.buffer::get)
        val picture = PlanarYUVLuminanceSource(
            brightness, plane.rowStride, it.height, 0, 0, it.width, it.height, false,
        )
        reader.read(picture)?.let(onCode)
        Unit
    }
}
