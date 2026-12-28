package fi.todayclasses

/** Which classes to remind about, and when. */
object Reminders {
    fun key(i: Item) = "${i.startTs}|${i.title}"

    fun classes(mine: List<Item>) = mine.filter { !it.allDay && !it.cancelled }

    /** The classes that start within [minutes] from [now]. */
    fun due(mine: List<Item>, now: Long, minutes: Int) = classes(mine).filter { it.startTs > now && it.startTs - now <= minutes * 60 }

    /** When the next reminder is due, or null. */
    fun next(mine: List<Item>, now: Long, minutes: Int): Long? = classes(mine).map { it.startTs - minutes * 60 }.filter { it > now }.minOrNull()
}
