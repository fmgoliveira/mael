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

/** Fraction of the row width where the short action arms. */
const val SHORT_THRESHOLD = 0.2f

/** Fraction of the row width where the long action takes over. */
const val LONG_THRESHOLD = 0.55f

/** The slot at horizontal [offset] (positive = finger moved right) on a row [width] wide. */
fun slotAt(offset: Float, width: Float): SwipeSlot {
    if (width <= 0f) return SwipeSlot.None
    val f = offset / width
    return when {
        f >= LONG_THRESHOLD -> SwipeSlot.RightLong
        f >= SHORT_THRESHOLD -> SwipeSlot.RightShort
        f <= -LONG_THRESHOLD -> SwipeSlot.LeftLong
        f <= -SHORT_THRESHOLD -> SwipeSlot.LeftShort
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
