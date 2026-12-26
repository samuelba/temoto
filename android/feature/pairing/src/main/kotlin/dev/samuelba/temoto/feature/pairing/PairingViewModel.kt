package dev.samuelba.temoto.feature.pairing

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import dev.samuelba.temoto.core.domain.PairingRepository
import dev.samuelba.temoto.core.model.FoundDesktop
import dev.samuelba.temoto.core.model.PairingStep
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.onStart
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import javax.inject.Inject

private const val LINGERS_MILLIS = 2_000L

@HiltViewModel
@OptIn(ExperimentalCoroutinesApi::class)
class PairingViewModel @Inject constructor(private val pairing: PairingRepository) : ViewModel() {

    private val progress = MutableStateFlow(PairingUiState())
    private val searches = MutableStateFlow(0)

    /** Desktops are looked for only while someone watches. */
    val state: StateFlow<PairingUiState> =
        combine(progress, searches.flatMapLatest { pairing.desktops() }.onStart { emit(emptyList()) }) { now, found ->
            now.copy(found = found)
        }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(LINGERS_MILLIS), PairingUiState())

    private var attempt: Job? = null
    private var digitsMatch = CompletableDeferred<Unit>()

    fun onEvent(event: PairingEvent) {
        when (event) {
            PairingEvent.ScanOpened -> progress.update { it.copy(isScanning = true, seesOtherCode = false) }
            is PairingEvent.CodeSeen -> onCode(event.code)
            is PairingEvent.Chosen -> pairWithDigits(event.desktop)
            PairingEvent.DigitsConfirmed -> digitsMatch.complete(Unit)
            PairingEvent.Cancelled -> cancel()
            PairingEvent.NetworkAnswered -> searches.update { it + 1 }
        }
    }

    /** The camera sees the same code many times a second. */
    private fun onCode(code: String) {
        if (!progress.value.isScanning) return
        if (pairing.isOffer(code)) attempt(pairing.pairWithOffer(code)) else progress.update { it.copy(seesOtherCode = true) }
    }

    private fun pairWithDigits(desktop: FoundDesktop) {
        val confirmed = CompletableDeferred<Unit>().also { digitsMatch = it }
        attempt(pairing.pairWithDigits(desktop, digitsMatch = confirmed::await))
    }

    private fun attempt(steps: Flow<PairingStep>) {
        attempt?.cancel()
        progress.update { it.copy(isScanning = false, step = PairingStep.Connecting) }
        attempt = viewModelScope.launch { steps.collect { step -> progress.update { it.copy(step = step) } } }
    }

    private fun cancel() {
        if (progress.value.step is PairingStep.Paired) return
        attempt?.cancel()
        progress.update { it.copy(isScanning = false, step = null) }
    }
}
