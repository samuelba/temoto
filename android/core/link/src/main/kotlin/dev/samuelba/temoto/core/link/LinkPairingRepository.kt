package dev.samuelba.temoto.core.link

import dev.samuelba.temoto.core.domain.DesktopRepository
import dev.samuelba.temoto.core.domain.PairingRepository
import dev.samuelba.temoto.core.link.wire.FromDesktop
import dev.samuelba.temoto.core.link.wire.toModel
import dev.samuelba.temoto.core.model.Address
import dev.samuelba.temoto.core.model.FoundDesktop
import dev.samuelba.temoto.core.model.PairedDesktop
import dev.samuelba.temoto.core.model.PairingFailure
import dev.samuelba.temoto.core.model.PairingStep
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.FlowCollector
import kotlinx.coroutines.flow.asFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import java.io.IOException
import javax.inject.Inject
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds

internal class LinkPairingRepository @Inject constructor(
    private val desktops: DesktopRepository,
    private val connector: Connector,
    private val discovery: Discovery,
    private val usb: Cable,
    private val card: PhoneCard,
    private val cache: DeckCache,
) : PairingRepository {

    override fun desktops(): Flow<List<FoundDesktop>> {
        val onUsb = flow {
            while (true) {
                emit(usb.isPlugged())
                delay(1.seconds)
            }
        }
        return combine(onUsb.distinctUntilChanged(), discovery.desktops()) { isPlugged, announced ->
            listOfNotNull(FoundDesktop.OnUsb.takeIf { isPlugged }) +
                announced.map { FoundDesktop.OnNetwork(it.name, it.addresses) }
        }
    }

    override fun isOffer(code: String) = Offer.parse(code) != null

    override fun pairWithOffer(code: String): Flow<PairingStep> = steps {
        val offer = Offer.parse(code) ?: return@steps PairingStep.Failed(PairingFailure.NotAnOffer)
        val addresses = offer.addresses.map { Address(it, offer.port) }
        // The certificate is checked against the code, so whoever answers is the desktop that showed it.
        val wire = overNetwork(addresses, offer.desktop) ?: overUsb(offer.desktop) ?: throw IOException("unreachable")
        wire.closedAfter {
            val handshake = Handshake(wire, card.fingerprintNow())
            val welcome = connector.answer(wire) {
                handshake.greet(card.hello()) ?: handshake.pairWithSecret(offer.secret)
            }
            trust(wire, welcome, addresses)
        }
    }

    override fun pairWithDigits(desktop: FoundDesktop, digitsMatch: suspend () -> Unit): Flow<PairingStep> = steps {
        val addresses = (desktop as? FoundDesktop.OnNetwork)?.addresses.orEmpty()
        val wire = when (desktop) {
            FoundDesktop.OnUsb -> overUsb(fingerprint = null)
            is FoundDesktop.OnNetwork -> overNetwork(addresses, fingerprint = null)
        } ?: throw IOException("unreachable")
        wire.closedAfter {
            val handshake = Handshake(wire, card.fingerprintNow())
            val known = connector.answer(wire) { handshake.greet(card.hello()) }
            if (known != null) {
                // Anybody can say welcome. Only a desktop that was paired before is believed.
                val isPaired = desktops.desktops.first().any { it.fingerprint == wire.desktop }
                return@closedAfter if (isPaired) trust(wire, known, addresses)
                else PairingStep.Failed(PairingFailure.AlreadyKnown)
            }
            emit(PairingStep.CompareDigits(connector.answer(wire, handshake::pairWithCode)))
            val welcome = coroutineScope {
                val answer = async { blocking(wire::close, handshake::welcome) }
                digitsMatch()
                emit(PairingStep.WaitingForDesktop)
                answer.await()
            }
            trust(wire, welcome, addresses)
        }
    }

    override suspend fun forget(fingerprint: String) {
        desktops.forget(fingerprint)
        val left = desktops.desktops.first().mapTo(HashSet()) { it.fingerprint }
        withContext(Dispatchers.IO) {
            cache.keepOnly(left)
            if (left.isEmpty()) card.forget()
        }
    }

    private suspend fun trust(wire: DesktopWire, welcome: FromDesktop.Welcome, addresses: List<Address>): PairingStep {
        desktops.save(PairedDesktop(wire.desktop, welcome.desktop, addresses, welcome.app))
        return PairingStep.Paired(welcome.desktop)
    }

    private fun steps(last: suspend FlowCollector<PairingStep>.() -> PairingStep): Flow<PairingStep> = flow {
        emit(PairingStep.Connecting)
        val step = try {
            withTimeoutOrNull(PAIRED_WITHIN) { last() } ?: PairingStep.Failed(PairingFailure.Unreachable)
        } catch (e: CancellationException) {
            throw e
        } catch (e: RefusedException) {
            PairingStep.Failed(PairingFailure.Refused(e.reason.toModel()))
        } catch (_: Exception) {
            PairingStep.Failed(PairingFailure.Unreachable)
        }
        emit(step)
    }

    private suspend fun overNetwork(addresses: List<Address>, fingerprint: String?): DesktopWire? =
        race(addresses.asFlow(), REACHED_WITHIN) { connector.secure(connect(it), fingerprint) }

    /** The deck may still be letting go of the cable, or the user is asked whether it may be used. */
    private suspend fun overUsb(fingerprint: String?): DesktopWire? = withTimeoutOrNull(REACHED_WITHIN) {
        while (usb.isPlugged()) {
            try {
                usb.open()?.let { return@withTimeoutOrNull connector.secure(it, fingerprint) }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                // Tried again until the time is up.
            }
            delay(1.seconds)
        }
        null
    }

    private suspend fun PhoneCard.fingerprintNow() = withContext(Dispatchers.IO) { fingerprint() }

    private suspend fun <T> DesktopWire.closedAfter(use: suspend () -> T): T = try {
        use()
    } finally {
        close()
    }

    private companion object {
        val PAIRED_WITHIN = 3.minutes
        val REACHED_WITHIN = 10.seconds
    }
}
