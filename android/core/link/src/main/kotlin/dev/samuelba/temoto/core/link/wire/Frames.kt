package dev.samuelba.temoto.core.link.wire

import dev.samuelba.temoto.core.link.toHex
import java.io.DataInputStream
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.nio.ByteBuffer

/** A message or a picture, as `crates/temoto-protocol/src/frame.rs` cuts them. */
internal sealed interface Frame {
    class Message(val json: ByteArray) : Frame

    /** [id] is 32 hexadecimal digits, as in the messages. */
    class Blob(val id: String, val bytes: ByteArray) : Frame
}

internal class FrameException(message: String) : IOException(message)

internal class FrameReader(input: InputStream) {

    private val input = DataInputStream(input)

    /** Waits for the next frame. Throws [java.io.EOFException] when the desktop closed the connection. */
    fun read(): Frame {
        val length = input.readInt()
        if (length < 1) throw FrameException("a frame is too short")
        val kind = input.readByte()
        val body = length - 1
        val longest = when (kind) {
            MESSAGE -> MAX_MESSAGE
            BLOB -> BLOB_ID + MAX_BLOB
            else -> throw FrameException("a frame has the unknown kind $kind")
        }
        if (body > longest) throw FrameException("a frame of $length bytes is too large")
        if (kind == MESSAGE) return Frame.Message(bytes(body))
        if (body < BLOB_ID) throw FrameException("a frame is too short")
        val id = bytes(BLOB_ID).toHex()
        return Frame.Blob(id, bytes(body - BLOB_ID))
    }

    private fun bytes(count: Int) = ByteArray(count).also(input::readFully)
}

internal fun OutputStream.writeMessage(json: ByteArray) {
    if (json.size > MAX_MESSAGE) throw FrameException("a message of ${json.size} bytes is too large")
    // One write, so the frame leaves in as few TLS records as possible.
    write(ByteBuffer.allocate(5 + json.size).putInt(json.size + 1).put(MESSAGE).put(json).array())
    flush()
}

private const val MESSAGE: Byte = 1
private const val BLOB: Byte = 2
private const val BLOB_ID = 16
private const val MAX_MESSAGE = 4 * 1024 * 1024
private const val MAX_BLOB = 2 * 1024 * 1024
