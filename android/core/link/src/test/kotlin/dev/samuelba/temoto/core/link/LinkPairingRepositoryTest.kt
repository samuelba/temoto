package dev.samuelba.temoto.core.link

import dev.samuelba.temoto.core.link.wire.FromDesktop
import dev.samuelba.temoto.core.link.wire.FromPhone
import dev.samuelba.temoto.core.link.wire.WireRefusal
import dev.samuelba.temoto.core.model.FoundDesktop
import dev.samuelba.temoto.core.model.PairedDesktop
import dev.samuelba.temoto.core.model.PairingFailure
import dev.samuelba.temoto.core.model.PairingStep
import dev.samuelba.temoto.core.model.Refusal
import dev.samuelba.temoto.core.testing.FakeDesktopRepository
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class LinkPairingRepositoryTest {

    @get:Rule
    val folder = TemporaryFolder()

    private object NoCable : Cable {
        override fun isPlugged() = false
        override fun open() = null
    }

    private val desktops = FakeDesktopRepository()
    private val card by lazy { TestCard(folder.identity("phone")) }
    private val pairing by lazy {
        val discovery = Discovery { flowOf(emptyList()) }
        LinkPairingRepository(desktops, Connector(NoCable, discovery, card), discovery, NoCable, card, DeckCache(folder.newFolder()))
    }
    private val secret = "05".repeat(16)

    private fun FakeDesktop.offer(fingerprint: String = this.fingerprint) =
        "temoto://pair?v=1&desktop=$fingerprint&secret=$secret&port=${address.port}&at=127.0.0.1"

    private fun FakeDesktop.found() = FoundDesktop.OnNetwork("desk", listOf(address))

    private fun <T> inTime(work: suspend () -> T): T = runBlocking { withTimeout(20_000) { work() } }

    @Test
    fun `the code on the screen is enough`() {
        val desktop = FakeDesktop(folder.identity("desktop")) {
            hear()
            say(FromDesktop.PairFirst)
            if ((hear() as FromPhone.PairWithSecret).secret == secret) welcome()
        }
        val steps = inTime { pairing.pairWithOffer(desktop.offer()).toList() }
        assertEquals(listOf(PairingStep.Connecting, PairingStep.Paired("desk")), steps)
        assertEquals(desktop.fingerprint, desktops.desktop.value?.fingerprint)
        assertEquals(listOf(desktop.address), desktops.desktop.value?.addresses)
        desktop.close()
    }

    @Test
    fun `the secret is only told to the desktop that showed the code`() {
        val heard = Heard<FromPhone>()
        val other = FakeDesktop(folder.identity("other")) { while (true) heard.add(hear()) }
        val steps = inTime { pairing.pairWithOffer(other.offer(fingerprint = "b2".repeat(32))).toList() }
        assertEquals(PairingStep.Failed(PairingFailure.Unreachable), steps.last())
        assertNull(desktops.desktop.value)
        assertTrue(heard.isEmpty())
        other.close()
    }

    private fun comparing(answer: Peer.() -> Unit, digits: Heard<String>) = FakeDesktop(folder.identity("desktop")) {
        val own = "04".repeat(32)
        hear()
        say(FromDesktop.PairFirst)
        val commitment = (hear() as FromPhone.PairWithCode).commitment
        say(FromDesktop.PairNonce(own))
        val nonce = (hear() as FromPhone.PairReveal).nonce
        check(Pairing.commitment(phone, fingerprintOfDesktop, nonce) == commitment)
        digits.add(Pairing.digits(phone, fingerprintOfDesktop, nonce, own))
        answer()
        Thread.sleep(200)
    }.also { fingerprintOfDesktop = it.fingerprint }

    @Volatile
    private var fingerprintOfDesktop = ""

    @Test
    fun `digits must be confirmed on both screens`() {
        val digits = Heard<String>()
        val desktop = comparing({ welcome() }, digits)
        val confirmed = CompletableDeferred<Unit>()
        val steps = inTime {
            pairing.pairWithDigits(desktop.found()) { confirmed.await() }.onEach { step ->
                if (step is PairingStep.CompareDigits) {
                    assertEquals(digits.next(), step.digits)
                    Thread.sleep(300)
                    assertNull("the desktop alone does not decide", desktops.desktop.value)
                    confirmed.complete(Unit)
                }
            }.toList()
        }
        assertEquals(PairingStep.WaitingForDesktop, steps[2])
        assertEquals(PairingStep.Paired("desk"), steps.last())
        assertEquals(desktop.fingerprint, desktops.desktop.value?.fingerprint)
        desktop.close()
    }

    @Test
    fun `a desktop that declines ends the comparison`() {
        val desktop = comparing({ say(FromDesktop.Refused(WireRefusal.DECLINED)) }, Heard())
        val never = CompletableDeferred<Unit>()
        val steps = inTime { pairing.pairWithDigits(desktop.found()) { never.await() }.toList() }
        assertEquals(PairingStep.Failed(PairingFailure.Refused(Refusal.DECLINED)), steps.last())
        assertNull(desktops.desktop.value)
        desktop.close()
    }

    @Test
    fun `a stranger that just says welcome is not believed`() {
        val desktop = FakeDesktop(folder.identity("desktop")) {
            hear()
            welcome()
        }
        val steps = inTime { pairing.pairWithDigits(desktop.found()) { }.toList() }
        assertEquals(PairingStep.Failed(PairingFailure.AlreadyKnown), steps.last())
        assertNull(desktops.desktop.value)
        desktop.close()
    }

    @Test
    fun `the phone stays who it is until the last computer is forgotten`() = inTime {
        desktops.save(PairedDesktop("ab", "Workshop", emptyList()))
        desktops.save(PairedDesktop("cd", "Attic", emptyList()))
        pairing.forget("cd")
        assertFalse(card.isForgotten)
        assertEquals("Workshop", desktops.desktop.value?.name)
        pairing.forget("ab")
        assertTrue(card.isForgotten)
    }

    @Test
    fun `other codes are not offers`() {
        val steps = inTime { pairing.pairWithOffer("https://example.com").toList() }
        assertEquals(PairingStep.Failed(PairingFailure.NotAnOffer), steps.last())
    }
}
