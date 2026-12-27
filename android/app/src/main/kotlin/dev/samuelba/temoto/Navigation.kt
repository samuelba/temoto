package dev.samuelba.temoto

import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.dropUnlessResumed
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import dev.samuelba.temoto.core.model.Orientation
import dev.samuelba.temoto.feature.deck.DeckRoute
import dev.samuelba.temoto.feature.pairing.PairingRoute
import dev.samuelba.temoto.feature.settings.SettingsRoute
import kotlinx.serialization.Serializable

@Serializable
private data object Deck

@Serializable
private data object Pairing

@Serializable
private data object Settings

/** [onDeckShown] and [onDeckLeft] let the window fit what is on it. */
@Composable
internal fun Navigation(onDeckShown: (Orientation?, keepScreenOn: Boolean) -> Unit, onDeckLeft: () -> Unit) {
    val controller = rememberNavController()
    val context = LocalContext.current
    val getApp = { context.openAppPage() }
    NavHost(controller, startDestination = Deck) {
        composable<Deck> {
            DisposableEffect(Unit) { onDispose(onDeckLeft) }
            DeckRoute(
                onPair = dropUnlessResumed { controller.navigate(Pairing) },
                onGetApp = getApp,
                onSettings = dropUnlessResumed { controller.navigate(Settings) },
                onShown = onDeckShown,
            )
        }
        composable<Pairing> {
            PairingRoute(
                onClose = dropUnlessResumed { controller.popBackStack() },
                onPaired = { controller.popBackStack(Deck, inclusive = false) },
            )
        }
        composable<Settings> {
            SettingsRoute(
                version = BuildConfig.VERSION_NAME,
                onClose = dropUnlessResumed { controller.popBackStack() },
                onPair = dropUnlessResumed { controller.navigate(Pairing) },
                onGetApp = getApp,
            )
        }
    }
}
