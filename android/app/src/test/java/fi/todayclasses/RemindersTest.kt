package fi.todayclasses

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class RemindersTest {
    private val t = 1_800_000_000L
    private fun item(title: String, start: Long, cancelled: Boolean = false, allDay: Boolean = false) =
        Item(title, "", "", "", start, start + 5400, "", "", allDay, cancelled, false, true, emptyList(), emptyList())

    @Test
    fun remindsOnlyOfClassesThatTakePlace() {
        val list = listOf(item("A", t), item("Off", t, cancelled = true), item("Holiday", t, allDay = true), item("B", t + 3600))
        fun due(now: Long, minutes: Int) = Reminders.due(list, now, minutes).map { it.title }
        assertEquals(emptyList<String>(), due(t - 601, 10))
        assertEquals(listOf("A"), due(t - 600, 10))
        assertEquals(listOf("A", "B"), due(t - 1, 60 + 1))
        assertEquals(emptyList<String>(), due(t, 10)) // began already, as after a long sleep
    }

    @Test
    fun anOldTimetableSaysSo() {
        assertEquals(listOf(false, false, true), listOf(null, t - 24 * 3600, t - 24 * 3600 - 1).map { Updates.old(it, t) })
    }

    @Test
    fun theNextAlarmFollowsTheLeadTime() {
        val list = listOf(item("B", t + 3600), item("A", t), item("Off", t - 1800, cancelled = true))
        assertEquals(t - 600, Reminders.next(list, t - 5000, 10))
        assertEquals(t + 3000, Reminders.next(list, t - 600, 10)) // this one is shown now
        assertEquals(t, Reminders.next(list, t - 600, 60))
        assertNull(Reminders.next(list, t + 3600, 5))
    }

    @Test
    fun aMovedClassIsAnotherReminder() {
        assertEquals(false, Reminders.key(item("A", t)) == Reminders.key(item("A", t + 900)))
    }

    @Test
    fun onlyTheDetailsHaveTheCourseCode() {
        val i = item("Physics TE00AB12-3001", t, cancelled = true).copy(short = "Physics", important = true)
        assertEquals("★ Physics", i.starred)
        assertEquals("★ Physics  (cancelled)", i.name)
        assertEquals("★ Physics TE00AB12-3001  (cancelled)", i.fullName)
        assertEquals("Chemistry", item("Chemistry", t).starred)
        // The mark that a reminder was sent must not depend on how the name is shown.
        assertEquals("$t|Physics TE00AB12-3001", Reminders.key(i))
    }

    @Test
    fun progressMovesEverySecond() {
        val i = item("A", 1_798_470_000)
        assertEquals(0f, i.progress(i.startTs - 9), 0f)
        assertEquals(1f / 5400, i.progress(i.startTs + 1), 1e-7f)
        assertEquals(0.5f, i.progress(i.startTs + 2700), 1e-6f)
        assertEquals(1f, i.progress(i.endTs + 9), 0f)
    }
}
