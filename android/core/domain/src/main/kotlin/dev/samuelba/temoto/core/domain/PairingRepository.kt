package dev.samuelba.temoto.core.domain

import dev.samuelba.temoto.core.model.FoundDesktop
import dev.samuelba.temoto.core.model.PairingStep
import kotlinx.coroutines.flow.Flow

interface PairingRepository {
    /** The desktops within reach, for as long as this is collected. */
    fun desktops(): Flow<List<FoundDesktop>>

    /** Whether a scanned code is one of Temoto's. */
    fun isOffer(code: String): Boolean

    /** Pairs with the desktop whose QR code says [code], which proves who it is. */
    fun pairWithOffer(code: String): Flow<PairingStep>

    /** [digitsMatch] returns once the user confirmed that both screens show the same digits. */
    fun pairWithDigits(desktop: FoundDesktop, digitsMatch: suspend () -> Unit): Flow<PairingStep>

    /** Forgets a paired desktop, and this phone's identity with the last one. */
    suspend fun forget(fingerprint: String)
}
