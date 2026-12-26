package app.mael.ui.thread

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import app.mael.data.proto.MessageWarning
import app.mael.data.proto.WarningKind
import app.mael.ui.components.Banner
import app.mael.ui.components.BannerTone
import app.mael.ui.components.Button
import app.mael.ui.components.ButtonSize
import app.mael.ui.components.ButtonVariant
import app.mael.ui.components.MaelIcons

/** Plain-words reason for one phishing hint; same wording as the web client. */
fun warningText(w: MessageWarning): String {
    val d = w.detail.orEmpty()
    return when (w.kind) {
        WarningKind.AuthFailed -> "The sender checks (${d.ifEmpty { "SPF, DKIM or DMARC" }}) failed, so this message may not come from who it says."
        WarningKind.ReplyToMismatch -> "Replies would go to ${d.ifEmpty { "another domain" }}, not to the sender’s own domain."
        WarningKind.LookalikeDomain -> "The sender’s domain looks like ${d.ifEmpty { "one you write to" }}, which you have written to."
        WarningKind.DisplayNameSpoof -> "The sender’s name shows ${d.ifEmpty { "another address" }}, which is not the address it was sent from."
    }
}

/** Warning above a suspicious message, with "Trust this sender" and "Dismiss". */
@Composable
internal fun PhishingBanner(messageId: String, warnings: List<MessageWarning>?, canTrust: Boolean, onTrust: () -> Unit) {
    var dismissed by rememberSaveable(messageId) { mutableStateOf(false) }
    if (warnings.isNullOrEmpty() || dismissed) return
    Banner(
        "This message looks suspicious\n" + warnings.joinToString("\n") { "• " + warningText(it) },
        icon = MaelIcons.Alert,
        tone = BannerTone.Danger,
    ) {
        if (canTrust) Button("Trust this sender", onClick = onTrust, size = ButtonSize.Sm)
        Button("Dismiss", onClick = { dismissed = true }, variant = ButtonVariant.Ghost, size = ButtonSize.Sm)
    }
}
