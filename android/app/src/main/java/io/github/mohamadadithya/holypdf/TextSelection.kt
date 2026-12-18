package io.github.mohamadadithya.holypdf

import io.github.mohamadadithya.holypdf.core.Rect
import io.github.mohamadadithya.holypdf.core.TextChar
import kotlin.math.hypot

// Lines sit closer together than columns, so leaving the line counts for more than moving along it.
private const val OFF_LINE_WEIGHT = 8f

/** Selected text on one page. `range` indexes `chars`, and both its ends are visible characters. */
data class TextSelection(val page: Int, val chars: List<TextChar>, val range: IntRange) {
    val text: String get() = range.joinToString("") { chars[it].text }

    /** One box per selected line, in page points. */
    fun lineBoxes(): List<Rect> {
        val boxes = mutableListOf<Rect>()
        for (index in range) {
            val bounds = chars[index].bounds ?: continue
            val last = boxes.lastOrNull()
            val middle = (bounds.top + bounds.bottom) / 2
            if (last == null || middle !in last.bottom..last.top) {
                boxes += bounds
                continue
            }
            boxes[boxes.lastIndex] = Rect(
                left = minOf(last.left, bounds.left),
                top = maxOf(last.top, bounds.top),
                right = maxOf(last.right, bounds.right),
                bottom = minOf(last.bottom, bounds.bottom),
            )
        }
        return boxes
    }
}

private val TextChar.isVisible get() = bounds != null && text.isNotBlank()

/** From the first visible character to the last. */
fun List<TextChar>.visibleRange(): IntRange = indexOfFirst { it.isVisible }..indexOfLast { it.isVisible }

/** Index of the visible character closest to a point on the page, if one is within `reach` points. */
fun List<TextChar>.nearestTo(x: Float, y: Float, reach: Float = Float.MAX_VALUE): Int? {
    var nearest: Int? = null
    var nearestDistance = Float.MAX_VALUE
    forEachIndexed { index, char ->
        val bounds = char.bounds
        if (bounds == null || !char.isVisible) return@forEachIndexed
        val alongLine = maxOf(bounds.left - x, x - bounds.right, 0f)
        val offLine = maxOf(bounds.bottom - y, y - bounds.top, 0f)
        val distance = hypot(alongLine, offLine * OFF_LINE_WEIGHT)
        if (distance < nearestDistance && hypot(alongLine, offLine) <= reach) {
            nearest = index
            nearestDistance = distance
        }
    }
    return nearest
}

/** The run of visible characters around `index`. */
fun List<TextChar>.wordAt(index: Int): IntRange {
    var start = index
    while (start > 0 && this[start - 1].isVisible) start--
    var end = index
    while (end < lastIndex && this[end + 1].isVisible) end++
    return start..end
}
