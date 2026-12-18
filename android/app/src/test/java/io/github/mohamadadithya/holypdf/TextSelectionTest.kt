package io.github.mohamadadithya.holypdf

import io.github.mohamadadithya.holypdf.core.Rect
import io.github.mohamadadithya.holypdf.core.TextChar
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class TextSelectionTest {
    // Every character is 10 points wide and 12 high; the second line sits 14 points below the first.
    private val chars = line("one two", top = 100f) + TextChar("\n", null) + line("three", top = 86f)

    private fun line(text: String, top: Float) = text.mapIndexed { index, char ->
        TextChar(char.toString(), Rect(left = index * 10f, top = top, right = index * 10f + 10f, bottom = top - 12f))
    }

    @Test
    fun findsTheNearestVisibleCharacter() {
        assertEquals(4, chars.nearestTo(45f, 95f))
        // Past the end of the second line, the point stays on that line.
        assertEquals(12, chars.nearestTo(60f, 80f))
        // The space is never picked.
        assertEquals(2, chars.nearestTo(31f, 95f))
        assertNull(chars.nearestTo(200f, 95f, reach = 20f))
    }

    @Test
    fun wordStopsAtSpacesAndLineEnds() {
        assertEquals(0..2, chars.wordAt(1))
        assertEquals(4..6, chars.wordAt(6))
        assertEquals(8..12, chars.wordAt(8))
        assertEquals(0..12, (chars + TextChar("\n", null)).visibleRange())
    }

    @Test
    fun selectionHasItsTextAndOneBoxPerLine() {
        val selection = TextSelection(page = 0, chars = chars, range = 4..12)
        assertEquals("two\nthree", selection.text)
        assertEquals(listOf(Rect(40f, 100f, 70f, 88f), Rect(0f, 86f, 50f, 74f)), selection.lineBoxes())
    }
}
