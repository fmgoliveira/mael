package app.mael.ui.inbox

/** What a swipe slot does. */
enum class SwipeAction(val label: String) {
    Done("Done"),
    Pin("Pin"),
    Snooze("Snooze"),
    Delete("Delete"),
    MarkRead("Mark read"),
    Move("Move to…"),
    Label("Label…"),
    None("Nothing"),
}

/** The four configurable slots (design system `SwipeActions`), with its defaults. */
data class SwipeConfig(
    val rightShort: SwipeAction = SwipeAction.Done,
    val rightLong: SwipeAction = SwipeAction.Pin,
    val leftShort: SwipeAction = SwipeAction.Snooze,
    val leftLong: SwipeAction = SwipeAction.Delete,
)

/** Which slot a finger position selects. */
enum class SwipeSlot { None, RightShort, RightLong, LeftShort, LeftLong }

/** Distance in dp where the short action arms (a finger travel, so a tablet feels like a phone). */
const val SHORT_THRESHOLD_DP = 72f

/** Distance in dp where the long action takes over. */
const val LONG_THRESHOLD_DP = 180f

/** Fraction of the row width that caps both distances on a narrow row (the old behaviour). */
const val SHORT_THRESHOLD_MAX = 0.2f
const val LONG_THRESHOLD_MAX = 0.55f

/**
 * The slot at horizontal [offset] px (positive = finger moved right) on a row [width] px wide at [density]
 * (px per dp). Thresholds are fixed distances in dp, so they do not grow with the screen; on a narrow row
 * they are capped at a fraction of its width so both stay reachable.
 */
fun slotAt(offset: Float, width: Float, density: Float): SwipeSlot {
    if (width <= 0f || density <= 0f) return SwipeSlot.None
    val short = minOf(SHORT_THRESHOLD_DP * density, width * SHORT_THRESHOLD_MAX)
    val long = minOf(LONG_THRESHOLD_DP * density, width * LONG_THRESHOLD_MAX)
    return when {
        offset >= long -> SwipeSlot.RightLong
        offset >= short -> SwipeSlot.RightShort
        offset <= -long -> SwipeSlot.LeftLong
        offset <= -short -> SwipeSlot.LeftShort
        else -> SwipeSlot.None
    }
}

/** The action of a slot; a long slot set to None falls back to the short one on that side. */
fun SwipeConfig.actionFor(slot: SwipeSlot): SwipeAction = when (slot) {
    SwipeSlot.None -> SwipeAction.None
    SwipeSlot.RightShort -> rightShort
    SwipeSlot.RightLong -> rightLong.takeIf { it != SwipeAction.None } ?: rightShort
    SwipeSlot.LeftShort -> leftShort
    SwipeSlot.LeftLong -> leftLong.takeIf { it != SwipeAction.None } ?: leftShort
}
