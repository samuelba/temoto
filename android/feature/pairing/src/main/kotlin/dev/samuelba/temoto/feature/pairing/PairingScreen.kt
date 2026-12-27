package dev.samuelba.temoto.feature.pairing

import androidx.activity.compose.BackHandler
import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.samuelba.temoto.core.designsystem.AskForNetwork
import dev.samuelba.temoto.core.designsystem.LocalPalette
import dev.samuelba.temoto.core.designsystem.TemotoTheme
import dev.samuelba.temoto.core.model.FoundDesktop
import dev.samuelba.temoto.core.model.PairingFailure
import dev.samuelba.temoto.core.model.PairingStep
import dev.samuelba.temoto.core.model.Refusal
import kotlinx.coroutines.delay
import dev.samuelba.temoto.core.designsystem.R as Design

private const val PAIRED_SHOWN_MILLIS = 1_200L

@Composable
fun PairingRoute(onClose: () -> Unit, onPaired: () -> Unit, viewModel: PairingViewModel = hiltViewModel()) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    AskForNetwork(onAnswer = { viewModel.onEvent(PairingEvent.NetworkAnswered) })
    LaunchedEffect(state.step) {
        if (state.step is PairingStep.Paired) {
            delay(PAIRED_SHOWN_MILLIS)
            onPaired()
        }
    }
    PairingScreen(state, viewModel::onEvent, onClose)
}

@Composable
internal fun PairingScreen(state: PairingUiState, onEvent: (PairingEvent) -> Unit, onClose: () -> Unit) {
    val canStepBack = state.isScanning || state.step != null
    val back = { if (canStepBack) onEvent(PairingEvent.Cancelled) else onClose() }
    BackHandler(enabled = canStepBack, back)
    TemotoTheme {
        val palette = LocalPalette.current
        Box(Modifier.fillMaxSize().background(palette.background)) {
            val step = state.step
            when {
                step != null -> Step(step, onEvent)
                state.isScanning -> ScanScreen(state.seesOtherCode, onEvent)
                else -> Choice(state.found, onEvent)
            }
            if (step !is PairingStep.Paired) {
                IconButton(back, Modifier.safeDrawingPadding().padding(8.dp)) {
                    val tint = if (state.isScanning) Color.White else palette.text
                    Icon(painterResource(Design.drawable.ic_arrow_left), stringResource(R.string.pairing_back), tint = tint)
                }
            }
        }
    }
}

@Composable
private fun Centered(content: @Composable ColumnScope.() -> Unit) {
    Box(Modifier.fillMaxSize().safeDrawingPadding(), Alignment.Center) {
        Column(
            Modifier.widthIn(max = 480.dp).verticalScroll(rememberScrollState()).padding(horizontal = 24.dp, vertical = 64.dp),
            Arrangement.spacedBy(12.dp),
            Alignment.CenterHorizontally,
            content,
        )
    }
}

@Composable
private fun Title(text: String) = Text(
    text,
    Modifier.semantics { liveRegion = LiveRegionMode.Polite },
    color = LocalPalette.current.text,
    style = MaterialTheme.typography.headlineSmall,
    textAlign = TextAlign.Center,
)

@Composable
private fun Hint(text: String) = Text(
    text,
    color = LocalPalette.current.muted,
    style = MaterialTheme.typography.bodyMedium,
    textAlign = TextAlign.Center,
)

@Composable
private fun Choice(found: List<FoundDesktop>, onEvent: (PairingEvent) -> Unit) = Centered {
    var isTyping by rememberSaveable { mutableStateOf(false) }
    val palette = LocalPalette.current
    Title(stringResource(R.string.pairing_title))
    Hint(stringResource(R.string.pairing_first))
    Button({ onEvent(PairingEvent.ScanOpened) }, Modifier.padding(vertical = 12.dp).heightIn(min = 52.dp).fillMaxWidth()) {
        Icon(painterResource(Design.drawable.ic_qr_code), null, Modifier.padding(end = 10.dp).size(20.dp))
        Text(stringResource(R.string.pairing_scan), style = MaterialTheme.typography.titleMedium)
    }
    Text(
        stringResource(R.string.pairing_or),
        Modifier.padding(top = 12.dp),
        color = palette.text,
        style = MaterialTheme.typography.titleMedium,
    )
    Hint(stringResource(R.string.pairing_or_hint))
    found.forEach { desktop ->
        val (icon, name) = when (desktop) {
            FoundDesktop.OnUsb -> Design.drawable.ic_usb to stringResource(R.string.pairing_on_usb)
            is FoundDesktop.OnNetwork -> Design.drawable.ic_monitor to desktop.name
        }
        Choice(icon, name) { onEvent(PairingEvent.Chosen(desktop)) }
    }
    if (found.none { it is FoundDesktop.OnNetwork }) {
        Row(
            Modifier.padding(vertical = 8.dp),
            Arrangement.spacedBy(10.dp),
            Alignment.CenterVertically,
        ) {
            CircularProgressIndicator(Modifier.size(14.dp), palette.accent, strokeWidth = 2.dp)
            Hint(stringResource(R.string.pairing_searching))
        }
    }
    if (FoundDesktop.OnUsb !in found) Hint(stringResource(R.string.pairing_usb_hint))
    TextButton({ isTyping = true }) { Text(stringResource(R.string.pairing_address)) }
    if (isTyping) {
        AddressDialog(onDismiss = { isTyping = false }) {
            isTyping = false
            onEvent(PairingEvent.Chosen(it))
        }
    }
}

@Composable
private fun Choice(@DrawableRes icon: Int, name: String, onClick: () -> Unit) {
    val palette = LocalPalette.current
    Row(
        Modifier.fillMaxWidth().clip(MaterialTheme.shapes.large).background(palette.surface).clickable(onClick = onClick)
            .padding(16.dp),
        Arrangement.spacedBy(14.dp),
        Alignment.CenterVertically,
    ) {
        Icon(painterResource(icon), null, Modifier.size(22.dp), palette.accent)
        Text(name, Modifier.weight(1f), color = palette.text, style = MaterialTheme.typography.titleMedium)
        Icon(painterResource(Design.drawable.ic_chevron_right), null, Modifier.size(18.dp), palette.muted)
    }
}

@Composable
private fun AddressDialog(onDismiss: () -> Unit, onDone: (FoundDesktop) -> Unit) {
    var text by rememberSaveable { mutableStateOf("") }
    var isWrong by rememberSaveable { mutableStateOf(false) }
    val done = {
        val address = typedAddress(text)
        if (address == null) isWrong = true else onDone(FoundDesktop.OnNetwork(text, listOf(address)))
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        confirmButton = { TextButton(done) { Text(stringResource(R.string.pairing_connect)) } },
        dismissButton = { TextButton(onDismiss) { Text(stringResource(R.string.pairing_cancel)) } },
        title = { Text(stringResource(R.string.pairing_address)) },
        text = {
            OutlinedTextField(
                value = text,
                onValueChange = {
                    text = it
                    isWrong = false
                },
                placeholder = { Text(stringResource(R.string.pairing_address_hint)) },
                supportingText = { if (isWrong) Text(stringResource(R.string.pairing_address_wrong)) },
                isError = isWrong,
                singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Go),
                keyboardActions = KeyboardActions(onGo = { done() }),
            )
        },
    )
}

@Composable
private fun Step(step: PairingStep, onEvent: (PairingEvent) -> Unit) = Centered {
    val palette = LocalPalette.current
    when (step) {
        PairingStep.Connecting -> {
            CircularProgressIndicator(Modifier.size(36.dp), palette.accent, strokeWidth = 3.dp)
            Title(stringResource(R.string.pairing_connecting))
        }
        is PairingStep.CompareDigits -> {
            Title(stringResource(R.string.pairing_compare))
            Digits(step.digits)
            Hint(stringResource(R.string.pairing_compare_hint))
            Button({ onEvent(PairingEvent.DigitsConfirmed) }, Modifier.heightIn(min = 52.dp).fillMaxWidth()) {
                Text(stringResource(R.string.pairing_same), style = MaterialTheme.typography.titleMedium)
            }
            TextButton({ onEvent(PairingEvent.Cancelled) }) { Text(stringResource(R.string.pairing_cancel)) }
        }
        PairingStep.WaitingForDesktop -> {
            CircularProgressIndicator(Modifier.size(36.dp), palette.accent, strokeWidth = 3.dp)
            Title(stringResource(R.string.pairing_waiting))
        }
        is PairingStep.Paired -> {
            Icon(painterResource(Design.drawable.ic_check), null, Modifier.size(48.dp), palette.success)
            Title(stringResource(R.string.pairing_done, step.desktop))
        }
        is PairingStep.Failed -> {
            Icon(painterResource(Design.drawable.ic_triangle_alert), null, Modifier.size(40.dp), palette.warning)
            Title(stringResource(R.string.pairing_failed))
            Hint(stringResource(step.reason.text()))
            Button({ onEvent(PairingEvent.Cancelled) }) { Text(stringResource(R.string.pairing_again)) }
        }
    }
}

@Composable
private fun Digits(digits: String) {
    val spoken = digits.toList().joinToString(" ")
    Text(
        digits.chunked(3).joinToString(" "),
        Modifier.padding(vertical = 12.dp).semantics { contentDescription = spoken },
        color = LocalPalette.current.accent,
        style = MaterialTheme.typography.displayLarge.copy(fontFeatureSettings = "tnum", letterSpacing = 2.sp),
        maxLines = 1,
    )
}

private fun PairingFailure.text(): Int = when (this) {
    PairingFailure.NotAnOffer -> R.string.pairing_failed_offer
    PairingFailure.Unreachable -> R.string.pairing_failed_unreachable
    PairingFailure.AlreadyKnown -> R.string.pairing_failed_known
    is PairingFailure.Refused -> when (reason) {
        Refusal.VERSION -> R.string.pairing_failed_version
        Refusal.NOT_PAIRED -> R.string.pairing_failed_closed
        Refusal.EXPIRED -> R.string.pairing_failed_expired
        Refusal.DECLINED -> R.string.pairing_failed_declined
        Refusal.BUSY -> R.string.pairing_failed_busy
    }
}
