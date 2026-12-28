package dev.samuelba.temoto.feature.settings

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import dev.samuelba.temoto.core.domain.Bell
import dev.samuelba.temoto.core.domain.DesktopRepository
import dev.samuelba.temoto.core.domain.PairingRepository
import dev.samuelba.temoto.core.domain.SettingsRepository
import dev.samuelba.temoto.core.model.DimAfter
import dev.samuelba.temoto.core.model.Settings
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import javax.inject.Inject

data class SettingsUiState(
    val settings: Settings = Settings(),
    val desktop: String? = null,
    /** Of Temoto on the desktop. */
    val desktopVersion: String? = null,
    /** Whether to ask if the desktop shall really be forgotten. */
    val isForgetting: Boolean = false,
    /** What the user allows countdowns to do while the app is closed. */
    val readiness: Bell.Readiness = Bell.Readiness.READY,
)

sealed interface SettingsEvent {
    data class HapticsChanged(val isOn: Boolean) : SettingsEvent
    data class KeepScreenOnChanged(val isOn: Boolean) : SettingsEvent
    data class DimAfterChanged(val dimAfter: DimAfter) : SettingsEvent
    data class CountdownSoundChanged(val isOn: Boolean) : SettingsEvent

    /** Also when the user comes back from the settings of the phone. */
    data object Shown : SettingsEvent
    data object ForgetAsked : SettingsEvent
    data object ForgetConfirmed : SettingsEvent
    data object ForgetCancelled : SettingsEvent
}

@HiltViewModel
class SettingsViewModel @Inject constructor(
    private val settings: SettingsRepository,
    private val pairing: PairingRepository,
    private val bell: Bell,
    desktops: DesktopRepository,
) : ViewModel() {

    private val isForgetting = MutableStateFlow(false)
    private val readiness = MutableStateFlow(bell.readiness())

    val state: StateFlow<SettingsUiState> =
        combine(settings.settings, desktops.desktop, isForgetting, readiness) { settings, desktop, isForgetting, readiness ->
            SettingsUiState(settings, desktop?.name, desktop?.version, isForgetting, readiness)
        }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), SettingsUiState())

    fun onEvent(event: SettingsEvent) {
        when (event) {
            is SettingsEvent.HapticsChanged -> change { it.copy(haptics = event.isOn) }
            is SettingsEvent.KeepScreenOnChanged -> change { it.copy(keepScreenOn = event.isOn) }
            is SettingsEvent.DimAfterChanged -> change { it.copy(dimAfter = event.dimAfter) }
            is SettingsEvent.CountdownSoundChanged -> change { it.copy(countdownSound = event.isOn) }
            SettingsEvent.Shown -> readiness.value = bell.readiness()
            SettingsEvent.ForgetAsked -> isForgetting.value = true
            SettingsEvent.ForgetCancelled -> isForgetting.value = false
            SettingsEvent.ForgetConfirmed -> {
                isForgetting.value = false
                viewModelScope.launch { pairing.forget() }
            }
        }
    }

    private fun change(change: (Settings) -> Settings) {
        viewModelScope.launch { settings.update(change) }
    }
}
