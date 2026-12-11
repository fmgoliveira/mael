package app.mael.ui.thread

import android.annotation.SuppressLint
import android.content.Context
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.ViewConfiguration
import android.view.ViewTreeObserver
import android.widget.FrameLayout
import app.mael.data.reader.fitFor
import kotlin.math.abs

/**
 * Holds a reader WebView inside the conversation's list.
 *
 * Size: the frame is as tall as the whole message, but the WebView inside is never taller than the window.
 * It is kept over the part of the message on screen and scrolled to match, so the list moves a window-sized
 * view instead of one as tall as a long newsletter (whose drawing cost grew with its height and made scrolling
 * lag). The page is laid out once at the WebView's size; only its position and scroll change while scrolling.
 *
 * Touch: a WebView asks its parents not to intercept touches
 * as soon as it could pan (wide mail), which would leave the list unable to scroll from a drag that starts on
 * a body. This frame passes that request on only once the drag is clearly sideways, so vertical drags always
 * scroll the conversation and sideways ones still pan wide mail; taps and long presses are untouched.
 */
@SuppressLint("ViewConstructor")
class ReaderTouchFrame(context: Context) : FrameLayout(context) {
    private val web: PinnedWebView? get() = getChildAt(0) as? PinnedWebView
    private val spot = IntArray(2)

    /** Height of the whole message, measured from the page. */
    var full = 0
        private set

    /**
     * Told the message's height whenever it changes. Compose sizes the card from it: a page that grows after
     * the first layout (late styles, images keeping their space) does not reliably reach Compose otherwise,
     * and a card stuck at its first height leaves the conversation nothing to scroll.
     */
    var onFull: ((Int) -> Unit)? = null

    /**
     * Told the zoom that would fit the page to the screen when it is wider than the view (fixed-width mail), at
     * most once per loaded document: the reader then reloads the message shrunk. Re-armed by [rearmFit].
     */
    var onTooWide: ((Float) -> Unit)? = null
    private var fitAsked = false

    /** A new document was loaded: look at its width again. */
    fun rearmFit() {
        fitAsked = false
    }

    /**
     * Pinch zoom: the zoom the person has applied on top of the fit (1 = none), kept in range by the reader.
     * While the fingers are down the page is scaled as a picture around the pinch point; on release
     * [onPinch] gets the new total and the reader reloads the message at that zoom (JavaScript stays off, so
     * the page cannot zoom itself).
     */
    var pinch = 1f

    /** Off for the person's own signature preview, which is not zoomed. */
    var zoomable = true
    var onPinch: ((Float) -> Unit)? = null
    private var live = 1f
    private val scaler = ScaleGestureDetector(context, object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
        override fun onScaleBegin(detector: ScaleGestureDetector): Boolean {
            live = 1f
            parent?.requestDisallowInterceptTouchEvent(true)
            return true
        }

        override fun onScale(detector: ScaleGestureDetector): Boolean {
            val child = web ?: return false
            live = (live * detector.scaleFactor).coerceIn(MIN_PINCH / pinch, MAX_PINCH / pinch)
            child.pivotX = detector.focusX - child.left
            child.pivotY = detector.focusY - child.top
            child.scaleX = live
            child.scaleY = live
            return true
        }

        override fun onScaleEnd(detector: ScaleGestureDetector) {
            val child = web
            child?.scaleX = 1f
            child?.scaleY = 1f
            val total = (pinch * live).coerceIn(MIN_PINCH, MAX_PINCH)
            live = 1f
            // Snap back to the fit when the fingers end close to it.
            if (abs(total - pinch) > 0.02f) onPinch?.invoke(if (total < 1.08f) 1f else total)
        }
    }).apply { isQuickScaleEnabled = false }

    /** The page height (CSS px) the last measure saw; a change means the message must be measured again. */
    private var measuredContent = -1

    /** Height the WebView is laid out at: the message's, at most the window's. */
    private var window = 0

    private val follow = ViewTreeObserver.OnPreDrawListener {
        place()
        true
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        viewTreeObserver.addOnPreDrawListener(follow)
    }

    override fun onDetachedFromWindow() {
        viewTreeObserver.removeOnPreDrawListener(follow)
        super.onDetachedFromWindow()
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val child = web ?: return super.onMeasure(widthMeasureSpec, heightMeasureSpec)
        val width = MeasureSpec.getSize(widthMeasureSpec)
        // Unbounded, the WebView measures to its page's height.
        child.measure(MeasureSpec.makeMeasureSpec(width, MeasureSpec.EXACTLY), MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED))
        measuredContent = child.contentHeight
        if (child.measuredHeight != full) {
            full = child.measuredHeight
            onFull?.invoke(full)
        }
        val screen = rootView?.height?.takeIf { it > 0 } ?: resources.displayMetrics.heightPixels
        window = minOf(full, screen)
        setMeasuredDimension(width, resolveSize(full, heightMeasureSpec))
    }

    override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
        val child = web ?: return super.onLayout(changed, left, top, right, bottom)
        child.layout(0, 0, right - left, window)
        place()
    }

    /** Puts the WebView over the visible part of the message and scrolls the page to match. */
    private fun place() {
        val child = web ?: return
        if (child.contentHeight != measuredContent) requestLayout()
        if (window <= 0 || child.height != window) return
        if (!fitAsked) {
            val zoom = fitFor(child.pageWidth(), child.width)
            if (zoom < 1f) {
                fitAsked = true
                onTooWide?.invoke(zoom)
            }
        }
        getLocationInWindow(spot)
        val top = (-spot[1]).coerceIn(0, (full - window).coerceAtLeast(0))
        if (child.top != top) child.offsetTopAndBottom(top - child.top)
        child.pinnedY = top
    }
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
        if (zoomable) {
            scaler.onTouchEvent(ev)
            if (ev.pointerCount > 1) parent?.requestDisallowInterceptTouchEvent(true)
        }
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

/** Pinch zoom range, relative to the fit-to-width zoom. */
const val MIN_PINCH = 1f
const val MAX_PINCH = 4f
