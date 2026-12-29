package dev.samuelba.temoto.feature.settings

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.samuelba.temoto.core.designsystem.LocalPalette
import dev.samuelba.temoto.core.designsystem.TemotoTheme
import dev.samuelba.temoto.core.designsystem.rememberAskToRing
import dev.samuelba.temoto.core.domain.Bell.Readiness
import dev.samuelba.temoto.core.model.ClockAfter
import dev.samuelba.temoto.core.model.Dial
import dev.samuelba.temoto.core.model.DimAfter
import dev.samuelba.temoto.core.model.PairedDesktop
import dev.samuelba.temoto.core.model.isNewerVersionThan
import dev.samuelba.temoto.core.designsystem.R as Design

@Composable
fun SettingsRoute(
    version: String,
    onClose: () -> Unit,
    onPair: () -> Unit,
    onGetApp: () -> Unit,
    viewModel: SettingsViewModel = hiltViewModel(),
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    LifecycleResumeEffect(Unit) {
        viewModel.onEvent(SettingsEvent.Shown)
        onPauseOrDispose {}
    }
    SettingsScreen(state, version, viewModel::onEvent, onClose, onPair, onGetApp, rememberAskToRing())
}

@Composable
internal fun SettingsScreen(
    state: SettingsUiState,
    version: String,
    onEvent: (SettingsEvent) -> Unit,
    onClose: () -> Unit,
    onPair: () -> Unit,
    onGetApp: () -> Unit,
    onAskToRing: () -> Unit = {},
) = TemotoTheme {
    val palette = LocalPalette.current
    Box(Modifier.fillMaxSize().background(palette.background).safeDrawingPadding(), Alignment.TopCenter) {
        Column(
            Modifier.widthIn(max = 560.dp).verticalScroll(rememberScrollState()).padding(16.dp),
            Arrangement.spacedBy(8.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClose) {
                    Icon(
                        painterResource(Design.drawable.ic_arrow_left),
                        stringResource(R.string.settings_back),
                        tint = palette.text,
                    )
                }
                Text(
                    stringResource(R.string.settings_title),
                    Modifier.padding(start = 8.dp).semantics { heading() },
                    color = palette.text,
                    style = MaterialTheme.typography.headlineSmall,
                )
            }
            state.desktop?.version?.takeIf { it.isNewerVersionThan(version) }?.let { newer ->
                Group(stringResource(R.string.settings_update)) {
                    Line(
                        stringResource(R.string.settings_get_app, newer),
                        Modifier.clickable(onClick = onGetApp),
                        stringResource(R.string.settings_get_app_hint, version),
                        Design.drawable.ic_download,
                    )
                }
            }
            val hasSeveral = state.desktops.size > 1
            Group(stringResource(if (hasSeveral) R.string.settings_computers else R.string.settings_computer)) {
                when {
                    hasSeveral -> DesktopChoice(state.desktops, state.desktop, onEvent)
                    else -> Line(
                        state.desktop?.name ?: stringResource(R.string.settings_not_paired),
                        icon = Design.drawable.ic_monitor,
                    )
                }
                val pair = if (state.desktop == null) R.string.settings_pair else R.string.settings_pair_other
                Line(stringResource(pair), Modifier.clickable(onClick = onPair), icon = Design.drawable.ic_qr_code)
                if (state.desktop != null) {
                    Line(
                        if (hasSeveral) stringResource(R.string.settings_forget_named, state.desktop.name)
                        else stringResource(R.string.settings_forget),
                        Modifier.clickable { onEvent(SettingsEvent.ForgetAsked) },
                        icon = Design.drawable.ic_unplug,
                        color = palette.danger,
                    )
                }
            }
            Group(stringResource(R.string.settings_deck)) {
                Choice(stringResource(R.string.settings_haptics), null, state.settings.haptics) {
                    onEvent(SettingsEvent.HapticsChanged(it))
                }
                Choice(
                    stringResource(R.string.settings_screen),
                    stringResource(R.string.settings_screen_hint),
                    state.settings.keepScreenOn,
                ) { onEvent(SettingsEvent.KeepScreenOnChanged(it)) }
                if (state.settings.keepScreenOn) {
                    Line(stringResource(R.string.settings_dim), hint = stringResource(R.string.settings_dim_hint))
                    PillChoice(DimAfter.entries, state.settings.dimAfter, { minutes(it.minutes) }) {
                        onEvent(SettingsEvent.DimAfterChanged(it))
                    }
                }
                if (state.settings.keepScreenOn && state.settings.dimAfter != DimAfter.NEVER) {
                    Choice(
                        stringResource(R.string.settings_touch),
                        stringResource(R.string.settings_touch_hint),
                        state.settings.touchWhileDim,
                    ) { onEvent(SettingsEvent.TouchWhileDimChanged(it)) }
                    Line(stringResource(R.string.settings_clock), hint = stringResource(R.string.settings_clock_hint))
                    PillChoice(ClockAfter.entries, state.settings.clockAfter, { minutes(it.minutes) }) {
                        onEvent(SettingsEvent.ClockAfterChanged(it))
                    }
                    if (state.settings.clockAfter != ClockAfter.NEVER) {
                        val dial = state.settings.clockDial
                        val credit = stringResource(R.string.settings_dial_credit).takeIf { dial == Dial.STATION }
                        Line(stringResource(R.string.settings_dial), hint = credit)
                        PillChoice(listOf(null) + Dial.entries, dial, { nameOf(it) }) {
                            onEvent(SettingsEvent.ClockDialChanged(it))
                        }
                    }
                    Choice(
                        stringResource(R.string.settings_wake),
                        stringResource(R.string.settings_wake_hint),
                        state.settings.wakeOnTurn,
                    ) { onEvent(SettingsEvent.WakeOnTurnChanged(it)) }
                }
                Choice(stringResource(R.string.settings_sound), null, state.settings.countdownSound) {
                    onEvent(SettingsEvent.CountdownSoundChanged(it))
                }
                when (state.readiness) {
                    Readiness.MUTED -> R.string.settings_ring to R.string.settings_ring_hint
                    Readiness.LATE -> R.string.settings_ring_exact to R.string.settings_ring_exact_hint
                    Readiness.READY -> null
                }?.let { (title, hint) ->
                    Line(stringResource(title), Modifier.clickable(onClick = onAskToRing), stringResource(hint)) {
                        Icon(painterResource(Design.drawable.ic_chevron_right), null, Modifier.size(20.dp), palette.muted)
                    }
                }
            }
            Text(
                stringResource(R.string.settings_edit_hint),
                Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                color = palette.muted,
                style = MaterialTheme.typography.bodyMedium,
            )
            Text(
                stringResource(R.string.settings_version, version),
                Modifier.padding(horizontal = 16.dp),
                color = palette.muted,
                style = MaterialTheme.typography.bodySmall,
            )
        }
    }
    if (state.isForgetting) ForgetDialog(state.desktop?.name.orEmpty(), onEvent)
}

@Composable
private fun Group(title: String, content: @Composable ColumnScope.() -> Unit) {
    val palette = LocalPalette.current
    Text(
        title,
        Modifier.padding(start = 16.dp, top = 12.dp).semantics { heading() },
        color = palette.accent,
        style = MaterialTheme.typography.titleSmall,
    )
    Column(Modifier.fillMaxWidth().clip(MaterialTheme.shapes.large).background(palette.surface), content = content)
}

@Composable
private fun Line(
    title: String,
    modifier: Modifier = Modifier,
    hint: String? = null,
    @DrawableRes icon: Int? = null,
    color: Color = LocalPalette.current.text,
    trailing: @Composable () -> Unit = {},
) = Row(
    modifier.fillMaxWidth().heightIn(min = 56.dp).padding(horizontal = 16.dp, vertical = 8.dp),
    Arrangement.spacedBy(14.dp),
    Alignment.CenterVertically,
) {
    if (icon != null) Icon(painterResource(icon), null, Modifier.size(20.dp), color)
    Column(Modifier.weight(1f)) {
        Text(title, color = color, style = MaterialTheme.typography.bodyLarge)
        if (hint != null) {
            Text(hint, color = LocalPalette.current.muted, style = MaterialTheme.typography.bodySmall)
        }
    }
    trailing()
}

@Composable
private fun Choice(title: String, hint: String?, isOn: Boolean, onChange: (Boolean) -> Unit) =
    Line(title, Modifier.toggleable(isOn, role = Role.Switch, onValueChange = onChange), hint) {
        Switch(isOn, onCheckedChange = null)
    }

/** The one that is chosen shows its deck. */
@Composable
private fun DesktopChoice(desktops: List<PairedDesktop>, chosen: PairedDesktop?, onEvent: (SettingsEvent) -> Unit) =
    Column(Modifier.selectableGroup()) {
        desktops.forEach { desktop ->
            val isChosen = desktop.fingerprint == chosen?.fingerprint
            Line(
                desktop.name,
                Modifier.selectable(isChosen, role = Role.RadioButton) {
                    onEvent(SettingsEvent.DesktopChosen(desktop.fingerprint))
                },
                icon = Design.drawable.ic_monitor,
            ) { RadioButton(isChosen, onClick = null) }
        }
    }

@Composable
private fun <T> PillChoice(all: List<T>, chosen: T, nameOf: @Composable (T) -> String, onChange: (T) -> Unit) = FlowRow(
    Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, bottom = 8.dp).selectableGroup(),
    Arrangement.spacedBy(8.dp),
    Arrangement.spacedBy(8.dp),
) {
    val palette = LocalPalette.current
    all.forEach { choice ->
        val isChosen = choice == chosen
        Box(
            Modifier
                .heightIn(min = 48.dp)
                .clip(CircleShape)
                .background(if (isChosen) palette.accent else palette.surfaceHighest)
                .selectable(isChosen, role = Role.RadioButton) { onChange(choice) }
                .padding(horizontal = 18.dp),
            Alignment.Center,
        ) {
            Text(
                nameOf(choice),
                color = if (isChosen) palette.onAccent else palette.text,
                style = MaterialTheme.typography.labelLarge,
                maxLines = 1,
            )
        }
    }
}

@Composable
private fun minutes(count: Int?) =
    if (count == null) stringResource(R.string.settings_dim_never) else stringResource(R.string.settings_dim_minutes, count)

@Composable
private fun nameOf(dial: Dial?) = stringResource(
    when (dial) {
        null -> R.string.settings_dial_digital
        Dial.PLAIN -> R.string.settings_dial_plain
        Dial.STATION -> R.string.settings_dial_station
    },
)

@Composable
private fun ForgetDialog(desktop: String, onEvent: (SettingsEvent) -> Unit) = AlertDialog(
    onDismissRequest = { onEvent(SettingsEvent.ForgetCancelled) },
    confirmButton = {
        TextButton({ onEvent(SettingsEvent.ForgetConfirmed) }) { Text(stringResource(R.string.settings_forget_confirm)) }
    },
    dismissButton = {
        TextButton({ onEvent(SettingsEvent.ForgetCancelled) }) { Text(stringResource(R.string.settings_cancel)) }
    },
    title = { Text(stringResource(R.string.settings_forget_question, desktop)) },
    text = { Text(stringResource(R.string.settings_forget_hint)) },
)
