package dev.samuelba.temoto.core.model

data class Address(val host: String, val port: Int)

/** The desktop this phone trusts, known by its certificate's [fingerprint]. [version] is that of its Temoto. */
data class PairedDesktop(
    val fingerprint: String,
    val name: String,
    val addresses: List<Address>,
    val version: String? = null,
)

/** Whether this is a version such as 0.2.0, and newer than [other]. */
fun String.isNewerVersionThan(other: String): Boolean {
    val (mine, its) = versionNumbers() to other.versionNumbers()
    if (mine == null || its == null) return false
    return mine.zip(its).firstOrNull { (a, b) -> a != b }?.let { (a, b) -> a > b } ?: false
}

private fun String.versionNumbers(): List<Int>? =
    substringBefore('-').split('.').mapNotNull(String::toIntOrNull).takeIf { it.size == 3 }

enum class Way { USB, NETWORK }

sealed interface LinkStatus {
    data object NotPaired : LinkStatus
    data object Connecting : LinkStatus
    data class Connected(val way: Way) : LinkStatus
    data class Refused(val reason: Refusal) : LinkStatus
}

enum class Refusal { VERSION, NOT_PAIRED, EXPIRED, DECLINED, BUSY }

/** A desktop to pair with by comparing digits. */
sealed interface FoundDesktop {
    data object OnUsb : FoundDesktop
    data class OnNetwork(val name: String, val addresses: List<Address>) : FoundDesktop
}

sealed interface PairingStep {
    data object Connecting : PairingStep

    /** Both screens show these; the user must say on both that they are the same. */
    data class CompareDigits(val digits: String) : PairingStep
    data object WaitingForDesktop : PairingStep
    data class Paired(val desktop: String) : PairingStep
    data class Failed(val reason: PairingFailure) : PairingStep
}

sealed interface PairingFailure {
    data object NotAnOffer : PairingFailure
    data object Unreachable : PairingFailure

    /** The desktop knows this phone, but this phone has no proof that it is that desktop. */
    data object AlreadyKnown : PairingFailure
    data class Refused(val reason: Refusal) : PairingFailure
}
