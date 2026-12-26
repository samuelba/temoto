package dev.samuelba.temoto.core.link

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Build
import dagger.hilt.android.qualifiers.ApplicationContext
import dev.samuelba.temoto.core.model.Address
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.flow.onStart
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull
import java.net.InetAddress
import javax.inject.Inject
import kotlin.coroutines.resume
import kotlin.time.Duration.Companion.seconds

/** A desktop that announces itself on the network. Anyone can claim to be one: [id] only tells where to look. */
internal data class Announced(val id: String, val name: String, val addresses: List<Address>)

internal fun interface Discovery {
    /** The desktops on this network, for as long as this is collected. */
    fun desktops(): Flow<List<Announced>>
}

internal class NsdDiscovery @Inject constructor(@ApplicationContext private val context: Context) : Discovery {

    override fun desktops(): Flow<List<Announced>> = callbackFlow {
        val nsd = context.getSystemService(NsdManager::class.java)
        if (nsd == null) {
            awaitClose()
            return@callbackFlow
        }
        val names = Channel<Pair<NsdServiceInfo, Boolean>>(Channel.UNLIMITED)
        val listener = object : NsdManager.DiscoveryListener {
            override fun onServiceFound(service: NsdServiceInfo) {
                names.trySend(service to true)
            }

            override fun onServiceLost(service: NsdServiceInfo) {
                names.trySend(service to false)
            }

            override fun onDiscoveryStarted(type: String) = Unit
            override fun onDiscoveryStopped(type: String) = Unit
            override fun onStopDiscoveryFailed(type: String, error: Int) = Unit
            override fun onStartDiscoveryFailed(type: String, error: Int) = Unit
        }
        // Android looks up one service at a time.
        launch {
            val found = LinkedHashMap<String, Announced>()
            for ((service, isThere) in names) {
                val announced = if (isThere) nsd.lookUp(service) else null
                if (announced == null) found -= service.serviceName else found[service.serviceName] = announced
                send(found.values.toList())
            }
        }
        // Without the permission for the local network this throws, or finds nothing.
        val isStarted = runCatching { nsd.discoverServices(TYPE, NsdManager.PROTOCOL_DNS_SD, listener) }.isSuccess
        awaitClose { if (isStarted) runCatching { nsd.stopServiceDiscovery(listener) } }
    }.onStart { emit(emptyList()) }

    private suspend fun NsdManager.lookUp(service: NsdServiceInfo): Announced? {
        repeat(ATTEMPTS) {
            withTimeoutOrNull(LOOK_UP) { resolve(service) }?.toAnnounced()?.let { return it }
            delay(1.seconds)
        }
        return null
    }

    @Suppress("DEPRECATION") // The replacement needs Android 14.
    private suspend fun NsdManager.resolve(service: NsdServiceInfo): NsdServiceInfo? =
        suspendCancellableCoroutine { continuation ->
            val listener = object : NsdManager.ResolveListener {
                override fun onServiceResolved(resolved: NsdServiceInfo) {
                    if (continuation.isActive) continuation.resume(resolved)
                }

                override fun onResolveFailed(service: NsdServiceInfo, error: Int) {
                    if (continuation.isActive) continuation.resume(null)
                }
            }
            runCatching { resolveService(service, listener) }.onFailure {
                if (continuation.isActive) continuation.resume(null)
            }
        }

    private fun NsdServiceInfo.toAnnounced(): Announced? {
        val id = attributes["id"]?.decodeToString()?.takeIf { it.isHex(bytes = 8) } ?: return null
        val name = attributes["name"]?.decodeToString()?.take(MAX_NAME) ?: serviceName
        val addresses = hosts().mapNotNull { it.hostAddress }.map { Address(it, port) }
        return Announced(id, name, addresses).takeIf { addresses.isNotEmpty() }
    }

    @Suppress("DEPRECATION")
    private fun NsdServiceInfo.hosts(): List<InetAddress> =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) hostAddresses else listOfNotNull(host)

    private companion object {
        const val TYPE = "_temoto._tcp"
        const val ATTEMPTS = 3
        const val MAX_NAME = 60
        val LOOK_UP = 5.seconds
    }
}
