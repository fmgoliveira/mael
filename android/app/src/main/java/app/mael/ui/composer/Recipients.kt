package app.mael.ui.composer

import app.mael.data.proto.Address
import app.mael.data.proto.Identity
import app.mael.data.proto.Message

/** Port of web/src/lib/compose/recipients.ts (same rules, same tests). */
enum class ReplyKind(val wire: String) {
    Reply("reply"),
    ReplyAll("reply_all"),
    Forward("forward"),
    ;

    companion object {
        fun from(mode: String): ReplyKind? = entries.firstOrNull { it.wire == mode }
    }
}

private fun Address.key() = email.lowercase()

/** De-duplicates by address (first wins), dropping addresses in [exclude]. */
fun uniqueAddresses(list: List<Address>, exclude: Set<String> = emptySet()): List<Address> {
    val seen = HashSet(exclude)
    return list.filter { a -> a.key().isNotEmpty() && seen.add(a.key()) }
}

/** Who a reply goes to. Replying to your own message answers the people you wrote to. */
fun replyRecipients(m: Message, kind: ReplyKind, own: Set<String>): Pair<List<Address>, List<Address>> {
    require(kind != ReplyKind.Forward)
    val h = m.headers
    val fromMe = h.from.any { it.key() in own }
    val primary = if (fromMe) h.to else h.replyTo.ifEmpty { h.from }
    if (kind == ReplyKind.Reply) return uniqueAddresses(primary) to emptyList()
    val to = uniqueAddresses(primary + if (fromMe) emptyList() else h.to, own)
    val cc = uniqueAddresses(h.cc, own + to.map { it.key() })
    return (if (fromMe) uniqueAddresses(primary) else to) to cc
}

/** The identity a reply is sent from: the one the message was addressed to, else the account's default. */
fun pickIdentity(identities: List<Identity>, m: Message?, accountId: String?): Identity? {
    val mine = identities.filter { accountId == null || it.accountId == accountId }
    if (m != null) {
        val addressed = (m.headers.to + m.headers.cc).map { it.key() }.toSet()
        mine.firstOrNull { it.email.lowercase() in addressed }?.let { return it }
    }
    return mine.firstOrNull { it.isDefault } ?: mine.firstOrNull()
        ?: identities.firstOrNull { it.isDefault } ?: identities.firstOrNull()
}

private val PREFIXES = Regex("^\\s*((re|fwd?|aw|wg)\\s*:\\s*)+", RegexOption.IGNORE_CASE)

/** "Re: X" / "Fwd: X" without stacking prefixes. */
fun prefixedSubject(subject: String, kind: ReplyKind): String =
    "${if (kind == ReplyKind.Forward) "Fwd" else "Re"}: ${subject.replace(PREFIXES, "").trim()}"

private val SEPARATORS = Regex("[,;\\n]+")
private val ANGLE = Regex("^(?:\"?([^\"<]*?)\"?\\s*)?<([^<>\\s]+@[^<>\\s]+)>$")
private val BARE = Regex("^()([^<>\\s]+@[^<>\\s]+)$")

/**
 * Addresses typed or pasted into a recipient field (same rules as web `contacts.ts` `parseAddresses`):
 * separated by commas, semicolons or new lines, each `ada@x.com` or `Ada <ada@x.com>`. Also returns the
 * parts that are not an address, so the composer can point at them instead of dropping them silently.
 */
fun parseAddresses(input: String): Pair<List<Address>, List<String>> {
    val good = mutableListOf<Address>()
    val bad = mutableListOf<String>()
    for (part in input.split(SEPARATORS)) {
        val s = part.trim()
        if (s.isEmpty()) continue
        val m = ANGLE.find(s) ?: BARE.find(s)
        if (m == null) {
            bad += s
            continue
        }
        good += Address(m.groupValues[1].trim().ifEmpty { null }, m.groupValues[2])
    }
    return good to bad
}

/** The field text for a list of addresses (the inverse of [parseAddresses]). */
fun formatAddresses(list: List<Address>): String =
    list.joinToString(", ") { a -> a.name?.takeIf { it.isNotBlank() }?.let { "$it <${a.email}>" } ?: a.email }
