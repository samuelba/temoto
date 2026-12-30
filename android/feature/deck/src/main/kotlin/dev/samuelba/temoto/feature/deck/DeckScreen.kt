package dev.samuelba.temoto.feature.deck

import androidx.annotation.StringRes
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.Orientation as Along
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.PagerState
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CollectionInfo
import androidx.compose.ui.semantics.collectionInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.samuelba.temoto.core.designsystem.AskForNetwork
import dev.samuelba.temoto.core.designsystem.LocalFeel
import dev.samuelba.temoto.core.designsystem.LocalPalette
import dev.samuelba.temoto.core.designsystem.TemotoTheme
import dev.samuelba.temoto.core.designsystem.rememberAskToRing
import dev.samuelba.temoto.core.designsystem.rememberFeel
import dev.samuelba.temoto.core.model.Layout
import dev.samuelba.temoto.core.model.LinkStatus
import dev.samuelba.temoto.core.model.Orientation
import dev.samuelba.temoto.core.model.PageId
import dev.samuelba.temoto.core.model.Placed
import dev.samuelba.temoto.core.model.Refusal
import dev.samuelba.temoto.core.model.Rgb
import dev.samuelba.temoto.core.model.Way
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.launch
import kotlin.time.Duration.Companion.seconds
import dev.samuelba.temoto.core.designsystem.R as Design

private val BAR = 40.dp

/** What the deck asks of the window that it is in. */
data class DeckWindow(
    /** Which way the desktop wants the deck to be held. */
    val orientation: Orientation? = null,
    val keepScreenOn: Boolean = false,
    val isDim: Boolean = false,
)

@Composable
fun DeckRoute(
    onPair: () -> Unit,
    onGetApp: () -> Unit,
    onSettings: () -> Unit,
    onShown: (DeckWindow) -> Unit,
    viewModel: DeckViewModel = hiltViewModel(),
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val feel = rememberFeel(state.settings.haptics)
    var isDim by remember { mutableStateOf(false) }
    val window = DeckWindow(state.layout?.orientation, state.settings.keepScreenOn && state.layout != null, isDim)
    LaunchedEffect(window) { onShown(window) }
    LaunchedEffect(feel) {
        viewModel.effects.collect { effect ->
            when (effect) {
                DeckEffect.Unheard -> feel.refuse()
            }
        }
    }
    // The cable needs no permission, so there is a moment for it to be found first.
    if (state.status == LinkStatus.Connecting) AskForNetwork(after = 4.seconds)
    CompositionLocalProvider(LocalFeel provides feel) {
        DeckScreen(state, viewModel::onEvent, onPair, onGetApp, onSettings, viewModel.turns) { isDim = it }
    }
}

@Composable
internal fun DeckScreen(
    state: DeckUiState,
    onEvent: (DeckEvent) -> Unit,
    onPair: () -> Unit,
    onGetApp: () -> Unit,
    onSettings: () -> Unit,
    turns: Flow<PageId> = emptyFlow(),
    onDimmed: (Boolean) -> Unit = {},
) {
    val layout = state.layout
    if (layout == null || state.status == LinkStatus.NotPaired) {
        LaunchedEffect(Unit) { onDimmed(false) }
        val onDesktops = { onEvent(DeckEvent.DesktopsAsked) }.takeIf { state.desktops.size > 1 }
        TemotoTheme {
            NoDeck(state.status, onPair, onGetApp, onSettings, onDesktops)
            if (state.isChoosingDesktop) DesktopDialog(state.desktops, state.desktop, onEvent)
        }
        return
    }
    TemotoTheme(isLight = layout.isLight, accent = layout.accent?.toColor()) {
        val isNeeded = state.isRinging || state.confirming != null || state.timed != null || state.isAskingToRing ||
            state.isChoosingDesktop
        var wakes by remember { mutableIntStateOf(0) }
        val wakeOnTurn by rememberUpdatedState(state.settings.wakeOnTurn)
        Dimming(state.settings, isNeeded, wakes, onDimmed) {
            key(layout.desktop) {
                Deck(state, layout, turns, { if (wakeOnTurn) wakes++ }, onEvent, onPair, onGetApp, onSettings)
            }
        }
        state.confirming?.let { ConfirmDialog(it, onEvent) }
        state.timed?.let { key(it.control) { TimeDialog(it, onEvent) } }
        // Out here, because the answer comes after the dialog is gone.
        val askToRing = rememberAskToRing()
        if (state.isAskingToRing) RingDialog(askToRing, onEvent)
        if (state.isChoosingDesktop) DesktopDialog(state.desktops, state.desktop, onEvent)
    }
}

internal fun Rgb.toColor() = Color(0xFF000000 or value.toLong())

@Composable
private fun Deck(
    state: DeckUiState,
    layout: Layout,
    turns: Flow<PageId>,
    onTurned: () -> Unit,
    onEvent: (DeckEvent) -> Unit,
    onPair: () -> Unit,
    onGetApp: () -> Unit,
    onSettings: () -> Unit,
) {
    val pager = rememberPagerState(PageLoop.START) { PageLoop.SLOTS }
    val loop = remember(layout.pages) { PageLoop(layout.pages) }
    val currentLoop by rememberUpdatedState(loop)
    val report by rememberUpdatedState(onEvent)
    val scope = rememberCoroutineScope()
    val goTo = { page: PageId ->
        val slot = currentLoop.slotOf(page, from = pager.currentPage)
        if (slot != null) scope.launch { pager.animateScrollToPage(slot) }
        slot != null
    }
    val turn = { pages: Int ->
        scope.launch { pager.animateScrollToPage(pager.targetPage + pages) }
        Unit
    }
    LaunchedEffect(pager) {
        snapshotFlow { currentLoop.pageAt(pager.settledPage)?.id }
            .collect { page -> if (page != null) report(DeckEvent.PageShown(page)) }
    }
    LaunchedEffect(turns) { turns.collect { if (goTo(it)) onTurned() } }
    val onDesktops = { onEvent(DeckEvent.DesktopsAsked) }.takeIf { state.desktops.size > 1 }
    BoxWithConstraints(Modifier.fillMaxSize().background(LocalPalette.current.background).safeDrawingPadding().wandering()) {
        val isWide = maxWidth > maxHeight
        val along = if (isWide) Along.Vertical else Along.Horizontal
        val strip = if (loop.canTurn) Modifier.pageNumber(pager, loop).turnsPages(along, turn) else Modifier
        val content = @Composable { modifier: Modifier ->
            // The pager itself would tell a screen reader of all its slots.
            val counted = modifier.semantics { collectionInfo = CollectionInfo(rowCount = 1, columnCount = loop.pages.size) }
            HorizontalPager(pager, counted, userScrollEnabled = loop.canTurn, key = loop::keyAt) { slot ->
                loop.pageAt(slot)?.let { page ->
                    val onTurn = turn.takeIf { loop.canTurn }
                    DeckPage(page, layout, state, onEvent, { goTo(it) }, onTurn, Modifier.fillMaxSize())
                }
            }
        }
        if (isWide) {
            Row(Modifier.fillMaxSize()) {
                content(Modifier.weight(1f).fillMaxHeight())
                Column(
                    Modifier.width(BAR).fillMaxHeight().padding(vertical = 8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    StatusIcon(state.status, onDesktops)
                    Box(strip.weight(1f).fillMaxWidth(), Alignment.Center) {
                        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) { Dots(pager, loop) }
                    }
                    SettingsButton(onSettings)
                }
            }
        } else {
            Column(Modifier.fillMaxSize()) {
                content(Modifier.weight(1f).fillMaxWidth())
                Row(
                    Modifier.height(BAR).fillMaxWidth().padding(horizontal = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    StatusIcon(state.status, onDesktops)
                    Box(strip.weight(1f).fillMaxHeight(), Alignment.Center) {
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) { Dots(pager, loop) }
                    }
                    SettingsButton(onSettings)
                }
            }
        }
        AnimatedVisibility(
            visible = !state.isConnected,
            modifier = Modifier.align(Alignment.BottomCenter).padding(bottom = 4.dp),
            enter = fadeIn(),
            exit = fadeOut(),
        ) { StatusPill(state.status, onPair, onGetApp) }
        AnimatedVisibility(
            visible = state.isConnected && state.isLocked,
            modifier = Modifier.align(Alignment.BottomCenter).padding(bottom = 4.dp),
            enter = fadeIn(),
            exit = fadeOut(),
        ) { LockedPill() }
    }
}

@Composable
private fun Modifier.pageNumber(pager: PagerState, loop: PageLoop): Modifier {
    val description = stringResource(R.string.deck_page, loop.indexAt(pager.currentPage) + 1, loop.pages.size)
    return semantics(mergeDescendants = true) { contentDescription = description }
}

@Composable
private fun Dots(pager: PagerState, loop: PageLoop) {
    if (!loop.canTurn) return
    val palette = LocalPalette.current
    val current = loop.indexAt(pager.currentPage)
    repeat(loop.pages.size) { index ->
        val color = if (index == current) palette.accent else palette.muted.copy(alpha = 0.4f)
        Box(Modifier.size(7.dp).background(color, CircleShape))
    }
}

/** With several computers it switches between them. */
@Composable
private fun StatusIcon(status: LinkStatus, onDesktops: (() -> Unit)?) {
    val (icon, text) = when ((status as? LinkStatus.Connected)?.way) {
        Way.USB -> Design.drawable.ic_usb to R.string.deck_over_usb
        Way.NETWORK -> Design.drawable.ic_wifi to R.string.deck_over_network
        null -> Design.drawable.ic_unplug to R.string.deck_not_connected
    }
    val content = @Composable {
        Icon(painterResource(icon), stringResource(text), Modifier.size(16.dp), LocalPalette.current.muted)
    }
    if (onDesktops == null) {
        Box(Modifier.size(BAR), Alignment.Center) { content() }
    } else {
        val switch = stringResource(R.string.deck_switch)
        IconButton(onDesktops, Modifier.size(BAR).semantics { onClick(switch, null) }, content = content)
    }
}

@Composable
private fun SettingsButton(onClick: () -> Unit) {
    IconButton(onClick, Modifier.size(BAR)) {
        val label = stringResource(R.string.deck_settings)
        Icon(painterResource(Design.drawable.ic_settings), label, Modifier.size(18.dp), LocalPalette.current.muted)
    }
}

@Composable
private fun Pill(content: @Composable RowScope.() -> Unit) = Row(
    Modifier.background(LocalPalette.current.surfaceHighest, CircleShape).padding(horizontal = 16.dp, vertical = 8.dp),
    horizontalArrangement = Arrangement.spacedBy(10.dp),
    verticalAlignment = Alignment.CenterVertically,
    content = content,
)

@Composable
private fun RowScope.PillText(@StringRes text: Int) = Text(
    stringResource(text),
    Modifier.weight(1f, fill = false),
    color = LocalPalette.current.text,
    style = MaterialTheme.typography.labelLarge,
)

@Composable
private fun LockedPill() = Pill {
    Icon(painterResource(Design.drawable.ic_lock), null, Modifier.size(14.dp), LocalPalette.current.accent)
    PillText(R.string.deck_locked)
}

@Composable
private fun StatusPill(status: LinkStatus, onPair: () -> Unit, onGetApp: () -> Unit) {
    val palette = LocalPalette.current
    Pill {
        if (status == LinkStatus.Connecting) {
            CircularProgressIndicator(Modifier.size(14.dp), palette.accent, strokeWidth = 2.dp)
        }
        PillText(status.title())
        if (status.isUnknown()) TextButton(onPair) { Text(stringResource(R.string.deck_pair_again)) }
        if (status.isOtherVersion()) TextButton(onGetApp) { Text(stringResource(R.string.deck_get_app)) }
    }
}

@Composable
private fun NoDeck(
    status: LinkStatus,
    onPair: () -> Unit,
    onGetApp: () -> Unit,
    onSettings: () -> Unit,
    onDesktops: (() -> Unit)?,
) {
    val palette = LocalPalette.current
    val isNotPaired = status == LinkStatus.NotPaired
    Box(Modifier.fillMaxSize().background(palette.background).safeDrawingPadding()) {
        Column(
            Modifier.align(Alignment.Center).padding(32.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            if (status is LinkStatus.Connecting || status is LinkStatus.Connected) {
                CircularProgressIndicator(Modifier.size(32.dp), palette.accent, strokeWidth = 3.dp)
            } else {
                Icon(painterResource(Design.drawable.ic_monitor), null, Modifier.size(40.dp), palette.accent)
            }
            Text(
                stringResource(if (isNotPaired) R.string.deck_not_paired else status.title()),
                color = palette.text,
                style = MaterialTheme.typography.titleLarge,
                textAlign = TextAlign.Center,
            )
            val hint = when (status) {
                LinkStatus.NotPaired -> R.string.deck_not_paired_hint
                is LinkStatus.Refused -> null
                else -> R.string.deck_searching_hint
            }
            if (hint != null) {
                Text(
                    stringResource(hint),
                    color = palette.muted,
                    style = MaterialTheme.typography.bodyMedium,
                    textAlign = TextAlign.Center,
                )
            }
            if (isNotPaired || status.isUnknown()) {
                Button(onPair, Modifier.padding(top = 8.dp)) {
                    Text(stringResource(if (isNotPaired) R.string.deck_pair else R.string.deck_pair_again))
                }
            }
            if (status.isOtherVersion()) {
                Button(onGetApp, Modifier.padding(top = 8.dp)) { Text(stringResource(R.string.deck_get_app)) }
            }
            if (onDesktops != null) TextButton(onDesktops) { Text(stringResource(R.string.deck_switch)) }
        }
        Box(Modifier.align(Alignment.BottomEnd).padding(8.dp)) { SettingsButton(onSettings) }
    }
}

private fun LinkStatus.isOtherVersion() = this == LinkStatus.Refused(Refusal.VERSION)

private fun LinkStatus.isUnknown() =
    this is LinkStatus.Refused && reason !in setOf(
        Refusal.VERSION,
        Refusal.BUSY,
    )

private fun LinkStatus.title(): Int = when (this) {
    is LinkStatus.Refused -> when (reason) {
        Refusal.VERSION -> R.string.deck_refused_version
        Refusal.BUSY -> R.string.deck_refused_busy
        else -> R.string.deck_refused_unknown
    }
    else -> R.string.deck_searching
}

@Composable
private fun ConfirmDialog(button: Placed, onEvent: (DeckEvent) -> Unit) {
    val label = button.face.label
    AlertDialog(
        onDismissRequest = { onEvent(DeckEvent.Dismissed) },
        confirmButton = {
            TextButton({ onEvent(DeckEvent.Confirmed) }) { Text(stringResource(R.string.deck_run)) }
        },
        dismissButton = {
            TextButton({ onEvent(DeckEvent.Dismissed) }) { Text(stringResource(R.string.deck_cancel)) }
        },
        title = {
            Text(if (label == null) stringResource(R.string.deck_confirm) else stringResource(R.string.deck_confirm_named, label))
        },
    )
}

@Composable
private fun RingDialog(ask: () -> Unit, onEvent: (DeckEvent) -> Unit) {
    val answer = { onEvent(DeckEvent.AskedToRing) }
    AlertDialog(
        onDismissRequest = answer,
        confirmButton = {
            TextButton({
                ask()
                answer()
            }) { Text(stringResource(R.string.deck_ring_allow)) }
        },
        dismissButton = { TextButton(answer) { Text(stringResource(R.string.deck_ring_not_now)) } },
        title = { Text(stringResource(R.string.deck_ring)) },
        text = { Text(stringResource(R.string.deck_ring_hint)) },
    )
}
