package fi.todayclasses

import android.content.Context
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.runInterruptible
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.time.LocalDate
import java.time.ZoneId

data class Item(
    val title: String, val location: String, val room: String, val description: String, val startTs: Long, val endTs: Long,
    val start: String, val end: String, val allDay: Boolean, val cancelled: Boolean, val ongoing: Boolean,
    val mine: Boolean, val calendars: List<String>, val colours: List<String>,
    /** What changed in the last week, or empty. */
    val change: String = "",
    val important: Boolean = false,
    /** Hidden classes come only from [Core.loadWithHidden]. */
    val classHidden: Boolean = false, val courseHidden: Boolean = false,
    val calendarIds: List<String> = emptyList(),
    /** The title without the course code, for the list, the widget and the reminders. Two courses that would look the same keep theirs. */
    val short: String = title,
) {
    val hidden get() = classHidden || courseHidden
    val starred get() = (if (important) "★ " else "") + short
    val name get() = starred + off
    /** With the course code, for the details. */
    val fullName get() = (if (important) "★ " else "") + title + off
    private val off get() = if (cancelled) "  (cancelled)" else ""
    val time get() = when { allDay -> "ALL DAY"; ongoing -> "NOW–$end"; else -> "$start–$end" }

    /** How much of the class is over at [now], from 0 to 1. Subtracted as whole seconds: a Float has only every 128th of today's. */
    fun progress(now: Long) = ((now - startTs).toFloat() / (endTs - startTs).coerceAtLeast(1)).coerceIn(0f, 1f)
}

/** [far]: a week or more ahead, shown in another color. */
data class Day(val heading: String, val label: String, val far: Boolean, val items: List<Item>)
/** [checkError] tells why an added course couldn't be checked for changes. */
data class Course(val title: String, val calendar: String, val calendarName: String, val hidden: Boolean, val sessions: Int, val origin: String, val addedId: String?, val checkError: String?)
/** A hidden course or, with [course] false, a single hidden class. [start], [end] and the rest are of the next class. */
data class HiddenEntry(
    val title: String, val course: Boolean, val calendarIds: List<String>, val sessions: Int, val startTs: Long,
    val date: String, val weekday: String, val start: String, val end: String, val allDay: Boolean, val room: String,
) {
    /** [year]: the one now. */
    fun text(year: Int): String {
        val day = "$weekday ${Week.longDate(date, year)}"
        return if (course) "Whole course · " + (if (sessions == 1) "1 class to come, on " else "$sessions classes to come, next on ") + day
        else listOf(day, if (allDay) "All day" else "$start–$end", room).filter { it.isNotEmpty() }.joinToString(" · ")
    }
}
/** A class in the week view. [from] and [to] are minutes from midnight of its day; [name] is the title without the course code. */
data class Slot(val item: Item, val from: Int, val to: Int, val name: String = item.title)
data class WeekDay(val date: String, val weekday: String, val label: String, val daysAway: Int, val weekend: Boolean, val slots: List<Slot>) {
    val name get() = if (daysAway == 0) "Today" else weekday.take(3)
    /** "2027-01-05" as "5.1." */
    val shortDate get() = Week.shortDate(date)
    val heading get() = "$label · " + Week.longDate(date, LocalDate.parse(date).minusDays(daysAway.toLong()).year)
}
/** The first day with a class after a week. */
data class Later(val date: String, val weekday: String, val daysAway: Int)
/** Some days in a row, empty ones too. [now] is the minute of today. */
data class WeekPage(val now: Int, val from: Int, val days: List<WeekDay>, val next: Later?, val later: Later?) {
    /** The day of the first classes, when these days begin later than today and there are none before them. */
    val first get() = next?.takeIf { n -> from > 0 && days.any { it.daysAway == n.daysAway } }
}
data class Offering(val id: String, val code: String, val name: String, val university: String, val upcoming: Int)
/** A saved link, or the courses added by hand (id "added"). The link itself is never read back. */
data class Calendar(
    val id: String, val name: String, val colour: String, val mine: Boolean,
    val host: String = "", val sessions: Int = 0, val lastError: String? = null, val warning: String? = null,
)
/** [days]: every calendar's classes. [mine]: the user's own, for reminders. */
data class Agenda(
    val days: List<Day>, val mine: List<Item>, val courses: List<Course>, val calendars: List<Calendar>, val maxCalendars: Int, val added: Calendar,
    val lastSuccess: Long?, val lastError: String?, val warning: String?, val hidden: List<HiddenEntry>,
) {
    val hasUrl get() = calendars.isNotEmpty()
    val needsSetup get() = !hasUrl && courses.isEmpty()
    private val hasAdded get() = courses.any { it.addedId != null }
    /** With a single calendar there is nothing to tell apart. */
    val several get() = calendars.size > 1 || (calendars.isNotEmpty() && hasAdded)
    val showBars get() = days.any { d -> d.items.any { it.colours.isNotEmpty() } }
}

class CoreError(message: String) : Exception(message)

/**
 * Runs the same Rust program as the KDE widget (../core), packed in the app as
 * libtodayclasses.so. Android only lets an app start programs from its library folder.
 */
object Core {
    /** Downloads and changes wait for each other. Reading the saved timetable never waits. */
    private val mutex = Mutex()

    /** The latest timetable, shared by the app and the widget. */
    val agenda = MutableStateFlow<Agenda?>(null)

    // The program gives up on a server after 25 seconds, but may ask several in turn for the study guide.
    private const val ONLINE = 120L
    private const val OFFLINE = 8L

    private fun start(ctx: Context, args: List<String>, stdin: String, seconds: Long): String {
        val program = File(ctx.applicationInfo.nativeLibraryDir, "libtodayclasses.so").path
        val home = File(ctx.filesDir, "todayclasses").apply { mkdirs() }
        return try {
            Program.run(listOf(program, "--json", "--tz", ZoneId.systemDefault().id) + args, mapOf("TODAYCLASSES_HOME" to home.path), stdin, seconds)
        } catch (e: IOException) {
            throw CoreError("The timetable program could not start: ${e.message}")
        } ?: throw CoreError("The timetable program took too long and was stopped. Try again.")
    }

    /** Runs the program and hands its answer to [read]. Whatever goes wrong is a [CoreError]. */
    private suspend fun <T> run(ctx: Context, vararg args: String, stdin: String = "", offline: Boolean = false, read: (JSONObject) -> T): T {
        val seconds = if (offline) OFFLINE else ONLINE
        val out = if (offline) runInterruptible(Dispatchers.IO) { start(ctx, args.asList(), stdin, seconds) }
        // Once begun, a change is finished, also when its screen is closed.
        else mutex.withLock { withContext(NonCancellable + Dispatchers.IO) { start(ctx, args.asList(), stdin, seconds) } }
        return try {
            val json = JSONObject(out)
            json.optString("error").takeIf { it.isNotEmpty() && !json.has("days") }?.let { throw CoreError(it) }
            read(json)
        } catch (_: JSONException) {
            throw CoreError("The timetable program gave no proper answer.")
        }
    }
    /** A small change, such as a mark. The program has its own lock, so this need not wait for a download. */
    private suspend fun quick(ctx: Context, vararg args: String) = withContext(NonCancellable) { run(ctx, *args, offline = true) {} }
    private suspend fun change(ctx: Context, vararg args: String, stdin: String = "") = run(ctx, *args, stdin = stdin) {}

    /** [offline] only reads the saved timetable; otherwise it is downloaded when older than 15 minutes, or than one when the app was just [opened]. */
    suspend fun loadAgenda(ctx: Context, offline: Boolean, opened: Boolean = false): Agenda {
        val a = if (offline) run(ctx, "agenda", "--offline", offline = true, read = ::agendaOf) else run(ctx, "agenda", *(if (opened) arrayOf("--opened") else emptyArray()), read = ::agendaOf)
        agenda.value = a
        return a
    }
    /** The saved timetable with the hidden classes in its days. Only for the list in the app: the widget and the reminders never get it. */
    suspend fun loadWithHidden(ctx: Context): Agenda = run(ctx, "agenda", "--offline", "--hidden", offline = true, read = ::agendaOf)
    /** [days] days of the saved timetable, from [from] days after today. Null: from today, or from the next classes if those days have none. */
    suspend fun loadWeek(ctx: Context, from: Int?, days: Int, hidden: Boolean): WeekPage {
        fun day(j: JSONObject?) = j?.let { Later(it.getString("date"), it.getString("weekday"), it.getInt("days_away")) }
        val args = listOf("agenda", "--offline", "--days", "1", "--schedule", "$days", "--from", from?.toString() ?: "next") + if (hidden) listOf("--hidden") else emptyList()
        return run(ctx, *args.toTypedArray(), offline = true) { j ->
            val s = j.getJSONObject("schedule")
            WeekPage(
                s.getInt("now_min"),
                s.getInt("from"),
                s.getJSONArray("days").map { d ->
                    WeekDay(
                        d.getString("date"), d.getString("weekday"), d.getString("label"), d.getInt("days_away"), d.getBoolean("weekend"),
                        d.getJSONArray("items").map { Slot(item(it), it.getInt("from_min"), it.getInt("to_min"), it.getString("name")) },
                    )
                },
                day(s.optJSONObject("next")),
                day(s.optJSONObject("later")),
            )
        }
    }
    private fun agendaOf(j: JSONObject): Agenda {
        val st = j.getJSONObject("status")
        val names = j.getJSONObject("names")
        fun named(i: JSONObject) = item(i).let { it.copy(short = names.optString(it.title, it.title)) }
        return Agenda(
            days = j.getJSONArray("days").map { d ->
                Day(d.getString("heading"), d.getString("label"), d.getBoolean("far"), d.getJSONArray("items").map(::named))
            },
            mine = j.getJSONArray("mine_days").map { it.getJSONArray("items").map(::named) }.flatten(),
            courses = j.getJSONArray("courses").map {
                Course(it.getString("title"), it.getString("calendar"), it.getString("calendar_name"), it.getBoolean("hidden"), it.getInt("sessions"), it.getString("origin"), it.text("added_id"), it.text("check_error"))
            },
            calendars = j.getJSONArray("calendars").map {
                Calendar(it.getString("id"), it.getString("name"), it.getString("colour"), it.getBoolean("mine"), it.getString("host"), it.getInt("sessions"), it.text("last_error"), it.text("warning"))
            },
            maxCalendars = j.getInt("max_calendars"),
            added = j.getJSONObject("added_look").let { Calendar("added", "Courses added separately", it.getString("colour"), it.getBoolean("mine")) },
            lastSuccess = if (st.isNull("last_success")) null else st.getLong("last_success"),
            lastError = st.text("last_error"),
            warning = st.text("warning"),
            hidden = j.getJSONArray("hidden").map {
                HiddenEntry(
                    it.getString("title"), it.getBoolean("course"), it.getJSONArray("calendar_ids").texts(), it.getInt("sessions"), it.getLong("start_ts"),
                    it.getString("date"), it.getString("weekday"), it.getString("start"), it.getString("end"), it.getBoolean("all_day"), it.getString("room"),
                )
            },
        )
    }

    suspend fun forceRefresh(ctx: Context) { change(ctx, "refresh") }

    /** A link is saved only if it works. It goes through stdin, so it never shows up in a process list. */
    suspend fun addCalendar(ctx: Context, url: String, name: String) {
        change(ctx, "add-calendar", "-", *nameArgs(name), stdin = url)
    }
    /** An empty [url] keeps the old link. */
    suspend fun setCalendar(ctx: Context, c: Calendar, url: String) {
        val link = if (url.isEmpty()) emptyArray() else arrayOf("--link", "-")
        val name = if (c.id == "added") emptyArray() else nameArgs(c.name)
        change(ctx, "set-calendar", c.id, "--colour", c.colour.ifEmpty { "none" }, "--mine", if (c.mine) "yes" else "no", *name, *link, stdin = url)
    }
    private fun nameArgs(name: String) = if (name.isEmpty()) emptyArray() else arrayOf("--name", name)
    suspend fun removeCalendar(ctx: Context, id: String) { change(ctx, "remove-calendar", "--", id) }
    /** Hides a whole course, or shows it again, in these calendars. */
    suspend fun hideCourse(ctx: Context, title: String, calendars: List<String>, hide: Boolean) {
        calendars.forEach { quick(ctx, if (hide) "hide" else "show", "--calendar", it, "--", title) }
    }
    suspend fun hideClass(ctx: Context, title: String, start: Long, hide: Boolean) { quick(ctx, if (hide) "hide" else "show", "--at", "$start", "--", title) }
    suspend fun setImportant(ctx: Context, i: Item, on: Boolean) { quick(ctx, if (on) "mark" else "unmark", "--at", "${i.startTs}", "--", i.title) }
    suspend fun remove(ctx: Context, id: String) { change(ctx, "remove", "--", id) }
    /** Timetable changes not shown yet, as (title, text); each is given out once. */
    suspend fun takeChanges(ctx: Context): List<Pair<String, String>> =
        run(ctx, "changes", "--take", offline = true) { j -> j.getJSONArray("notices").map { it.getString("summary") to it.getString("body") } }

    /** Added courses and what is hidden or important, as a code for another device; never the timetable link. */
    suspend fun exportCode(ctx: Context): String = run(ctx, "export", offline = true) { it.getString("code") }
    suspend fun importCode(ctx: Context, code: String): String = run(ctx, "import", stdin = code) { it.getString("message") }

    suspend fun paste(ctx: Context, name: String, text: String): Int =
        run(ctx, "paste", "--name", name, stdin = text) { it.getInt("upcoming") }

    suspend fun offerings(ctx: Context, link: String): List<Offering> =
        run(ctx, "offerings", "--", link) { j ->
            j.getJSONArray("offerings").map {
                Offering(it.getString("realisation_id"), it.getString("code"), it.getString("name"), it.getString("university"), it.getInt("upcoming"))
            }
        }
    suspend fun addLink(ctx: Context, link: String, offering: String): String =
        run(ctx, "add-link", "--offering", offering, "--", link) { it.getString("title") }

    private fun item(i: JSONObject) = Item(
        i.getString("title"), i.getString("location"), i.getString("room"), i.getString("description"), i.getLong("start_ts"), i.getLong("end_ts"),
        i.getString("start"), i.getString("end"), i.getBoolean("all_day"), i.getBoolean("cancelled"), i.getBoolean("ongoing"),
        i.getBoolean("mine"), i.getJSONArray("calendars").texts(), i.getJSONArray("colours").texts(),
        i.optString("change"), i.getBoolean("important"), i.getBoolean("class_hidden"), i.getBoolean("course_hidden"), i.getJSONArray("calendar_ids").texts(),
    )
    private fun JSONObject.text(key: String): String? = if (isNull(key)) null else getString(key)
    private fun JSONArray.texts(): List<String> = (0 until length()).map { getString(it) }
    private fun <T> JSONArray.map(f: (JSONObject) -> T): List<T> = (0 until length()).map { f(getJSONObject(it)) }
}
