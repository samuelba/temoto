package dev.samuelba.temoto.core.testing

import dev.samuelba.temoto.core.domain.Alarm
import dev.samuelba.temoto.core.domain.BatteryRepository
import dev.samuelba.temoto.core.domain.Bell
import dev.samuelba.temoto.core.domain.DeckRepository
import dev.samuelba.temoto.core.domain.DesktopRepository
import dev.samuelba.temoto.core.domain.PairingRepository
import dev.samuelba.temoto.core.domain.Presence
import dev.samuelba.temoto.core.domain.SettingsRepository
import dev.samuelba.temoto.core.domain.TimerRepository
import dev.samuelba.temoto.core.model.Battery
import dev.samuelba.temoto.core.model.ChosenTime
import dev.samuelba.temoto.core.model.ComponentId
import dev.samuelba.temoto.core.model.ComponentState
import dev.samuelba.temoto.core.model.CountdownEnd
import dev.samuelba.temoto.core.model.FoundDesktop
import dev.samuelba.temoto.core.model.Gesture
import dev.samuelba.temoto.core.model.Layout
import dev.samuelba.temoto.core.model.LinkStatus
import dev.samuelba.temoto.core.model.PageId
import dev.samuelba.temoto.core.model.PairedDesktop
import dev.samuelba.temoto.core.model.PairingStep
import dev.samuelba.temoto.core.model.Picture
import dev.samuelba.temoto.core.model.PictureId
import dev.samuelba.temoto.core.model.Run
import dev.samuelba.temoto.core.model.Settings
import dev.samuelba.temoto.core.model.Way
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.flow.updateAndGet

class FakeDeckRepository(layout: Layout? = null) : DeckRepository {
    override val status = MutableStateFlow<LinkStatus>(LinkStatus.Connected(Way.NETWORK))
    override val layout = MutableStateFlow(layout)
    override val states = MutableStateFlow<Map<ComponentId, ComponentState>>(emptyMap())
    override val pictures = MutableStateFlow<Map<PictureId, Picture>>(emptyMap())
    override val isLocked = MutableStateFlow(false)
    override val turns = MutableSharedFlow<PageId>()

    /** How many want to be connected. */
    val connections = MutableStateFlow(0)
    val shown = mutableListOf<PageId>()
    val touches = mutableListOf<Pair<ComponentId, Gesture>>()
    var countdowns = emptyMap<ComponentId, CountdownEnd>()
        private set

    override suspend fun stayConnected(): Nothing {
        connections.update { it + 1 }
        try {
            awaitCancellation()
        } finally {
            connections.update { it - 1 }
        }
    }

    override fun show(page: PageId) {
        shown += page
    }

    override fun touch(component: ComponentId, gesture: Gesture): Boolean {
        if (status.value !is LinkStatus.Connected) return false
        touches += component to gesture
        return true
    }

    override fun follow(countdowns: Map<ComponentId, CountdownEnd>) {
        this.countdowns = countdowns
    }
}

class FakeDesktopRepository(desktop: PairedDesktop? = null) : DesktopRepository {
    override val desktop = MutableStateFlow(desktop)
    override suspend fun save(desktop: PairedDesktop?) {
        this.desktop.value = desktop
    }

    override suspend fun update(fingerprint: String, change: (PairedDesktop) -> PairedDesktop): PairedDesktop? =
        desktop.updateAndGet { now -> if (now?.fingerprint == fingerprint) change(now) else now }
            ?.takeIf { it.fingerprint == fingerprint }
}

class FakeSettingsRepository(settings: Settings = Settings()) : SettingsRepository {
    override val settings = MutableStateFlow(settings)
    override suspend fun update(change: (Settings) -> Settings) = settings.update(change)
}

class FakeTimerRepository(runs: Map<ComponentId, Run> = emptyMap()) : TimerRepository {
    override val runs = MutableStateFlow(runs)
    override suspend fun update(component: ComponentId, change: (Run?) -> Run?) = runs.update { before ->
        change(before[component])?.let { before + (component to it) } ?: (before - component)
    }

    override val times = MutableStateFlow<Map<ComponentId, ChosenTime>>(emptyMap())
    override suspend fun choose(component: ComponentId, time: ChosenTime?) = times.update { before ->
        if (time == null) before - component else before + (component to time)
    }
}

class FakeBatteryRepository(battery: Battery = Battery(charge = 0.8f, isCharging = false)) : BatteryRepository {
    override val battery = MutableStateFlow(battery)
}

class FakeAlarm : Alarm {
    var isRinging = false
        private set

    override fun start(withSound: Boolean, withVibration: Boolean) {
        isRinging = true
    }

    override fun stop() {
        isRinging = false
    }
}

class FakePresence(isInFront: Boolean = true) : Presence {
    override val isInFront = MutableStateFlow(isInFront)
}

class FakeBell(var readiness: Bell.Readiness = Bell.Readiness.READY) : Bell {
    var planned = emptyMap<ComponentId, CountdownEnd>()
        private set
    var hushes = 0
        private set

    override suspend fun plan(ends: Map<ComponentId, CountdownEnd>) {
        planned = ends
    }

    override fun hush() {
        hushes++
    }

    override fun readiness() = readiness
}

class FakePairingRepository : PairingRepository {
    val found = MutableStateFlow<List<FoundDesktop>>(emptyList())

    /** What the desktop answers, one step after the other. */
    val steps = MutableSharedFlow<PairingStep>()
    val asked = mutableListOf<Any>()
    var isConfirmed = false
        private set
    var isForgotten = false
        private set

    override fun desktops(): Flow<List<FoundDesktop>> = found

    override fun isOffer(code: String) = code.startsWith("temoto:")

    override fun pairWithOffer(code: String): Flow<PairingStep> {
        asked += code
        return steps
    }

    override fun pairWithDigits(desktop: FoundDesktop, digitsMatch: suspend () -> Unit): Flow<PairingStep> = flow {
        asked += desktop
        emit(PairingStep.CompareDigits("123456"))
        digitsMatch()
        isConfirmed = true
        steps.collect(::emit)
    }

    override suspend fun forget() {
        isForgotten = true
    }
}
