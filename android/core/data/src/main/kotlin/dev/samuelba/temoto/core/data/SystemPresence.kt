package dev.samuelba.temoto.core.data

import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.ProcessLifecycleOwner
import dev.samuelba.temoto.core.domain.Presence
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import javax.inject.Inject
import javax.inject.Singleton

@Singleton
internal class SystemPresence @Inject constructor() : Presence {

    private val app = ProcessLifecycleOwner.get().lifecycle

    override val isInFront = MutableStateFlow(app.currentState.isAtLeast(Lifecycle.State.STARTED))

    init {
        CoroutineScope(Dispatchers.Main.immediate).launch {
            app.addObserver(
                LifecycleEventObserver { _, _ ->
                    isInFront.value = app.currentState.isAtLeast(Lifecycle.State.STARTED)
                },
            )
        }
    }
}
