package fi.todayclasses

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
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
    fun aFreeWeekendAtTheEndHasNoLines() {
        val end = listOf(day(false, slot(600, 700)), day(true), day(true))
        assertEquals(1, Week.shown(end, Week.LINE).size)
        assertEquals(3, Week.shown(end, Week.SHOW).size)
        assertEquals(listOf(true, true, false), Week.shown(end.reversed(), Week.LINE).map { it.second })
        // Only the Sunday after a Saturday with a class.
        assertEquals(listOf(false, false), Week.shown(listOf(end[0], day(true, slot(600, 700)), day(true)), Week.LINE).map { it.second })
    }

    @Test
    fun thePagesSkipDaysThatAreKnownToBeEmpty() {
        fun starts(start: Int) = (0..3).map { Week.from(it, start, 7) }
        assertEquals(listOf(0, 7, 14, 21), starts(0))
        assertEquals(listOf(0, 11, 18, 25), starts(11))
        // The page of a day is the one that has it.
        for (start in listOf(0, 7, 11, 26)) for (days in 1..7) if (start == 0 || start >= days) for (away in start..60) {
            val from = Week.from(Week.page(away, start, days), start, days)
            assertTrue("$away, $start, $days", away in from until from + days)
        }
        assertEquals(0, Week.page(3, 11, 7))
    }

    @Test
    fun laterDaysSayWhenTheyAreTheFirstOnes() {
        fun first(from: Int, next: Int?) = WeekPage(0, from, listOf(day(false).copy(daysAway = from), day(false).copy(daysAway = from + 1)), next?.let { Later("2027-01-11", "Monday", it) }, null).first?.daysAway
        assertEquals(listOf(11, 12, null, null, null), listOf(first(11, 11), first(11, 12), first(11, 4), first(11, null), first(0, 0)))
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
    fun hoursThatAreFreeOnAllDaysAreABand() {
        fun free(vararg days: List<Slot>) = Week.freeHours(days.map { day(false, *it.toTypedArray()) })
        assertEquals(listOf(12..14), free(listOf(slot(615, 720)), listOf(slot(495, 585), slot(855, 960))))
        assertEquals(emptyList<IntRange>(), free(listOf(slot(480, 720)), listOf(slot(840, 960)), listOf(slot(750, 780))))
        assertEquals(emptyList<IntRange>(), free(listOf(slot(480, 735), slot(840, 960))))
        assertEquals(listOf(9..11, 12..15), free(listOf(slot(480, 540), slot(660, 720), slot(900, 960))))
        assertEquals(listOf(10..12), free(listOf(slot(540, 540), slot(720, 780), slot(0, 1440, allDay = true))))
        assertEquals(emptyList<IntRange>(), free(emptyList()))
    }

    @Test
    fun weeksHaveTheirIsoNumber() {
        assertEquals(listOf(53, 53, 1, 2, 1, 52, 1), listOf("2026-12-31", "2027-01-03", "2027-01-04", "2027-01-11", "2026-01-01", "2025-12-28", "2025-12-29").map(Week::number))
        assertEquals(listOf(false, true), listOf("2027-01-03", "2027-01-04").map(Week::isMonday))
    }

    /** The same names as in the widget's test. The room is in letters, all of them as wide. */
    @Test
    fun longWordsAreBrokenBeforeASyllable() {
        fun shown(name: String, room: Float) = Week.wholeWords(name) { t, scale -> t.length * scale <= room }
        assertEquals("Linear Algebra" to 1f, shown("Linear Algebra", 7f))
        assertEquals("Tilastotiede" to 0.95f, shown("Tilastotiede", 11.5f))
        assertEquals("Tilasto-\ntiede" to 1f, shown("Tilastotiede", 11f))
        assertEquals("Tutkimus-\nmenetelmät, kevät" to 1f, shown("Tutkimusmenetelmät, kevät", 14f))
        assertEquals("Yhteis-\nkuntatie-\nteellinen" to 1f, shown("Yhteiskuntatieteellinen", 9f))
        assertEquals("Kemia-\nseminaarityö" to 1f, shown("Kemia-seminaarityö", 12f))
        assertEquals("DTEK20420000" to 1f, shown("DTEK20420000", 5f))
        assertEquals("Kemia" to 1f, shown("Kemia", 0f))
    }

    /** The same names as in the widget's test. */
    @Test
    fun aNameBesideOthersIsWholeIfPossible() {
        fun shown(name: String, room: Float, lines: Int, spare: Int) = Week.narrowName(name, lines, spare) { t, scale -> t.length * scale <= room }
        assertEquals(Triple("Kemia", 1f, 0), shown("Kemia", 6f, 2, 1))
        assertEquals(Triple("Statis-\ntics", 1f, 0), shown("Statistics", 8f, 2, 1))
        assertEquals(Triple("Statis-\ntics", 0.85f, 0), shown("Statistics", 6f, 2, 1))       // smaller before the room is left out
        assertEquals(Triple("Linear Algebra", 1f, 1), shown("Linear Algebra", 8f, 1, 1))
        assertEquals(Triple("Sta-\ntis-\ntics", 1f, 1), shown("Statistics", 5f, 2, 1))
        assertEquals(Triple("Statistics", 0.85f, 0), shown("Statistics", 5f, 1, 0))           // one line, cut
        assertEquals(Triple("DTEK20420000", 1f, 0), shown("DTEK20420000", 9f, 2, 0))
    }

    @Test
    fun aDayWithClassesAtTheSameTimeIsWider() {
        val one = day(false, slot(600, 700), slot(700, 800)); val two = day(false, slot(600, 700), slot(650, 800)); val three = day(false, *Array(3) { slot(600, 700) })
        fun widths(vararg days: WeekDay) = Week.widths(days.map { it to false })
        assertEquals(listOf(1f, 1f), widths(one, day(false)))   // as before when nothing overlaps
        assertEquals(listOf(1f, 1.5f, 2f, 0.8f, 1f), widths(one, two, three, day(false), day(false).copy(daysAway = 0)))
        assertEquals(listOf(1.5f, 0f), Week.widths(listOf(two to false, day(true) to true)))
    }

    @Test
    fun hoursAfterABandMoveUp() {
        fun y(hour: Int, vararg bands: IntRange) = Week.place(hour * 60, 8, bands.toList(), 40f, 20f)
        assertEquals(listOf(0f, 320f), listOf(y(8), y(16)))
        assertEquals(listOf(160f, 170f, 180f, 260f), listOf(12, 13, 14, 16).map { y(it, 12..14) })
        assertEquals(240f, y(17, 12..14, 15..17))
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
        assertEquals("Saturday · 16.1.", day(true).heading)
        // Seen from December.
        assertEquals("Saturday · 16.1.2027", day(true).copy(daysAway = 16).heading)
    }
}
