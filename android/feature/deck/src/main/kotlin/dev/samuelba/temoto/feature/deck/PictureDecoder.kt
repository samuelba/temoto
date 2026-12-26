package dev.samuelba.temoto.feature.deck

import android.graphics.BitmapFactory
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import dev.samuelba.temoto.core.model.Picture
import dev.samuelba.temoto.core.model.PictureId

/** Decodes every picture once. Used by one thread at a time. */
internal class PictureDecoder {

    private var decoded = emptyMap<PictureId, ImageBitmap?>()

    fun decode(pictures: Map<PictureId, Picture>): Map<PictureId, ImageBitmap> {
        val kept = decoded.filterKeys(pictures::containsKey)
        var room = MAX_PIXELS - kept.values.sumOf { it?.pixels ?: 0 }
        decoded = pictures.mapValues { (id, picture) ->
            if (id in kept) kept[id] else decode(picture.png, room)?.also { room -= it.pixels }
        }
        return buildMap { decoded.forEach { (id, bitmap) -> if (bitmap != null) put(id, bitmap) } }
    }

    /** Reads the size first: a small file can unfold into a picture that fills the memory. */
    private fun decode(png: ByteArray, room: Int): ImageBitmap? {
        val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(png, 0, png.size, size)
        if (size.outWidth !in 1..MAX_SIDE || size.outHeight !in 1..MAX_SIDE) return null
        if (size.outWidth * size.outHeight > room) return null
        return BitmapFactory.decodeByteArray(png, 0, png.size)?.asImageBitmap()
    }

    private val ImageBitmap.pixels get() = width * height

    private companion object {
        const val MAX_SIDE = 1024

        /** Four bytes each. */
        const val MAX_PIXELS = 24 * 1024 * 1024
    }
}
