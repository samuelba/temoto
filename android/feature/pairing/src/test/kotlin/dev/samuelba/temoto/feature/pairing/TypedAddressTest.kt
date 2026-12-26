package dev.samuelba.temoto.feature.pairing

import dev.samuelba.temoto.core.model.Address
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class TypedAddressTest {

    @Test
    fun `hosts, ports and IPv6 are read`() {
        assertEquals(Address("192.168.1.20", 47810), typedAddress(" 192.168.1.20 "))
        assertEquals(Address("desk.local", 5000), typedAddress("desk.local:5000"))
        assertEquals(Address("fe80::1%wlan0", 47810), typedAddress("fe80::1%wlan0"))
        assertEquals(Address("fd00::2", 5000), typedAddress("[fd00::2]:5000"))
        assertEquals(Address("fd00::2", 47810), typedAddress("[fd00::2]"))
    }

    @Test
    fun `anything else is not an address`() {
        listOf("", "  ", "my computer", "desk:", "desk:0", "desk:70000", "desk:x", "http://desk", "[fd00::2", ":47810")
            .forEach { assertNull(it, typedAddress(it)) }
    }
}
