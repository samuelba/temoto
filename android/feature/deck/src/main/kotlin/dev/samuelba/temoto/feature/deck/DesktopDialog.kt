package dev.samuelba.temoto.feature.deck

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.samuelba.temoto.core.model.PairedDesktop

/** Asks whose deck to show. */
@Composable
internal fun DesktopDialog(desktops: List<PairedDesktop>, shown: String?, onEvent: (DeckEvent) -> Unit) = AlertDialog(
    onDismissRequest = { onEvent(DeckEvent.Dismissed) },
    confirmButton = {
        TextButton({ onEvent(DeckEvent.Dismissed) }) { Text(stringResource(R.string.deck_cancel)) }
    },
    title = { Text(stringResource(R.string.deck_which)) },
    text = {
        Column(Modifier.selectableGroup().verticalScroll(rememberScrollState())) {
            desktops.forEach { desktop ->
                val isShown = desktop.fingerprint == shown
                Row(
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp)
                        .selectable(isShown, role = Role.RadioButton) {
                            onEvent(DeckEvent.DesktopChosen(desktop.fingerprint))
                        },
                    Arrangement.spacedBy(12.dp),
                    Alignment.CenterVertically,
                ) {
                    RadioButton(isShown, onClick = null)
                    Text(
                        desktop.name,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                        style = MaterialTheme.typography.bodyLarge,
                    )
                }
            }
        }
    },
)
