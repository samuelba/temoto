package dev.samuelba.temoto.feature.pairing

import dev.samuelba.temoto.core.model.FoundDesktop
import dev.samuelba.temoto.core.model.PairingStep

data class PairingUiState(
    val found: List<FoundDesktop> = emptyList(),
    val isScanning: Boolean = false,
    /** Whether the camera sees a code that is not one of Temoto's. */
    val seesOtherCode: Boolean = false,
    /** How far it is, once a desktop was chosen. */
    val step: PairingStep? = null,
)

sealed interface PairingEvent {
    data object ScanOpened : PairingEvent
    data class CodeSeen(val code: String) : PairingEvent
    data class Chosen(val desktop: FoundDesktop) : PairingEvent
    data object DigitsConfirmed : PairingEvent

    /** One step back. */
    data object Cancelled : PairingEvent

    /** The user said whether the app may use the local network. */
    data object NetworkAnswered : PairingEvent
}
