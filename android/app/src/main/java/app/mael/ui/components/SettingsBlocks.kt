package app.mael.ui.components

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.ui.unit.dp
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import app.mael.ui.theme.MaelSpacing
import app.mael.ui.theme.MaelTheme

/** Settings page title and hint (web `.s-title` + `.s-hint`). */
@Composable
fun PageTitle(title: String, modifier: Modifier = Modifier, hint: String? = null) {
    Column(modifier.padding(bottom = MaelSpacing.space2)) {
        Text(title, style = MaelTheme.type.pageTitle, color = MaelTheme.colors.ink)
        if (hint != null) {
            Text(hint, style = MaelTheme.type.body, color = MaelTheme.colors.inkMuted, modifier = Modifier.padding(top = MaelSpacing.space1))
        }
    }
}

/** Small uppercase label above a card (web `.s-label`). */
@Composable
fun SectionLabel(text: String, modifier: Modifier = Modifier) {
    Text(
        text.uppercase(),
        style = MaelTheme.type.sectionLabel,
        color = MaelTheme.colors.inkSubtle,
        modifier = modifier.padding(start = MaelSpacing.space1, top = MaelSpacing.space6, bottom = MaelSpacing.space2),
    )
}

/** A card of rows (web `.s-card`): soft fill, hairline ring, rows separated by `line`. */
@Composable
fun SettingsCard(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    Column(modifier.fillMaxWidth().softCard(MaelTheme.colors), content = content)
}

/**
 * One row of a settings card (web `.s-row`): name (550) and hint on the left, the control on the right.
 * Draws the `line` above itself unless it is the [first] row. [stacked] puts a wide control under the text.
 */
@Composable
fun SettingsRow(
    name: String,
    modifier: Modifier = Modifier,
    hint: String? = null,
    first: Boolean = false,
    stacked: Boolean = false,
    onClick: (() -> Unit)? = null,
    lead: (@Composable () -> Unit)? = null,
    control: (@Composable RowScope.() -> Unit)? = null,
) {
    Column(modifier.fillMaxWidth()) {
        if (!first) Hairline(Modifier.fillMaxWidth().height(1.dp))
        val text: @Composable (Modifier) -> Unit = { m ->
            Column(m) {
                Text(name, style = MaelTheme.type.body.copy(fontWeight = FontWeight(550)), color = MaelTheme.colors.ink)
                if (hint != null) {
                    Text(hint, style = MaelTheme.type.label.copy(fontWeight = FontWeight.Normal), color = MaelTheme.colors.inkSubtle, modifier = Modifier.padding(top = 2.dp))
                }
            }
        }
        val click = if (onClick != null) Modifier.clickable(role = Role.Button, onClick = onClick) else Modifier
        if (stacked) {
            Column(
                click.fillMaxWidth().padding(horizontal = MaelSpacing.space4, vertical = MaelSpacing.space3),
                verticalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
            ) {
                text(Modifier)
                if (control != null) Row(verticalAlignment = Alignment.CenterVertically, content = control)
            }
        } else {
            Row(
                click.fillMaxWidth().defaultMinSize(minHeight = TouchTarget + MaelSpacing.space2).padding(start = MaelSpacing.space4, end = MaelSpacing.space2, top = MaelSpacing.space2, bottom = MaelSpacing.space2),
                horizontalArrangement = Arrangement.spacedBy(MaelSpacing.space3),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                lead?.invoke()
                text(Modifier.weight(1f))
                if (control != null) control()
            }
        }
    }
}
