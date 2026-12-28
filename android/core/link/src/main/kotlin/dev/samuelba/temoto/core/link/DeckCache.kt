package dev.samuelba.temoto.core.link

import dev.samuelba.temoto.core.link.wire.Frame
import dev.samuelba.temoto.core.link.wire.FromDesktop
import dev.samuelba.temoto.core.link.wire.toModel
import dev.samuelba.temoto.core.model.Layout
import dev.samuelba.temoto.core.model.Picture
import dev.samuelba.temoto.core.model.PictureId
import java.io.File
import java.io.IOException

/**
 * The last deck of each desktop with its icons, to be shown before that desktop is reached. What it cannot
 * read or write is as good as not kept, because the desktop says everything again. All of it blocks.
 */
internal class DeckCache(private val folder: File) {

    fun of(fingerprint: String) = KeptDeck(File(folder, fingerprint))

    fun keepOnly(fingerprints: Set<String>) {
        folder.listFiles().orEmpty().filter { it.name !in fingerprints }.forEach(File::deleteRecursively)
    }
}

internal class KeptDeck(folder: File) {

    private val layout = File(folder, "layout.json")
    private val icons = File(folder, "icons")

    fun layout(): Layout? = try {
        (Frame.Message(layout.readBytes()).decode() as? FromDesktop.Layout)?.toModel()
    } catch (_: IOException) {
        null
    } catch (_: IllegalArgumentException) {
        null
    }

    fun icons(): Map<PictureId, Picture> = buildMap {
        for (file in icons.listFiles().orEmpty()) {
            if (!file.name.isHex(ICON_ID)) continue
            try {
                put(PictureId(file.name), Picture(file.readBytes()))
            } catch (_: IOException) {
                continue
            }
        }
    }

    /** Keeps it as the desktop said it, so that a newer app finds in it what this one cannot read. */
    fun keep(message: Frame.Message, icons: Set<PictureId>) {
        write(layout, message.json)
        this.icons.listFiles().orEmpty().filter { PictureId(it.name) !in icons }.forEach(File::delete)
    }

    fun keep(icon: PictureId, picture: Picture) {
        if (icon.value.isHex(ICON_ID)) write(File(icons, icon.value), picture.png)
    }

    /** Under another name first, so that a file is never half written. */
    private fun write(file: File, bytes: ByteArray) {
        val fresh = File(file.path + ".new")
        try {
            if (file.length() == bytes.size.toLong() && file.readBytes().contentEquals(bytes)) return
            file.parentFile?.mkdirs()
            fresh.writeBytes(bytes)
            if (!fresh.renameTo(file)) fresh.delete()
        } catch (_: IOException) {
            fresh.delete()
        }
    }

    private companion object {
        const val ICON_ID = 16
    }
}
