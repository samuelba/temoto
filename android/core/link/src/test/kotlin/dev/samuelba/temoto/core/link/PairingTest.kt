package dev.samuelba.temoto.core.link

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test
import java.io.File

class PairingTest {

    private val fixture = Json.parseToJsonElement(
        File(System.getProperty("temoto.fixtures"), "pairing.json").readText(),
    ).jsonObject.mapValues { it.value.jsonPrimitive.content }

    private operator fun get(name: String) = fixture.getValue(name)

    @Test
    fun `both sides compute the same`() {
        assertEquals(this["commitment"], Pairing.commitment(this["phone"], this["desktop"], this["phone_nonce"]))
        assertEquals(
            this["digits"],
            Pairing.digits(this["phone"], this["desktop"], this["phone_nonce"], this["desktop_nonce"]),
        )
    }

    @Test
    fun `the QR code is understood`() {
        val offer = checkNotNull(Offer.parse(this["offer"]))
        assertEquals(this["desktop"], offer.desktop)
        assertEquals("05".repeat(16), offer.secret)
        assertEquals(47_810, offer.port)
        assertEquals(listOf("192.168.1.20", "fd00::20"), offer.addresses)
    }

    @Test
    fun `other codes are refused`() {
        val good = this["offer"]
        listOf(
            "",
            "https://example.com",
            good.replace("temoto://pair", "temoto://other"),
            good.replace("v=1", "v=2"),
            good.replace("port=47810", "port=0"),
            good.replace("port=47810", "port=47810&port=1"),
            good.replace("secret=0505", "secret="),
            good.replace("desktop=b2b2", "desktop=zzzz"),
        ).forEach { assertNull(it, Offer.parse(it)) }
    }

    @Test
    fun `names in place of addresses are left out`() {
        listOf("evil.example.com", "face.de", "1.2.3", "999.1.1.1", "").forEach {
            val offer = Offer.parse(this["offer"].replace("192.168.1.20", it))
            assertNotNull(it, offer)
            assertEquals(it, listOf("fd00::20"), offer?.addresses)
        }
    }
}
