package dev.samuelba.temoto.feature.deck

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import dev.samuelba.temoto.core.domain.Alarm
import dev.samuelba.temoto.core.domain.BatteryRepository
import dev.samuelba.temoto.core.domain.Bell
import dev.samuelba.temoto.core.domain.Clock
import dev.samuelba.temoto.core.domain.Countdowns
import dev.samuelba.temoto.core.domain.DeckRepository
import dev.samuelba.temoto.core.domain.DesktopRepository
import dev.samuelba.temoto.core.domain.Presence
import dev.samuelba.temoto.core.domain.SettingsRepository
import dev.samuelba.temoto.core.domain.TimerRepository
import dev.samuelba.temoto.core.model.ChosenTime
import dev.samuelba.temoto.core.model.ComponentId
import dev.samuelba.temoto.core.model.ComponentState
import dev.samuelba.temoto.core.model.Control
import dev.samuelba.temoto.core.model.GaugeView
import dev.samuelba.temoto.core.model.Gesture
import dev.samuelba.temoto.core.model.PageId
import dev.samuelba.temoto.core.model.Placed
import dev.samuelba.temoto.core.model.Run
import dev.samuelba.temoto.feature.deck.tile.GRAPH_POINTS
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.launchIn
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.transformLatest
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import javax.inject.Inject
import kotlin.time.Duration.Companion.seconds

@HiltViewModel
@OptIn(ExperimentalCoroutinesApi::class)
class DeckViewModel @Inject constructor(
    private val deck: DeckRepository,
    private val timers: TimerRepository,
    private val alarm: Alarm,
    private val clock: Clock,
    private val countdowns: Countdowns,
    private val bell: Bell,
    private val presence: Presence,
    private val settings: SettingsRepository,
    private val desktops: DesktopRepository,
    battery: BatteryRepository,
) : ViewModel() {

    private val _state = MutableStateFlow(DeckUiState())
    val state: StateFlow<DeckUiState> = _state.asStateFlow()

    private val _effects = Channel<DeckEffect>(Channel.CONFLATED)
    val effects: Flow<DeckEffect> = _effects.receiveAsFlow()

    /** The pages that the desktop wants to be shown, each once. */
    val turns: Flow<PageId> = deck.turns

    private val decoder = PictureDecoder()
    private var page: PageId? = null

    init {
        deck.status.into { copy(status = it) }
        countdowns.layout.into { copy(layout = it) }
        deck.states.into { copy(states = it) }
        deck.pictures.map(decoder::decode).flowOn(Dispatchers.Default).into { copy(pictures = it) }
        deck.isLocked.into { copy(isLocked = it) }
        timers.timers.into { copy(runs = it?.runs.orEmpty()) }
        desktops.desktops.into { copy(desktops = it) }
        desktops.desktop.map { it?.fingerprint }.distinctUntilChanged().into { shownAnew(it) }
        settings.settings.into { copy(settings = it) }
        battery.battery.into { copy(battery = it) }
        viewModelScope.launch { whileShown { deck.stayConnected() } }
        viewModelScope.launch { whileShown { keepHistory() } }
        viewModelScope.launch { followCountdowns() }
        viewModelScope.launch { watchCountdowns() }
        viewModelScope.launch { hushBell() }
        viewModelScope.launch { countdowns.forgetLapsedTimes() }
    }

    private fun <T> Flow<T>.into(change: DeckUiState.(T) -> DeckUiState) =
        onEach { value -> _state.update { it.change(value) } }.launchIn(viewModelScope)

    fun onEvent(event: DeckEvent) {
        when (event) {
            is DeckEvent.PageShown -> {
                page = event.page
                deck.show(event.page)
            }
            is DeckEvent.Touched -> touch(event.component, event.gesture)
            is DeckEvent.TimerToggled -> viewModelScope.launch { toggle(event.component) }
            is DeckEvent.TimerReset -> reset(event.component)
            DeckEvent.Confirmed -> {
                val confirmed = _state.value.confirming ?: return
                _state.update { it.copy(confirming = null) }
                tell(confirmed, Gesture.Tap)
            }
            is DeckEvent.TimeAsked -> _state.update { it.copy(timing = event.component.id) }
            is DeckEvent.TimeChosen -> chooseTime(event.seconds)
            DeckEvent.AskedToRing -> {
                _state.update { it.copy(isAskingToRing = false) }
                viewModelScope.launch { settings.update { it.copy(wasAskedToRing = true) } }
            }
            DeckEvent.DesktopsAsked -> _state.update { it.copy(isChoosingDesktop = true) }
            is DeckEvent.DesktopChosen -> {
                _state.update { it.copy(isChoosingDesktop = false) }
                viewModelScope.launch { desktops.choose(event.fingerprint) }
            }
            DeckEvent.Dismissed ->
                _state.update { it.copy(confirming = null, timing = null, isChoosingDesktop = false) }
        }
    }

    private fun touch(component: Placed, gesture: Gesture) {
        val mustConfirm = gesture == Gesture.Tap && (component.control as? Control.Button)?.mustConfirm == true
        if (mustConfirm && _state.value.takes(component.control)) {
            _state.update { it.copy(confirming = component) }
        } else {
            tell(component, gesture)
        }
    }

    private fun tell(component: Placed, gesture: Gesture) {
        val isHeard = _state.value.takes(component.control) && deck.touch(component.id, gesture)
        if (!isHeard && !gesture.isQuiet()) _effects.trySend(DeckEffect.Unheard)
    }

    /** What comes many times a second, or by itself. */
    private fun Gesture.isQuiet() = this is Gesture.Move || this is Gesture.Scroll || this == Gesture.Release

    /** Nothing that belongs to the desktop before may stay, as the components of the two can have the same IDs. */
    private fun DeckUiState.shownAnew(desktop: String?) =
        if (desktop == this.desktop) this
        else copy(desktop = desktop, history = emptyMap(), confirming = null, timing = null)

    private fun reset(component: Placed) {
        val desktop = _state.value.layout?.desktop ?: return
        viewModelScope.launch { timers.update(desktop, component.id) { null } }
    }

    private suspend fun toggle(component: Placed) {
        val desktop = _state.value.layout?.desktop ?: return
        val now = clock.now()
        val total = (component.control as? Control.Countdown)?.millis
        timers.update(desktop, component.id) { run ->
            val hasEnded = run != null && total != null && run.elapsed(now) >= total
            if (hasEnded) null else (run ?: Run(startedAt = null)).toggled(now)
        }
        if (total != null && !_state.value.settings.wasAskedToRing && bell.readiness() != Bell.Readiness.READY) {
            _state.update { it.copy(isAskingToRing = true) }
        }
    }

    private fun chooseTime(seconds: Long) {
        val placed = _state.value.timed ?: return
        val usual = (placed.control as? Control.Countdown)?.usual ?: return
        val desktop = _state.value.layout?.desktop ?: return
        _state.update { it.copy(timing = null) }
        val time = ChosenTime(seconds, insteadOf = usual).takeIf { seconds != usual }
        viewModelScope.launch { timers.choose(desktop, placed.id, time) }
    }

    /**
     * Runs [work] while someone looks at the state, and a moment longer so that turning the phone does not
     * matter. Nothing in here may collect [_state], because that counts as looking.
     */
    private suspend fun whileShown(work: suspend CoroutineScope.() -> Unit) {
        _state.subscriptionCount
            .map { it > 0 }
            .distinctUntilChanged()
            .transformLatest { isShown ->
                if (!isShown) delay(LINGERS)
                emit(isShown)
            }
            .distinctUntilChanged()
            .collectLatest { isShown -> if (isShown) coroutineScope(work) }
    }

    /** The desktop only says what changes, so the graphs look at the latest value themselves. */
    private suspend fun keepHistory() {
        while (true) {
            delay(SAMPLED_EVERY)
            _state.update { now ->
                val graphs = now.layout?.pages.orEmpty().filter { it.id == page }.flatMap { it.components }
                val latest = graphs.mapNotNull { placed -> now.graphed(placed)?.let { placed.id to it } }
                val history = latest.fold(now.history) { history, (id, point) ->
                    history + (id to (history[id].orEmpty() + point).takeLast(SAMPLES))
                }
                now.copy(history = history)
            }
        }
    }

    private fun DeckUiState.graphed(placed: Placed): GraphPoint? = when (val control = placed.control) {
        Control.Gauge(GaugeView.GRAPH) ->
            (states[placed.id] as? ComponentState.Gauge)?.takeIf { isConnected }?.let { GraphPoint(it.fill, it.second, it.full) }
        is Control.PhoneBattery -> battery?.takeIf { control.view == GaugeView.GRAPH }?.let { GraphPoint(it.charge) }
        else -> null
    }

    private suspend fun followCountdowns() = countdowns.ends.filterNotNull().collect { ends ->
        deck.follow(ends.byComponent)
        bell.plan(ends)
    }

    /** What the bell has said of the deck that is shown now, the deck says by itself. */
    private suspend fun hushBell() {
        val desktop = countdowns.layout.map { it?.desktop }.distinctUntilChanged()
        combine(desktop, presence.isInFront) { shown, isInFront -> shown.takeIf { isInFront } }
            .collect { if (it != null) bell.hush(it) }
    }

    /** Rings from the end of a countdown until it is touched, or for a while. Otherwise [bell] does. */
    private suspend fun watchCountdowns() {
        val ends = countdowns.ends.map { ends -> ends?.byComponent.orEmpty().values.map { it.at } }
        combine(ends, presence.isInFront) { at, isInFront -> at.takeIf { isInFront }.orEmpty() }
            .distinctUntilChanged()
            .collectLatest { at ->
                try {
                    while (true) {
                        val now = clock.now()
                        if (at.any { now - it in 0 until RINGS_FOR }) ring() else silence()
                        val next = at.flatMap { listOf(it, it + RINGS_FOR) }.filter { it > now }.minOrNull()
                        if (next == null) awaitCancellation() else delay(next - now)
                    }
                } finally {
                    silence()
                }
            }
    }

    private fun ring() {
        val settings = _state.value.settings
        alarm.start(withSound = settings.countdownSound, withVibration = settings.haptics)
        _state.update { it.copy(isRinging = true) }
    }

    private fun silence() {
        alarm.stop()
        _state.update { it.copy(isRinging = false) }
    }

    private companion object {
        val LINGERS = 2.seconds
        val SAMPLED_EVERY = 2.seconds
        const val SAMPLES = GRAPH_POINTS
        const val RINGS_FOR = 60_000L
    }
}

internal val Control.Countdown.millis get() = seconds * 1_000
