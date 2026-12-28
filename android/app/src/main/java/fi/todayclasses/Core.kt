package fi.todayclasses

import android.content.Context
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.time.ZoneId
import java.util.concurrent.TimeUnit

data class Item(
    val title: String, val location: String, val room: String, val description: String, val startTs: Long, val endTs: Long,
    val start: String, val end: String, val allDay: Boolean, val cancelled: Boolean, val ongoing: Boolean,
    val mine: Boolean, val calendars: List<String>, val colours: List<String>,
) {
    val time get() = when { allDay -> "ALL DAY"; ongoing -> "NOW–$end"; else -> "$start–$end" }
}

/** [far]: a week or more ahead, shown in another color. */
data class Day(val heading: String, val label: String, val far: Boolean, val items: List<Item>)
data class Course(val title: String, val calendar: String, val calendarName: String, val hidden: Boolean, val sessions: Int, val origin: String, val addedId: String?)
data class Offering(val id: String, val code: String, val name: String, val university: String, val upcoming: Int)
/** A saved link, or the courses added by hand (id "added"). The link itself is never read back. */
data class Calendar(
    val id: String, val name: String, val colour: String, val mine: Boolean,
    val host: String = "", val sessions: Int = 0, val lastError: String? = null,
)
/** [days]: every calendar's classes. [mine]: the user's own, for reminders. */
data class Agenda(
    val days: List<Day>, val mine: List<Item>, val courses: List<Course>, val calendars: List<Calendar>, val maxCalendars: Int, val added: Calendar,
    val lastSuccess: Long?, val lastError: String?,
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
    private val mutex = Mutex()

    /** The latest timetable, shared by the app and the widget. */
    val agenda = MutableStateFlow<Agenda?>(null)

    private suspend fun run(ctx: Context, vararg args: String, stdin: String = ""): JSONObject = withContext(Dispatchers.IO) {
        mutex.withLock {
            val program = File(ctx.applicationInfo.nativeLibraryDir, "libtodayclasses.so").path
            val home = File(ctx.filesDir, "todayclasses").apply { mkdirs() }
            val p = ProcessBuilder(listOf(program) + args + listOf("--json", "--tz", ZoneId.systemDefault().id))
                .redirectError(File(ctx.cacheDir, "stderr.txt"))
                .apply { environment()["TODAYCLASSES_HOME"] = home.path }
                .start()
            p.outputStream.use { it.write(stdin.toByteArray()) }
            val out = p.inputStream.bufferedReader().readText()
            if (!p.waitFor(10, TimeUnit.SECONDS)) p.destroyForcibly()
            val json = runCatching { JSONObject(out) }.getOrElse { throw CoreError("The timetable program gave no answer.") }
            json.optString("error").takeIf { it.isNotEmpty() && !json.has("days") }?.let { throw CoreError(it) }
            json
        }
    }

    /** [offline] only reads the saved timetable; otherwise it is downloaded when older than 15 minutes. */
    suspend fun loadAgenda(ctx: Context, offline: Boolean): Agenda {
        val j = if (offline) run(ctx, "agenda", "--offline") else run(ctx, "agenda")
        val st = j.getJSONObject("status")
        val a = Agenda(
            days = j.getJSONArray("days").map { d ->
                Day(d.getString("heading"), d.getString("label"), d.getBoolean("far"), d.getJSONArray("items").map(::item))
            },
            mine = j.getJSONArray("mine_days").map { it.getJSONArray("items").map(::item) }.flatten(),
            courses = j.getJSONArray("courses").map {
                Course(it.getString("title"), it.getString("calendar"), it.getString("calendar_name"), it.getBoolean("hidden"), it.getInt("sessions"), it.getString("origin"), it.text("added_id"))
            },
            calendars = j.getJSONArray("calendars").map {
                Calendar(it.getString("id"), it.getString("name"), it.getString("colour"), it.getBoolean("mine"), it.getString("host"), it.getInt("sessions"), it.text("last_error"))
            },
            maxCalendars = j.getInt("max_calendars"),
            added = j.getJSONObject("added_look").let { Calendar("added", "Courses I added", it.getString("colour"), it.getBoolean("mine")) },
            lastSuccess = if (st.isNull("last_success")) null else st.getLong("last_success"),
            lastError = st.text("last_error"),
        )
        agenda.value = a
        return a
    }

    suspend fun forceRefresh(ctx: Context) { run(ctx, "refresh") }

    /** A link is saved only if it works. It goes through stdin, so it never shows up in a process list. */
    suspend fun addCalendar(ctx: Context, url: String, name: String) {
        run(ctx, "add-calendar", "-", *nameArgs(name), stdin = url)
    }
    /** An empty [url] keeps the old link. */
    suspend fun setCalendar(ctx: Context, c: Calendar, url: String) {
        val link = if (url.isEmpty()) emptyArray() else arrayOf("--link", "-")
        val name = if (c.id == "added") emptyArray() else nameArgs(c.name)
        run(ctx, "set-calendar", c.id, "--colour", c.colour.ifEmpty { "none" }, "--mine", if (c.mine) "yes" else "no", *name, *link, stdin = url)
    }
    private fun nameArgs(name: String) = if (name.isEmpty()) emptyArray() else arrayOf("--name", name)
    suspend fun removeCalendar(ctx: Context, id: String) { run(ctx, "remove-calendar", id) }
    suspend fun setHidden(ctx: Context, c: Course, hidden: Boolean) { run(ctx, if (hidden) "hide" else "show", c.title, "--calendar", c.calendar) }
    suspend fun remove(ctx: Context, id: String) { run(ctx, "remove", id) }
    /** Timetable changes not shown yet, as (title, text); each is given out once. */
    suspend fun takeChanges(ctx: Context): List<Pair<String, String>> =
        run(ctx, "changes", "--take").getJSONArray("notices").map { it.getString("summary") to it.getString("body") }

    /** Hidden and added courses as a code for another device; never the timetable link. */
    suspend fun exportCode(ctx: Context): String = run(ctx, "export").getString("code")
    suspend fun importCode(ctx: Context, code: String): String = run(ctx, "import", stdin = code).getString("message")

    suspend fun paste(ctx: Context, name: String, text: String): Int =
        run(ctx, "paste", "--name", name, stdin = text).getInt("upcoming")

    suspend fun offerings(ctx: Context, link: String): List<Offering> =
        run(ctx, "offerings", link).getJSONArray("offerings").map {
            Offering(it.getString("realisation_id"), it.getString("code"), it.getString("name"), it.getString("university"), it.getInt("upcoming"))
        }
    suspend fun addLink(ctx: Context, link: String, offering: String): String =
        run(ctx, "add-link", link, "--offering", offering).getString("title")

    private fun item(i: JSONObject) = Item(
        i.getString("title"), i.getString("location"), i.getString("room"), i.getString("description"), i.getLong("start_ts"), i.getLong("end_ts"),
        i.getString("start"), i.getString("end"), i.getBoolean("all_day"), i.getBoolean("cancelled"), i.getBoolean("ongoing"),
        i.getBoolean("mine"), i.getJSONArray("calendars").texts(), i.getJSONArray("colours").texts(),
    )
    private fun JSONObject.text(key: String): String? = if (isNull(key)) null else getString(key)
    private fun JSONArray.texts(): List<String> = (0 until length()).map { getString(it) }
    private fun <T> JSONArray.map(f: (JSONObject) -> T): List<T> = (0 until length()).map { f(getJSONObject(it)) }
}
