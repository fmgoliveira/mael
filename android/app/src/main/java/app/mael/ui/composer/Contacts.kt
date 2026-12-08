package app.mael.ui.composer

import app.mael.data.proto.Address
import app.mael.data.proto.ThreadSummary

// Port of web/src/lib/compose/contacts.ts: an address book from the synced threads, no extra network call.

data class Contact(val name: String?, val email: String, val count: Int, val last: Long) {
    val address: Address get() = Address(name, email)
}

/** Everyone in the synced threads except you, with how often and how lately they appear. */
fun buildContacts(threads: List<ThreadSummary>, own: Set<String>): List<Contact> {
    val map = LinkedHashMap<String, Contact>()
    for (t in threads) {
        for (p in t.participants) {
            val k = p.email.lowercase()
            if (k.isEmpty() || k in own) continue
            val c = map[k]
            map[k] = if (c == null) {
                Contact(p.name, p.email, 1, t.lastDate)
            } else {
                c.copy(count = c.count + 1, last = maxOf(c.last, t.lastDate), name = c.name ?: p.name)
            }
        }
    }
    return map.values.toList()
}

/** Top matches for [query] (name or address), recent and frequent first. */
fun suggest(contacts: List<Contact>, query: String, exclude: Set<String>, limit: Int = 6): List<Contact> {
    val q = query.trim().lowercase()
    if (q.isEmpty()) return emptyList()
    return contacts.mapNotNull { c ->
        if (c.email.lowercase() in exclude) return@mapNotNull null
        val name = c.name.orEmpty().lowercase()
        val email = c.email.lowercase()
        val s = when {
            name.startsWith(q) || email.startsWith(q) -> 100
            name.split(Regex("""\s+""")).any { it.startsWith(q) } -> 80
            email.contains(q) || name.contains(q) -> 40
            else -> return@mapNotNull null
        }
        // Same weighting as the web (its dates are seconds; ours are milliseconds).
        (s + minOf(c.count, 20) + (c.last / 1000) / 1e10) to c
    }.sortedByDescending { it.first }.take(limit).map { it.second }
}

/** What is being typed in a recipient field: the text after the last separator. */
fun typedToken(text: String): String = text.substringAfterLast(',').substringAfterLast(';').trimStart()

/** The field text with the typed part replaced by [a], ready for the next address. */
fun completeToken(text: String, a: Address): String {
    val cut = maxOf(text.lastIndexOf(','), text.lastIndexOf(';'))
    val head = if (cut < 0) "" else text.substring(0, cut + 1) + " "
    // A name with a separator in it would split the address apart; use the bare address then.
    val name = a.name?.takeIf { it.isNotBlank() && !it.contains(',') && !it.contains(';') }
    return head + (if (name != null) "$name <${a.email}>" else a.email) + ", "
}
