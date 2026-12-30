package fi.todayclasses

import org.junit.Assert.assertEquals
import org.junit.Test

class WeekTest {
    private fun slot(from: Int, to: Int, allDay: Boolean = false) =
        Slot(Item("$from-$to", "", "", "", from * 60L, to * 60L, "", "", allDay, false, false, true, emptyList(), emptyList()), from, to)
    private fun day(weekend: Boolean, vararg slots: Slot) = WeekDay("2027-01-16", "Saturday", "Saturday", 3, weekend, slots.toList())

    @Test
    fun aWeekendDayWithAClassIsAlwaysShown() {
        val days = listOf(day(false), day(true), day(true, slot(600, 700)))
        fun lines(weekend: String) = Week.shown(days, weekend).map { it.second }
        assertEquals(listOf(false, true, false), lines(Week.LINE))
        assertEquals(listOf(false, false, false), lines(Week.SHOW))
        assertEquals(listOf(false, false), lines(Week.HIDE))
    }

    @Test
    fun hoursAreWholeAndAtLeastFour() {
        fun hours(vararg slots: Slot) = Week.hours(listOf(day(false, *slots)))
        assertEquals(8..16, hours())
        assertEquals(8..16, hours(slot(0, 1440, allDay = true)))
        assertEquals(10..14, hours(slot(615, 720)))
        assertEquals(10..18, hours(slot(615, 720), slot(960, 1025)))
        assertEquals(20..24, hours(slot(1350, 1440)))
        assertEquals(0..24, hours(slot(0, 1440)))
    }

    @Test
    fun classesAtTheSameTimeGoSideBySide() {
        fun lanes(vararg slots: Slot) = Week.lanes(slots.toList()).map { (s, lane, of) -> "${s.item.title} $lane/$of" }
        assertEquals(listOf("600-700 0/1", "700-800 0/1"), lanes(slot(700, 800), slot(600, 700)))
        // The third takes the lane that is free again; the last is on its own.
        assertEquals(listOf("600-720 0/2", "600-660 1/2", "660-780 1/2", "780-800 0/1"), lanes(slot(600, 660), slot(600, 720), slot(660, 780), slot(780, 800)))
        // A class without a length still takes some room.
        assertEquals(listOf("600-600 0/2", "605-700 1/2"), lanes(slot(600, 600), slot(605, 700)))
        assertEquals(emptyList<String>(), lanes(slot(0, 1440, allDay = true)))
    }

    @Test
    fun datesAreShort() {
        assertEquals("Saturday · 16.01.2027", day(true).heading)
    }
}
