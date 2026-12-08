package app.mael.ui.format

// Port of web/src/lib/fuzzy.ts: subsequence matching for pickers.

private val WordBreak = Regex("""[\s\-_/.:]""")

/**
 * Score of [query] against [text] (higher is better), or null when it does not match. Rewards matches at
 * word starts, consecutive runs and early positions; case-insensitive.
 */
fun fuzzyScore(query: String, text: String): Double? {
    val q = query.trim().lowercase()
    if (q.isEmpty()) return 0.0
    val t = text.lowercase()
    var score = 0.0
    var ti = 0
    var run = 0
    for (qi in q.indices) {
        val found = t.indexOf(q[qi], ti)
        if (found < 0) return null
        val atStart = found == 0 || WordBreak.matches(t[found - 1].toString())
        run = if (found == ti && qi > 0) run + 1 else 0
        score += 1 + (if (atStart) 6 else 0) + run * 3 - minOf(found - ti, 8) * 0.3
        ti = found + 1
    }
    // Prefer shorter texts and exact prefixes.
    if (t.startsWith(q)) score += 10
    return score - t.length * 0.05
}

/** Filters and ranks [items] by [query]; keeps the original order for an empty query. */
fun <T> fuzzyFilter(query: String, items: List<T>, text: (T) -> String): List<T> {
    if (query.isBlank()) return items
    return items.mapIndexedNotNull { i, item -> fuzzyScore(query, text(item))?.let { Triple(it, i, item) } }
        .sortedWith(compareByDescending<Triple<Double, Int, T>> { it.first }.thenBy { it.second })
        .map { it.third }
}
