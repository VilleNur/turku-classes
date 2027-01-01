package fi.todayclasses

import org.junit.Assert.assertEquals
import org.junit.Test

class HiddenTest {
    private fun entry(course: Boolean, sessions: Int = 1, allDay: Boolean = false, room: String = "R1") =
        HiddenEntry("A", course, listOf("1"), sessions, 0, "2027-01-15", "Friday", "10:15", "12:00", allDay, room)

    @Test
    fun saysWhatIsHidden() {
        assertEquals("Whole course · 1 class to come, on Friday 15.1.2027", entry(true).text(2026))
        assertEquals("Whole course · 3 classes to come, next on Friday 15.1.", entry(true, 3).text(2027))
        assertEquals("Friday 15.1. · 10:15–12:00 · R1", entry(false).text(2027))
        assertEquals("Friday 15.1.2027 · All day", entry(false, allDay = true, room = "").text(2026))
    }
}
