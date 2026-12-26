package dev.samuelba.temoto.core.link

internal fun ByteArray.toHex(): String = joinToString("") { "%02x".format(it) }

internal fun String.fromHex(): ByteArray {
    require(isHex(length / 2)) { "not hexadecimal" }
    return chunked(2).map { it.toInt(16).toByte() }.toByteArray()
}

internal fun String.isHex(bytes: Int): Boolean =
    length == bytes * 2 && all { it in '0'..'9' || it in 'a'..'f' }
