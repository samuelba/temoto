package dev.samuelba.temoto.core.link

import dev.samuelba.temoto.core.link.wire.FromDesktop
import dev.samuelba.temoto.core.link.wire.FromPhone
import dev.samuelba.temoto.core.link.wire.WireActionStatus
import dev.samuelba.temoto.core.link.wire.WireArea
import dev.samuelba.temoto.core.link.wire.WireComponentState
import dev.samuelba.temoto.core.link.wire.WireControl
import dev.samuelba.temoto.core.link.wire.WireCountdown
import dev.samuelba.temoto.core.link.wire.WireFace
import dev.samuelba.temoto.core.link.wire.WireGesture
import dev.samuelba.temoto.core.link.wire.WireIcon
import dev.samuelba.temoto.core.link.wire.WireOrientation
import dev.samuelba.temoto.core.link.wire.WirePage
import dev.samuelba.temoto.core.link.wire.WirePlaced
import dev.samuelba.temoto.core.link.wire.WireRefusal
import dev.samuelba.temoto.core.link.wire.WireState
import dev.samuelba.temoto.core.model.ActionStatus
import dev.samuelba.temoto.core.model.ComponentId
import dev.samuelba.temoto.core.model.ComponentState
import dev.samuelba.temoto.core.model.CountdownEnd
import dev.samuelba.temoto.core.model.Gesture
import dev.samuelba.temoto.core.model.LinkStatus
import dev.samuelba.temoto.core.model.PageId
import dev.samuelba.temoto.core.model.PairedDesktop
import dev.samuelba.temoto.core.model.PictureId
import dev.samuelba.temoto.core.model.Refusal
import dev.samuelba.temoto.core.model.Way
import dev.samuelba.temoto.core.testing.FakeDesktopRepository
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.coroutines.withTimeoutOrNull
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.net.Socket
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference

class LinkedDeckRepositoryTest {

    @get:Rule
    val folder = TemporaryFolder()

    private val phone by lazy { folder.identity("phone") }
    private val kept by lazy { folder.newFolder() }
    private val icon = "ab".repeat(16)

    private object SleepyRadio : Radio {
        override fun stayAwake(isNeeded: Boolean) = Unit
    }

    private class TestCable(@Volatile var open: (() -> StreamSocket)? = null) : Cable {
        override fun isPlugged() = open != null
        override fun open() = open?.invoke()
    }

    private fun layout() = FromDesktop.Layout(
        columns = 4, rows = 6, orientation = WireOrientation.PORTRAIT, light = false, accent = "#e4572e",
        pages = listOf(
            WirePage(7, "Home", listOf(
                WirePlaced(1, WireArea(0, 0, 1, 1), WireControl.Button(false), WireFace(icon = WireIcon(icon, true))),
            )),
        ),
    )

    private fun PairedDesktop.repository(cable: Cable = TestCable(), discovery: Discovery = Discovery { flowOf(emptyList()) }) =
        FakeDesktopRepository(this).let {
            it to LinkedDeckRepository(it, Connector(cable, discovery, TestCard(phone)), DeckCache(kept), { NOW }, SleepyRadio)
        }

    private fun FakeDesktop.paired(vararg addresses: dev.samuelba.temoto.core.model.Address = arrayOf(address)) =
        PairedDesktop(fingerprint, "old name", addresses.toList())

    /** Runs [check] while the deck stays connected. */
    private fun LinkedDeckRepository.connected(check: suspend CoroutineScope.() -> Unit) = runBlocking {
        val staying = launch(Dispatchers.Default) { stayConnected() }
        try {
            withTimeout(20_000) { check() }
        } finally {
            staying.cancel()
        }
    }

    @Test
    fun `shows what the desktop says and passes on touches`() {
        val heard = Heard<FromPhone>()
        val desktop = FakeDesktop(folder.identity("desktop")) {
            heard.add(hear())
            welcome()
            say(layout())
            say(FromDesktop.States(listOf(WireComponentState(1, WireState.Action(WireActionStatus.RUNNING)))))
            heard.add(hear())
            show(icon, byteArrayOf(1, 2, 3))
            while (true) heard.add(hear())
        }
        val (desktops, deck) = desktop.paired().repository()
        assertFalse("nobody hears it", deck.touch(ComponentId(1), Gesture.Tap))
        deck.connected {
            deck.states.first { it[ComponentId(1)] == ComponentState.Action(ActionStatus.RUNNING) }
            assertEquals(LinkStatus.Connected(Way.NETWORK), deck.status.value)
            assertEquals("Home", deck.layout.value?.pages?.single()?.name)
            val picture = deck.pictures.first { it.isNotEmpty() }.getValue(PictureId(icon))
            assertArrayEquals(byteArrayOf(1, 2, 3), picture.png)
            assertTrue(heard.next() is FromPhone.Hello)
            assertEquals(FromPhone.WantBlobs(listOf(icon)), heard.next())
            deck.show(PageId(7))
            assertTrue(deck.touch(ComponentId(1), Gesture.Set(2f)))
            assertEquals(FromPhone.PageShown(7), heard.next())
            assertEquals(FromPhone.Touched(1, WireGesture.Set(1f)), heard.next())
            assertEquals("desk", desktops.desktop.value?.name)
            assertEquals("0", desktops.desktop.value?.version)
        }
        desktop.close()
    }

    @Test
    fun `keeps the link busy once a finger moved the pointer`() {
        val heard = Heard<FromPhone>()
        val desktop = FakeDesktop(folder.identity("desktop")) {
            hear()
            welcome()
            say(layout())
            while (true) heard.add(hearAnything())
        }
        val (_, deck) = desktop.paired().repository()
        deck.connected {
            deck.layout.first { it != null }
            delay(500)
            while (!heard.isEmpty()) heard.next()
            val start = System.nanoTime()
            assertTrue(deck.touch(ComponentId(1), Gesture.Move(1f, 0f)))
            assertEquals(FromPhone.Touched(1, WireGesture.Move(1f, 0f)), heard.next())
            repeat(3) { assertEquals(FromPhone.Alive, heard.next()) }
            assertTrue("soon after", System.nanoTime() - start < 2_000_000_000)
        }
        desktop.close()
    }

    @Test
    fun `shows the last deck while the computer is away`() {
        val cover = "cd".repeat(16)
        val desktop = FakeDesktop(folder.identity("desktop")) {
            hear()
            welcome()
            say(layout())
            val media = WireState.Media(true, "Song", "Artist", cover, canPrevious = true, canNext = true)
            say(FromDesktop.States(listOf(WireComponentState(1, media))))
            show(icon, byteArrayOf(1, 2, 3))
            show(cover, byteArrayOf(4))
            while (true) hear()
        }
        val (_, before) = desktop.paired().repository()
        before.connected { before.pictures.first { it.size == 2 } }
        desktop.close()

        val (desktops, deck) = desktop.paired().repository()
        deck.connected {
            assertEquals("Home", deck.layout.first { it != null }?.pages?.single()?.name)
            assertArrayEquals(byteArrayOf(1, 2, 3), deck.pictures.first { it.isNotEmpty() }.getValue(PictureId(icon)).png)
            assertEquals("the cover is not kept", 1, deck.pictures.value.size)
            assertTrue(deck.states.value.isEmpty())
            assertEquals(LinkStatus.Connecting, deck.status.value)
            desktops.forget(desktop.fingerprint)
            deck.status.first { it == LinkStatus.NotPaired }
            assertEquals(null, deck.layout.value)
        }
        assertTrue("nothing is left of it", kept.listFiles().orEmpty().isEmpty())
    }

    @Test
    fun `shows the deck of the computer that is chosen`() {
        fun desktop(name: String, page: String) = FakeDesktop(folder.identity(name)) {
            hear()
            welcome()
            val shown = layout()
            say(shown.copy(pages = shown.pages.map { it.copy(name = page) }))
            show(icon, byteArrayOf(1))
            while (true) hear()
        }
        val workshop = desktop("workshop", "Tools")
        val attic = desktop("attic", "Boxes")
        val (desktops, deck) = workshop.paired().repository()
        runBlocking {
            desktops.save(attic.paired())
            desktops.choose(workshop.fingerprint)
        }
        suspend fun shows(page: String, of: FakeDesktop) =
            deck.layout.first { it?.pages?.single()?.name == page && it.desktop == of.fingerprint }
        deck.connected {
            shows("Tools", workshop)
            deck.pictures.first { it.isNotEmpty() }
            desktops.choose(attic.fingerprint)
            shows("Boxes", attic)
            workshop.close()
            desktops.choose(workshop.fingerprint)
            shows("Tools", workshop)
            assertEquals("it is gone, but its deck was kept", LinkStatus.Connecting, deck.status.value)
        }
        attic.close()
    }

    @Test
    fun `takes nothing that the deck does not show`() {
        val desktop = FakeDesktop(folder.identity("desktop")) {
            hear()
            welcome()
            say(layout())
            show("cd".repeat(16), byteArrayOf(9))
            val states = listOf(99L, 1L).map { WireComponentState(it, WireState.Action(WireActionStatus.DONE)) }
            say(FromDesktop.States(states))
            while (true) hear()
        }
        val (_, deck) = desktop.paired().repository()
        deck.connected {
            assertEquals(setOf(ComponentId(1)), deck.states.first { it.isNotEmpty() }.keys)
            assertTrue(deck.pictures.value.isEmpty())
        }
        desktop.close()
    }

    @Test
    fun `turns to a page that the computer asks for once`() {
        val desktop = FakeDesktop(folder.identity("desktop")) {
            hear()
            welcome()
            say(FromDesktop.States(emptyList(), page = 7))
            say(FromDesktop.States(emptyList(), locked = true))
            while (true) hear()
        }
        val (_, deck) = desktop.paired().repository()
        deck.connected {
            assertEquals(PageId(7), deck.turns.first())
            deck.isLocked.first { it }
            assertNull(withTimeoutOrNull(100) { deck.turns.first() })
        }
        desktop.close()
    }

    @Test
    fun `knows whether the computer is locked`() {
        val steps = Heard<Boolean>()
        val desktop = FakeDesktop(folder.identity("desktop")) {
            hear()
            welcome()
            while (true) {
                say(FromDesktop.States(emptyList(), locked = steps.next()))
                say(FromDesktop.States(emptyList()))
            }
        }
        val (_, deck) = desktop.paired().repository()
        deck.connected {
            for (isLocked in listOf(true, false)) {
                steps.add(isLocked)
                deck.isLocked.first { it == isLocked }
            }
        }
        desktop.close()
    }

    @Test
    fun `comes back after the connection broke and says again which page is shown`() {
        val pages = Heard<FromPhone>()
        val desktop = FakeDesktop(folder.identity("desktop")) {
            hear()
            welcome()
            say(layout().let { it.copy(pages = it.pages.map { page -> page.copy(components = emptyList()) }) })
            pages.add(hear())
        }
        val (_, deck) = desktop.paired().repository()
        deck.connected {
            deck.layout.first { it != null }
            deck.show(PageId(7))
            repeat(2) { assertEquals(FromPhone.PageShown(7), pages.next()) }
        }
        desktop.close()
    }

    @Test
    fun `says which countdowns run, and again after it was away`() {
        val said = Heard<FromPhone>()
        val desktop = FakeDesktop(folder.identity("desktop")) {
            hear()
            welcome()
            say(layout().copy(pages = emptyList()))
            repeat(2) { said.add(hear()) }
        }
        val (_, deck) = desktop.paired().repository()
        deck.follow(mapOf(ComponentId(5) to CountdownEnd(NOW + 1_500, 300), ComponentId(6) to CountdownEnd(NOW - 9, 90)))
        val running = listOf(WireCountdown(5, 1_500, 300), WireCountdown(6, 0, 90))
        deck.connected {
            deck.layout.first { it != null }
            assertEquals(FromPhone.Countdowns(running), said.next())
            deck.follow(emptyMap())
            assertEquals(FromPhone.Countdowns(emptyList()), said.next())
            assertEquals("after it came back", FromPhone.Countdowns(emptyList()), said.next())
        }
        desktop.close()
    }

    @Test
    fun `another computer at the same address is not believed`() {
        val heard = Heard<FromPhone>()
        val other = FakeDesktop(folder.identity("other")) { heard.add(hear()) }
        val desktop = FakeDesktop(folder.identity("desktop")) {
            hear()
            welcome()
            hear()
        }
        val announced = Announced(desktop.fingerprint.take(16), "desk", listOf(desktop.address))
        val (desktops, deck) = desktop.paired(other.address).repository(discovery = { flowOf(listOf(announced)) })
        deck.connected {
            deck.status.first { it is LinkStatus.Connected }
            assertEquals(desktop.address, desktops.desktop.value?.addresses?.first())
        }
        assertTrue(heard.isEmpty())
        other.close()
        desktop.close()
    }

    @Test
    fun `a refusal is shown`() {
        val desktop = FakeDesktop(folder.identity("desktop")) {
            hear()
            say(FromDesktop.Refused(WireRefusal.NOT_PAIRED))
        }
        val (_, deck) = desktop.paired().repository()
        deck.connected { deck.status.first { it == LinkStatus.Refused(Refusal.NOT_PAIRED) } }
        desktop.close()
    }

    @Test
    fun `moves to the cable once it is plugged in, and the deck is kept`() {
        val earlier = AtomicReference<Peer>()
        val desktop = FakeDesktop(folder.identity("desktop")) {
            hear()
            // Like the real one, it ends the earlier connection before it lets the phone in again.
            earlier.getAndSet(this)?.close()
            Thread.sleep(300)
            welcome()
            say(layout())
            while (true) hear()
        }
        val cable = TestCable()
        val (_, deck) = desktop.paired().repository(cable)
        deck.connected {
            deck.status.first { it == LinkStatus.Connected(Way.NETWORK) }
            val plugs = AtomicInteger()
            cable.open = {
                plugs.incrementAndGet()
                val socket = Socket("127.0.0.1", desktop.address.port)
                StreamSocket(socket.getInputStream(), socket.getOutputStream(), socket::close)
            }
            deck.status.first { it == LinkStatus.Connected(Way.USB) }
            assertTrue(deck.layout.value != null)
            assertEquals("the first attempt is not given up", 1, plugs.get())
        }
        desktop.close()
    }

    @Test
    fun `a silent desktop is given up on`() = runBlocking {
        val desktop = FakeDesktop(folder.identity("desktop")) {
            hear()
            welcome()
            while (true) hear()
        }
        val connector = Connector(TestCable(), { flowOf(emptyList()) }, TestCard(phone))
        val connection = connector.open(desktop.paired())
        val ended = runCatching {
            withTimeout(5_000) { Talk(connection.wire).run(patience = kotlin.time.Duration.parse("300ms")) {} }
        }
        assertEquals("the desktop fell silent", ended.exceptionOrNull()?.message)
        desktop.close()
    }

    private companion object {
        const val NOW = 1_000_000L
    }
}
