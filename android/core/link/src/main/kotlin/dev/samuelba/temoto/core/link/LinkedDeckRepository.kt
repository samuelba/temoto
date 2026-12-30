package dev.samuelba.temoto.core.link

import dev.samuelba.temoto.core.domain.Clock
import dev.samuelba.temoto.core.domain.DeckRepository
import dev.samuelba.temoto.core.domain.DesktopRepository
import dev.samuelba.temoto.core.link.wire.Frame
import dev.samuelba.temoto.core.link.wire.FromDesktop
import dev.samuelba.temoto.core.link.wire.FromPhone
import dev.samuelba.temoto.core.link.wire.WireCountdown
import dev.samuelba.temoto.core.link.wire.WireRefusal
import dev.samuelba.temoto.core.link.wire.toModel
import dev.samuelba.temoto.core.link.wire.toWire
import dev.samuelba.temoto.core.model.ComponentId
import dev.samuelba.temoto.core.model.ComponentState
import dev.samuelba.temoto.core.model.CountdownEnd
import dev.samuelba.temoto.core.model.Gesture
import dev.samuelba.temoto.core.model.Layout
import dev.samuelba.temoto.core.model.LinkStatus
import dev.samuelba.temoto.core.model.PageId
import dev.samuelba.temoto.core.model.PairedDesktop
import dev.samuelba.temoto.core.model.Picture
import dev.samuelba.temoto.core.model.PictureId
import dev.samuelba.temoto.core.model.Way
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChangedBy
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.selects.select
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import javax.inject.Inject
import javax.inject.Singleton
import kotlin.time.Duration.Companion.seconds

@Singleton
internal class LinkedDeckRepository @Inject constructor(
    private val desktops: DesktopRepository,
    private val connector: Connector,
    private val cache: DeckCache,
    private val clock: Clock,
    radio: Radio,
) : DeckRepository {

    override val status = MutableStateFlow<LinkStatus>(LinkStatus.Connecting)
    override val layout = MutableStateFlow<Layout?>(null)
    override val states = MutableStateFlow<Map<ComponentId, ComponentState>>(emptyMap())
    override val pictures = MutableStateFlow<Map<PictureId, Picture>>(emptyMap())
    override val isLocked = MutableStateFlow(false)

    private val turnTo = Channel<PageId>(Channel.CONFLATED)
    override val turns = turnTo.receiveAsFlow()

    /** What is sent to while connected. */
    private val talk = MutableStateFlow<Talk?>(null)
    private val shown = MutableStateFlow<PageId?>(null)
    private var fingerprint: String? = null
    private val pointerWatch = PointerWatch(radio) { talk.value?.stayBusy() }

    /** Those that run, or nothing as long as nobody has said. */
    private var countdowns: Map<ComponentId, CountdownEnd>? = null
    private val countdownsLock = Any()

    override suspend fun stayConnected(): Nothing = coroutineScope {
        launch { pointerWatch.run(status.map { it == LinkStatus.Connected(Way.NETWORK) }) }
        followDesktop()
    }

    private suspend fun followDesktop(): Nothing {
        desktops.desktop.distinctUntilChangedBy { it?.fingerprint }.collectLatest { desktop ->
            if (fingerprint != null && desktop?.fingerprint != fingerprint) forgetDeck()
            fingerprint = desktop?.fingerprint
            val paired = desktops.desktops.first().mapTo(HashSet()) { it.fingerprint }
            withContext(Dispatchers.IO) { cache.keepOnly(paired) }
            if (desktop != null && layout.value == null) showKept(desktop.fingerprint)
            if (desktop == null) status.value = LinkStatus.NotPaired else stayConnectedTo(desktop.fingerprint)
        }
        awaitCancellation()
    }

    override fun show(page: PageId) {
        shown.value = page
        talk.value?.say(FromPhone.PageShown(page.value))
    }

    override fun touch(component: ComponentId, gesture: Gesture): Boolean {
        if (gesture is Gesture.Move || gesture is Gesture.Scroll || gesture is Gesture.Press) pointerWatch.touched()
        return talk.value?.say(FromPhone.Touched(component.value, gesture.toWire())) ?: false
    }

    override fun follow(countdowns: Map<ComponentId, CountdownEnd>) {
        synchronized(countdownsLock) {
            this.countdowns = countdowns
            talk.value?.let(::sayCountdowns)
        }
    }

    /** Also said when there are none, as the desktop may still wait for one that was reset meanwhile. */
    private fun sayCountdowns(talk: Talk) = synchronized(countdownsLock) {
        val now = clock.now()
        val running = countdowns?.map { (id, end) ->
            WireCountdown(id.value, (end.at - now).coerceAtLeast(0), end.seconds)
        }
        if (running != null) talk.say(FromPhone.Countdowns(running.take(COUNTDOWNS)))
    }

    private suspend fun showKept(fingerprint: String) {
        val kept = cache.of(fingerprint)
        val (deck, icons) = withContext(Dispatchers.IO) { kept.layout() to kept.icons() }
        layout.value = deck?.copy(desktop = fingerprint) ?: return
        pictures.value = icons.filterKeys(deck.icons()::contains)
    }

    private fun forgetDeck() {
        status.value = LinkStatus.Connecting
        isLocked.value = false
        layout.value = null
        states.value = emptyMap()
        pictures.value = emptyMap()
        shown.value = null
        synchronized(countdownsLock) { countdowns = null }
    }

    private suspend fun stayConnectedTo(fingerprint: String): Nothing {
        status.value = LinkStatus.Connecting
        while (true) {
            var pause = AGAIN
            try {
                // Read anew each time: its addresses change.
                talkWith(desktops.desktops.first().find { it.fingerprint == fingerprint } ?: awaitCancellation())
            } catch (e: CancellationException) {
                throw e
            } catch (e: RefusedException) {
                status.value = LinkStatus.Refused(e.reason.toModel())
                pause = if (e.reason == WireRefusal.NOT_PAIRED) WHILE_UNKNOWN else AFTER_REFUSAL
            } catch (_: Exception) {
                status.value = LinkStatus.Connecting
            }
            delay(pause)
        }
    }

    /** Talks until no connection is left, which throws. */
    private suspend fun talkWith(desktop: PairedDesktop): Nothing {
        var connection = connector.open(desktop)
        try {
            while (true) connection = talkOver(connection, remember(desktop.fingerprint, connection))
        } finally {
            connection.wire.close()
        }
    }

    /** Talks until the connection breaks, which throws, or until there is a better one, which is returned. */
    @OptIn(ExperimentalCoroutinesApi::class)
    private suspend fun talkOver(connection: Connection, desktop: PairedDesktop): Connection = coroutineScope {
        val talk = Talk(connection.wire)
        val asked = mutableSetOf<PictureId>()
        val kept = cache.of(desktop.fingerprint)
        // An older desktop never says.
        isLocked.value = false
        this@LinkedDeckRepository.talk.value = talk
        status.value = LinkStatus.Connected(connection.way)
        val end = async { endOf(talk, desktop.fingerprint, asked, kept) }
        val better = async { if (connection.way == Way.USB) awaitCancellation() else connector.awaitUsb(desktop) }
        var taken: Connection? = null
        try {
            select {
                better.onAwait { it }
                end.onAwait { why ->
                    this@LinkedDeckRepository.talk.value = null
                    // The desktop ends this connection as soon as it sees the better one coming.
                    val mayCome = connection.way != Way.USB && connector.isUsbPlugged()
                    if (mayCome) withTimeoutOrNull(BETTER_WITHIN) { better.join() }
                    if (better.isCompleted) better.await() else throw why
                }
            }.also { taken = it }
        } finally {
            this@LinkedDeckRepository.talk.value = null
            end.cancel()
            better.cancel()
            if (taken == null && better.isCompleted && !better.isCancelled) better.getCompleted().wire.close()
        }
    }

    private suspend fun endOf(
        talk: Talk,
        fingerprint: String,
        asked: MutableSet<PictureId>,
        kept: KeptDeck,
    ): Exception = try {
        talk.run { hear(it, talk, fingerprint, asked, kept) }
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        e
    }

    private suspend fun remember(fingerprint: String, connection: Connection): PairedDesktop =
        desktops.update(fingerprint) { desktop ->
            val addresses = (listOfNotNull(connection.address) + desktop.addresses).distinct().take(ADDRESSES)
            val welcome = connection.welcome
            desktop.copy(name = welcome.desktop, addresses = addresses, version = welcome.app)
        } ?: awaitCancellation()

    /** Only one thread hears at a time. */
    private fun hear(frame: Frame, talk: Talk, fingerprint: String, asked: MutableSet<PictureId>, kept: KeptDeck) {
        when (frame) {
            is Frame.Blob -> hearPicture(PictureId(frame.id), Picture(frame.bytes), asked, kept)
            is Frame.Message -> when (val message = frame.decode()) {
                is FromDesktop.Layout -> {
                    val now = message.toModel().copy(desktop = fingerprint)
                    hearLayout(now, talk)
                    kept.keep(frame, now.icons())
                }
                is FromDesktop.States -> {
                    message.locked?.let { isLocked.value = it }
                    message.page?.let { turnTo.trySend(PageId(it)) }
                    val now = clock.now()
                    states.update { before ->
                        val said = message.states.associate { ComponentId(it.component) to it.state.toModel(now) }
                        (before + said).of(layout.value)
                    }
                }
                else -> return
            }
        }
        askForPictures(talk, asked)
    }

    private fun hearLayout(now: Layout, talk: Talk) {
        states.update { it.of(now) }
        layout.value = now
        shown.value?.takeIf { page -> now.pages.any { it.id == page } }?.let { talk.say(FromPhone.PageShown(it.value)) }
        sayCountdowns(talk)
    }

    private fun Map<ComponentId, ComponentState>.of(layout: Layout?): Map<ComponentId, ComponentState> {
        val components = layout?.pages.orEmpty().flatMapTo(HashSet()) { page -> page.components.map { it.id } }
        return filterKeys(components::contains)
    }

    private fun Layout.icons(): Set<PictureId> = components.mapNotNullTo(HashSet()) { it.face.icon?.picture }

    /** Takes only what was asked for, and never so much that the memory fills up. */
    private fun hearPicture(id: PictureId, picture: Picture, asked: Set<PictureId>, kept: KeptDeck) {
        if (id !in asked) return
        pictures.update { all ->
            if (all.values.sumOf { it.png.size } + picture.png.size > PICTURE_BYTES) all else all + (id to picture)
        }
        if (id in pictures.value && id in layout.value?.icons().orEmpty()) kept.keep(id, picture)
    }

    /** Asks for what the deck shows and is not here yet, and forgets what it no longer shows. */
    private fun askForPictures(talk: Talk, asked: MutableSet<PictureId>) {
        val icons = layout.value?.icons().orEmpty()
        val covers = states.value.values.mapNotNull { (it as? ComponentState.Media)?.cover }
        val wanted = icons + covers
        pictures.update { all -> if (all.keys.all(wanted::contains)) all else all.filterKeys(wanted::contains) }
        asked.retainAll(wanted)
        val missing = wanted.filter { it !in pictures.value && it !in asked }
        missing.chunked(PICTURES_AT_ONCE).forEach { some ->
            if (talk.say(FromPhone.WantBlobs(some.map(PictureId::value)))) asked += some
        }
    }

    private companion object {
        const val ADDRESSES = 6
        const val COUNTDOWNS = 1024
        const val PICTURES_AT_ONCE = 256
        const val PICTURE_BYTES = 32 * 1024 * 1024
        val AGAIN = 1.seconds
        val AFTER_REFUSAL = 5.seconds
        val WHILE_UNKNOWN = 30.seconds
        val BETTER_WITHIN = 5.seconds
    }
}
