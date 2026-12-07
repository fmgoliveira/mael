package app.mael.ui.thread

import android.annotation.SuppressLint
import android.content.Context
import android.view.MotionEvent
import android.view.ViewConfiguration
import android.widget.FrameLayout
import kotlin.math.abs

/**
 * Holds a reader WebView inside the conversation's list. A WebView asks its parents not to intercept touches
 * as soon as it could pan (wide mail), which would leave the list unable to scroll from a drag that starts on
 * a body. This frame passes that request on only once the drag is clearly sideways, so vertical drags always
 * scroll the conversation and sideways ones still pan wide mail; taps and long presses are untouched.
 */
@SuppressLint("ViewConstructor")
class ReaderTouchFrame(context: Context) : FrameLayout(context) {
    private val slop = ViewConfiguration.get(context).scaledTouchSlop
    private var downX = 0f
    private var downY = 0f
    private var childWants = false
    private var passed = false

    override fun requestDisallowInterceptTouchEvent(disallowIntercept: Boolean) {
        childWants = disallowIntercept
        if (!disallowIntercept && passed) {
            passed = false
            parent?.requestDisallowInterceptTouchEvent(false)
        }
    }

    override fun dispatchTouchEvent(ev: MotionEvent): Boolean {
        when (ev.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                downX = ev.x
                downY = ev.y
                childWants = false
                passed = false
            }
            MotionEvent.ACTION_MOVE -> if (childWants && !passed) {
                val dx = abs(ev.x - downX)
                val dy = abs(ev.y - downY)
                if (dx > slop && dx > dy) {
                    passed = true
                    parent?.requestDisallowInterceptTouchEvent(true)
                }
            }
        }
        return super.dispatchTouchEvent(ev)
    }
}
