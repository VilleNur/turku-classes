package fi.todayclasses

import android.content.Context
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.edit
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.temporal.IsoFields
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

/** Settings and calculations of the week view; the same rules as in the Plasma widget. */
object Week {
    const val LINE = "line"
    const val SHOW = "show"
    const val HIDE = "hide"

    private fun prefs(ctx: Context) = ctx.getSharedPreferences("week", Context.MODE_PRIVATE)
    /** Whether the app shows the week and not the list. */
    fun on(ctx: Context) = prefs(ctx).getBoolean("on", false)
    /** Whether a phone on its side always shows the week. */
    fun sideways(ctx: Context) = prefs(ctx).getBoolean("sideways", true)
    fun days(ctx: Context) = prefs(ctx).getInt("days", 7).coerceIn(1, 7)
    /** Whether it opens on the next classes when the days from today have none. */
    fun next(ctx: Context) = prefs(ctx).getBoolean("next", true)
    /** A weekend day without classes: [LINE], [SHOW] or [HIDE]. */
    fun weekend(ctx: Context) = prefs(ctx).getString("weekend", LINE)!!
    fun setOn(ctx: Context, on: Boolean) = prefs(ctx).edit { putBoolean("on", on) }
    fun setSideways(ctx: Context, on: Boolean) = prefs(ctx).edit { putBoolean("sideways", on) }
    fun setDays(ctx: Context, days: Int) = prefs(ctx).edit { putInt("days", days) }
    fun setNext(ctx: Context, on: Boolean) = prefs(ctx).edit { putBoolean("next", on) }
    /** Whether hours that are free on all days are only a narrow band. */
    fun condense(ctx: Context) = prefs(ctx).getBoolean("condense", true)
    fun setCondense(ctx: Context, on: Boolean) = prefs(ctx).edit { putBoolean("condense", on) }
    fun setWeekend(ctx: Context, weekend: String) = prefs(ctx).edit { putString("weekend", weekend) }

    // The pages of [days] days. With classes only from [start] days on, the first page is the empty one of today, and the next one begins there.
    /** How many days from today [page] begins. */
    fun from(page: Int, start: Int, days: Int) = if (start == 0) page * days else if (page == 0) 0 else start + (page - 1) * days
    /** The page with the day that is [away] days from today. */
    fun page(away: Int, start: Int, days: Int) = if (start == 0) away / days else if (away < start) 0 else 1 + (away - start) / days

    /** "2027-01-05" as "5.1.", or "5.1.2027" when [year] is another one. */
    fun longDate(iso: String, year: Int) = shortDate(iso) + iso.take(4).let { if (it.toInt() == year) "" else it }

    fun shortDate(iso: String) = iso.split("-").let { "${it[2].toInt()}.${it[1].toInt()}." }

    /** The ISO number of the week, as in Finnish calendars. */
    fun number(iso: String) = LocalDate.parse(iso).get(IsoFields.WEEK_OF_WEEK_BASED_YEAR)
    fun isMonday(iso: String) = LocalDate.parse(iso).dayOfWeek == DayOfWeek.MONDAY

    /** Words that course names often end with. */
    private val LAST_WORDS = Regex("^(seminaar|menetelm|tekniik|tie[dt]e|harjoitu|perust|suunnittel|järjestelm|tutkimu|kurssi|kemia|fysiikka|biologia|historia|teoria|työ)", RegexOption.IGNORE_CASE)
    private const val OWN_BREAK = "-–/"

    /**
     * Where to break [word] so that [fits] accepts the part before it: after its own hyphen or slash, or else before a consonant and a vowel,
     * as in Finnish. 0 if nowhere; codes such as "DTEK2042" stay whole. When two parts are enough, before one of [LAST_WORDS] or else nearest to the middle.
     */
    private fun breakPoint(word: String, fits: (String) -> Boolean): Int {
        fun vowel(c: Char) = c.lowercaseChar() in "aeiouyåäöéü"
        fun best(good: (Int) -> Boolean): Int {
            val at = (word.length - 3 downTo 3).filter { good(it) && fits(word.take(it)) }
            return at.filter { fits(word.drop(it)) }.minByOrNull { if (LAST_WORDS.containsMatchIn(word.drop(it))) 0f else 1 + abs(it - word.length / 2f) } ?: at.firstOrNull() ?: 0
        }
        val own = best { word[it - 1] in OWN_BREAK }
        return if (own > 0 || word.any { it in '0'..'9' }) own else best { word[it - 1].isLetter() && word[it].isLetter() && !vowel(word[it]) && vowel(word[it + 1]) }
    }

    /**
     * A name for a narrow box, and its scale: a little smaller when that keeps its words whole, but not so that it is seen. Otherwise words that are
     * longer than a line are broken with a hyphen; Android doesn't break lines at soft hyphens. [fits] takes a text and a scale.
     */
    fun wholeWords(name: String, fits: (String, Float) -> Boolean): Pair<String, Float> {
        val words = name.split(' ')
        listOf(1f, 0.95f).firstOrNull { scale -> words.all { fits(it, scale) } }?.let { return name to it }
        return broken(name) { fits(it, 1f) } to 1f
    }

    /** [name] with its words that are longer than a line broken. */
    private fun broken(name: String, fits: (String) -> Boolean) = name.split(' ').joinToString(" ") { word ->
        var rest = word
        buildString {
            while (!fits(rest)) {
                val at = breakPoint(rest) { fits("$it-") }
                if (at == 0) break
                append(rest.take(at)).append(if (rest[at - 1] in OWN_BREAK) "\n" else "-\n")
                rest = rest.drop(at)
            }
            append(rest)
        }
    }

    /** How many lines [text] takes. A word that is too long takes one more. */
    private fun lineCount(text: String, fits: (String) -> Boolean) = text.split('\n').sumOf { part ->
        var line = ""
        var count = 1
        for (word in part.split(' ')) {
            if (line.isNotEmpty() && !fits("$line $word")) { count++; line = "" }
            line = if (line.isEmpty()) word else "$line $word"
            if (!fits(word)) count++
        }
        count
    }

    /**
     * A name for the very narrow box of a class that shares its time with others: its text, its scale, and how many of the [spare] lines below it
     * needs besides its own [lines]. Here a whole name matters more than even text, so first it gets up to 15% smaller, and then it takes the spare lines.
     */
    fun narrowName(name: String, lines: Int, spare: Int, fits: (String, Float) -> Boolean): Triple<String, Float, Int> {
        for (more in 0..spare) for (scale in listOf(1f, 0.95f, 0.9f, 0.85f)) {
            val text = broken(name) { fits(it, scale) }
            if (lineCount(text) { fits(it, scale) } <= lines + more) return Triple(text, scale, more)
        }
        // On a single line, a hyphen would only take the place of a letter.
        return Triple(if (lines + spare == 1) name else broken(name) { fits(it, 0.85f) }, 0.85f, spare)
    }

    /** The days to draw, each with whether it is only a thin line. One that has a class is always a whole day. Lines at the end would look like a scrollbar. */
    fun shown(days: List<WeekDay>, weekend: String): List<Pair<WeekDay, Boolean>> =
        days.map { it to (it.weekend && it.slots.isEmpty() && weekend != SHOW) }.filter { (_, line) -> !line || weekend != HIDE }.dropLastWhile { it.second }

    /** The hours that are needed, whole ones and at least four. */
    fun hours(days: List<WeekDay>): IntRange {
        val timed = days.flatMap { it.slots }.filter { !it.item.allDay }
        if (timed.isEmpty()) return 8..16
        val from = timed.minOf { it.from / 60 }
        val to = min(24, max(timed.maxOf { (it.to + 59) / 60 }, from + 4))
        return min(from, to - 4)..to
    }

    /** The hours between classes that are free on all of these days, two or more in a row. The last one of each is the hour where the classes go on. */
    fun freeHours(days: List<WeekDay>): List<IntRange> {
        val busy = days.flatMap { it.slots }.filter { !it.item.allDay }.flatMap { it.from / 60 until max(it.from / 60 + 1, (it.to + 59) / 60) }.distinct().sorted()
        return busy.zipWithNext().filter { (a, b) -> b - a > 2 }.map { (a, b) -> a + 1..b }
    }

    /** How far down a minute of the day is, when the hours in [bands] are only [band] high together. */
    fun place(minute: Int, from: Int, bands: List<IntRange>, hour: Float, band: Float) =
        (minute - from * 60) / 60f * hour + bands.sumOf { b ->
            val length = b.last - b.first
            ((minute / 60f - b.first).coerceIn(0f, length.toFloat()) * (band / length - hour)).toDouble()
        }.toFloat()

    /** How wide the columns are beside each other: wider where classes at the same time share one, and then narrower for other days without classes. 0 for a line. */
    fun widths(days: List<Pair<WeekDay, Boolean>>): List<Float> {
        val most = days.map { (d, _) -> lanes(d.slots).maxOfOrNull { it.third } ?: 1 }
        val shared = most.any { it > 1 }
        return days.mapIndexed { i, (d, line) ->
            when { line -> 0f; most[i] > 2 -> 2f; most[i] == 2 -> 1.5f; shared && d.slots.isEmpty() && d.daysAway != 0 -> 0.8f; else -> 1f }
        }
    }

    /** Classes at the same time go side by side: each gets its lane and how many there are. */
    fun lanes(slots: List<Slot>): List<Triple<Slot, Int, Int>> {
        val out = mutableListOf<Triple<Slot, Int, Int>>()
        val group = mutableListOf<Pair<Slot, Int>>()
        val ends = mutableListOf<Int>()
        fun close() {
            group.mapTo(out) { (s, lane) -> Triple(s, lane, ends.size) }
            group.clear()
            ends.clear()
        }
        for (s in slots.filter { !it.item.allDay }.sortedWith(compareBy({ it.from }, { -it.to }))) {
            if (ends.all { it <= s.from }) close()
            val end = max(s.to, s.from + 15)
            val lane = ends.indexOfFirst { it <= s.from }
            if (lane < 0) ends += end else ends[lane] = end
            group += s to if (lane < 0) ends.lastIndex else lane
        }
        close()
        return out
    }
}

/** The dates of a page, with buttons for what a swipe also does. [later] is the first page when it isn't today's. */
@Composable
internal fun WeekNav(page: Int, last: Boolean, week: WeekPage?, later: WeekPage?, go: (Int) -> Unit) = Row(verticalAlignment = Alignment.CenterVertically) {
    IconButton({ go(page - 1) }, enabled = page > 0) { Icon(painterResource(R.drawable.ic_earlier), "Earlier days") }
    IconButton({ go(page + 1) }, enabled = !last) { Icon(painterResource(R.drawable.ic_later), "Later days") }
    val dates = week?.days.orEmpty().let { d -> if (d.isEmpty()) "" else listOf(d.first().shortDate, d.last().shortDate).distinct().joinToString("–") }
    Text(dates, Modifier.padding(horizontal = 8.dp), color = if ((week?.from ?: 0) > 0) dayColor(true) else MaterialTheme.colorScheme.onSurface, style = MaterialTheme.typography.titleMedium, maxLines = 1)
    // One page back is what the arrow does.
    if (page > 1) TextButton({ go(0) }) { Text(later?.days?.firstOrNull()?.let { "Back to ${it.shortDate}" } ?: "Today") }
}

/** Some days as columns with hours, or below each other when there is no room for columns. [compact]: the screen is low, and its bar has the notice. */
@Composable
internal fun WeekDays(week: WeekPage, weekend: String, condense: Boolean, compact: Boolean, open: (Item) -> Unit, goTo: (daysAway: Int) -> Unit) {
    if (week.days.all { it.slots.isEmpty() }) return NoClasses(week, goTo)
    val days = Week.shown(week.days, weekend)
    Column(Modifier.fillMaxSize()) {
        if (!compact) week.first?.let { LaterNotice(it, 7.dp, Modifier.fillMaxWidth().padding(16.dp, 2.dp, 16.dp, 8.dp)) }
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
            // "W12" is wider than an hour.
            val hours = with(LocalDensity.current) { 12.sp.toDp() } * if (Week.number(days.firstOrNull()?.first?.date ?: week.days[0].date) < 10) 2f else 2.6f
            val whole = days.count { !it.second }
            val needed = with(LocalDensity.current) { 12.sp.toDp() } * 6   // for one day
            val room = (maxWidth - 24.dp - hours - LINE_ROOM * (days.size - whole)) / whole
            if (room >= needed) Columns(week, days, if (condense) Week.freeHours(week.days) else emptyList(), hours, room - GAP, compact, open) else Rows(days, week.from > 0, open)
        }
    }
}

/** Says that these days are not this week. Their dates are right beside it. */
@Composable
internal fun LaterNotice(first: Later, space: Dp, modifier: Modifier) {
    val colour = dayColor(true)
    Row(modifier.clip(RoundedCornerShape(6.dp)).background(colour.copy(alpha = 0.16f)).height(IntrinsicSize.Min)) {
        Box(Modifier.width(4.dp).fillMaxHeight().background(colour))
        Text(if (first.daysAway == 1) "Next class tomorrow" else "Next class in ${first.daysAway} days", Modifier.padding(10.dp, space), color = colour, fontWeight = FontWeight.Bold, style = MaterialTheme.typography.bodyMedium, maxLines = 1)
    }
}

private val GAP = 3.dp   // between the days
private val LINE_ROOM = GAP + 2.dp

@Composable
private fun NoClasses(week: WeekPage, goTo: (Int) -> Unit) {
    val away = week.days.first().daysAway > 0
    val title = when { away -> "No classes on these days"; week.days.size == 1 -> "No classes today"; else -> "No classes in the next ${week.days.size} days" }
    val l = week.later ?: return Message(title, "No later classes either.")
    val day = "${l.weekday} ${Week.shortDate(l.date)}"
    Message(title, if (l.daysAway == 1) "Next class: $day (tomorrow)" else "Next class: $day (in ${l.daysAway} days)") { Button({ goTo(l.daysAway) }) { Text("Show those days") } }
}

@Composable
private fun DayName(d: WeekDay, later: Boolean, modifier: Modifier = Modifier, oneLine: Boolean = false, dateText: String = d.shortDate) {
    val c = MaterialTheme.colorScheme
    val name = @Composable { m: Modifier -> Text(d.name, m, color = if (d.daysAway == 0) c.primary else if (later) dayColor(true) else c.onSurface, fontWeight = FontWeight.Bold, style = MaterialTheme.typography.titleSmall, maxLines = 1) }
    val date = @Composable { m: Modifier -> Text(dateText, m, color = c.onSurfaceVariant, style = MaterialTheme.typography.labelMedium, maxLines = 1) }
    if (oneLine) Row(modifier) { name(Modifier.alignByBaseline().padding(end = 5.dp)); date(Modifier.alignByBaseline()) }
    else Column(modifier) { name(Modifier); date(Modifier) }
}

/** A weekend day without classes. */
@Composable
private fun FreeLine(d: WeekDay, modifier: Modifier) =
    Box(modifier.background(MaterialTheme.colorScheme.onSurface.copy(alpha = 0.35f)).semantics { contentDescription = "${d.weekday} ${d.shortDate}: no classes" })

@Composable
private fun Rows(days: List<Pair<WeekDay, Boolean>>, later: Boolean, open: (Item) -> Unit) {
    // The first day and each Monday have the number of their week.
    fun dateText(d: WeekDay) = if (d.date == days[0].first.date || Week.isMonday(d.date)) "${d.shortDate}  W${Week.number(d.date)}" else d.shortDate
    val measurer = rememberTextMeasurer()
    val style = MaterialTheme.typography.labelMedium
    val nameWidth = with(LocalDensity.current) { maxOf(14.sp.toDp() * 4, days.maxOf { measurer.measure(dateText(it.first), style).size.width }.toDp() + 8.dp) }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp, 4.dp, 16.dp, 32.dp), Arrangement.spacedBy(10.dp)) {
        days.forEach { (d, line) ->
            if (line) FreeLine(d, Modifier.fillMaxWidth().height(3.dp))
            else Row(verticalAlignment = if (d.slots.isEmpty()) Alignment.CenterVertically else Alignment.Top) {
                DayName(d, later, Modifier.width(nameWidth), dateText = dateText(d))
                Column(Modifier.weight(1f), Arrangement.spacedBy(4.dp)) {
                    if (d.slots.isEmpty()) Text("No classes", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                    d.slots.forEach { ClassBlock(it, Modifier.fillMaxWidth()) { open(it.item) } }
                }
            }
        }
    }
}

@Composable
private fun Columns(week: WeekPage, days: List<Pair<WeekDay, Boolean>>, free: List<IntRange>, hourWidth: Dp, dayWidth: Dp, compact: Boolean, open: (Item) -> Unit) = Column(Modifier.fillMaxSize().padding(start = 8.dp, end = 16.dp)) {
    val gap = Arrangement.spacedBy(GAP)
    val line = 2.dp
    val textHeight = with(LocalDensity.current) { 16.sp.toDp() }
    val measurer = rememberTextMeasurer()
    val type = MaterialTheme.typography
    val widths = Week.widths(days)
    val dayRoom = with(LocalDensity.current) { dayWidth.toPx() } * days.count { !it.second } / widths.sum()
    val besides = with(LocalDensity.current) { 5.dp.toPx() }
    // A new week in the middle has its number too, if it fits.
    fun dateText(d: WeekDay, index: Int): String {
        val both = "${d.shortDate}  W${Week.number(d.date)}"
        if (index == 0 || !Week.isMonday(d.date)) return d.shortDate
        val name = if (compact) measurer.measure(d.name, type.titleSmall.copy(fontWeight = FontWeight.Bold)).size.width + besides else 0f
        return if (name + measurer.measure(both, type.labelMedium).size.width <= dayRoom * widths[index]) both else d.shortDate
    }
    Row(Modifier.fillMaxWidth().padding(bottom = 4.dp)) {
        val number = Week.number(days[0].first.date)
        Text("W$number", Modifier.width(hourWidth).alignByBaseline().padding(end = if (number < 10) 6.dp else 3.dp).semantics { contentDescription = "Week $number" },
            color = MaterialTheme.colorScheme.onSurfaceVariant, textAlign = TextAlign.End, style = type.labelMedium, maxLines = 1, softWrap = false)
        Row(Modifier.weight(1f).alignByBaseline(), gap) { days.forEachIndexed { index, (d, thin) ->
            if (thin) Spacer(Modifier.width(line))
            else Column(Modifier.weight(widths[index]), Arrangement.spacedBy(2.dp)) {
                DayName(d, week.from > 0, oneLine = compact, dateText = dateText(d, index))
                d.slots.filter { it.item.allDay }.forEach { ClassBlock(it, Modifier.fillMaxWidth().height(textHeight + 4.dp), lines = 1) { open(it.item) } }
            }
        } }
    }
    val hours = Week.hours(days.map { it.first })
    val count = hours.last - hours.first
    val c = MaterialTheme.colorScheme
    // The free hours are only a band, until it is tapped.
    var freeOpen by remember(week.from) { mutableStateOf(false) }
    val bands = if (freeOpen) emptyList() else free
    val bandHeight = textHeight + 6.dp
    BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
        // All of the day when it fits, but never less than what a one-hour class needs for its name and room.
        val hour = maxOf(textHeight * 2 + 6.dp, (maxHeight - 9.dp - bandHeight * bands.size) / (count - bands.sumOf { it.last - it.first }))
        fun at(minute: Int) = Week.place(minute, hours.first, bands, hour.value, bandHeight.value).dp
        Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = 8.dp).height(at(hours.last * 60) + 1.dp)) {
            for (h in hours) if (bands.none { h > it.first && h < it.last }) {
                Box(Modifier.offset(y = at(h * 60)).padding(start = hourWidth).fillMaxWidth().height(1.dp).background(c.onSurface.copy(alpha = 0.12f)))
                // The band has its hours in it.
                if (h < hours.last && bands.none { h == it.first }) Text("$h", Modifier.offset(y = at(h * 60)).width(hourWidth - 6.dp), color = c.onSurfaceVariant, textAlign = TextAlign.End, style = MaterialTheme.typography.labelMedium, maxLines = 1)
            }
            free.forEach { b ->
                val top = at(b.first * 60) + 1.dp
                Box(
                    Modifier.offset(y = top).padding(start = if (freeOpen) hourWidth else 0.dp).fillMaxWidth().height(at(b.last * 60) - top)
                        .background(c.onSurface.copy(alpha = if (freeOpen) 0.04f else 0.08f))
                        .clickable(onClickLabel = if (freeOpen) "Condense these hours" else "Open these hours") { freeOpen = !freeOpen },
                    Alignment.Center,
                ) { Text("${b.first}–${b.last} · no classes", color = c.onSurfaceVariant, style = MaterialTheme.typography.labelMedium, maxLines = 1) }
            }
            Row(Modifier.fillMaxSize().padding(start = hourWidth), gap) {
                days.forEachIndexed { index, (d, thin) ->
                    if (thin) FreeLine(d, Modifier.width(line).fillMaxHeight())
                    else BoxWithConstraints(Modifier.weight(widths[index]).fillMaxHeight()) {
                        Week.lanes(d.slots).forEach { (s, lane, lanes) ->
                            val height = maxOf(at(s.to) - at(s.from) - 1.dp, textHeight + 4.dp)
                            val width = maxWidth / lanes
                            ClassBlock(
                                s, Modifier.offset(width * lane, at(s.from) + 1.dp).size(width - if (lane < lanes - 1) 1.dp else 0.dp, height),
                                lines = max(1, ((height - 4.dp) / textHeight).toInt()), width = width - 1.dp, narrow = lanes > 1,
                            ) { open(s.item) }
                        }
                        if (d.daysAway == 0 && week.now in hours.first * 60..hours.last * 60)
                            Box(Modifier.offset(y = at(week.now) - 1.dp).fillMaxWidth().height(2.dp).background(c.error))
                    }
                }
            }
        }
    }
}

private val BAR = 3.dp
private val SIDE = 5.dp
private val DOT = 15.dp   // with the space around it

/** [text] and [style] for a box of [width], as [Week.wholeWords] says. */
@Composable
private fun wholeWords(text: String, style: TextStyle, width: Dp): Pair<String, TextStyle> {
    val measurer = rememberTextMeasurer()
    val room = with(LocalDensity.current) { width.toPx() }
    return remember(measurer, text, style, room) {
        fun scaled(scale: Float) = style.copy(fontSize = style.fontSize * scale)
        Week.wholeWords(text) { t, scale -> measurer.measure(t, scaled(scale), softWrap = false).size.width <= room }.let { (t, scale) -> t to scaled(scale) }
    }
}

/** As [Week.narrowName] says. */
@Composable
private fun narrowName(text: String, style: TextStyle, width: Dp, lines: Int, spare: Int): Triple<String, Float, Int> {
    val measurer = rememberTextMeasurer()
    val room = with(LocalDensity.current) { width.toPx() }
    return remember(measurer, text, style, room, lines, spare) {
        Week.narrowName(text, lines, spare) { t, scale -> measurer.measure(t, style.copy(fontSize = style.fontSize * scale), softWrap = false).size.width <= room }
    }
}

@Composable
private fun fitsIn(text: String, style: TextStyle, width: Dp): Boolean {
    val measurer = rememberTextMeasurer()
    val room = with(LocalDensity.current) { width.toPx() }
    return remember(measurer, text, style, room) { measurer.measure(text, style, softWrap = false).size.width <= room }
}

/** One class. [lines]: how many fit in the height that [modifier] sets; without it the time is shown and the height is free. [width]: of the whole box, when its words may need breaking. [narrow]: it is beside others. Finished and others' classes are lighter. */
@Composable
private fun ClassBlock(slot: Slot, modifier: Modifier, lines: Int? = null, width: Dp? = null, narrow: Boolean = false, open: () -> Unit) {
    val i = slot.item
    val c = MaterialTheme.colorScheme
    val finished = i.endTs <= System.currentTimeMillis() / 1000
    val on = i.ongoing && !i.cancelled && !i.allDay
    val colours = if (i.cancelled) emptyList() else i.colours.mapNotNull { calendarColour(it) }
    val colour = if (i.cancelled) c.outline else colours.firstOrNull() ?: c.primary
    val time = if (i.allDay) "All day" else "${i.start}–${i.end}"
    val small = MaterialTheme.typography.labelMedium
    val shape = RoundedCornerShape(4.dp)
    val name = (if (i.important) "★ " else "") + slot.name
    val nameStyle = (if (lines == null) MaterialTheme.typography.bodyMedium else small).copy(fontWeight = FontWeight.Bold)
    val side = if (narrow) 3.dp else SIDE
    val inside = (width ?: 0.dp) - BAR - side * 2
    val nameWidth = inside - if (i.change.isNotEmpty()) DOT else 0.dp
    var timeBelow = lines != null && lines > 3
    var room = i.room.isNotEmpty() && (lines == null || lines > 1)
    var nameLines = if (lines == null) 2 else max(1, lines - (if (room) 1 else 0) - if (timeBelow) 1 else 0)
    var shown = name
    var shownStyle = nameStyle
    if (narrow && width != null) {
        // The time is seen from the place of the box, and a room that is cut says little.
        val spare = (if (timeBelow) 1 else 0) + if (room && !fitsIn(i.room, small, inside)) 1 else 0
        val (text, scale, more) = narrowName(name, nameStyle, nameWidth, nameLines, spare)
        shown = text
        shownStyle = nameStyle.copy(fontSize = nameStyle.fontSize * scale)
        nameLines += more
        if (more > if (timeBelow) 1 else 0) room = false
        if (more > 0) timeBelow = false
    } else if (width != null) wholeWords(name, nameStyle, nameWidth).let { (t, s) -> shown = t; shownStyle = s }
    val below = listOf(if (lines == null) time else "", if (room) i.room else "").filter { it.isNotEmpty() }.joinToString("  ·  ")
    // Not see-through: a line of the hours behind the text would look like a cancelled class.
    var m = modifier.clip(shape).background(c.surface).alpha(if (i.hidden) 0.4f else if (finished) 0.45f else if (i.mine) 1f else 0.65f)
        .background(colour.copy(alpha = if (on || i.important) 0.28f else 0.15f))
    if (i.important || on) m = m.border(if (i.important) 2.dp else 1.dp, colour, shape)
    // Read aloud as a whole, with the time also when it is only seen from the place.
    val said = listOf(if (i.hidden) "Hidden" else "", if (i.important) "Important" else "", slot.name, if (i.cancelled) "cancelled" else "", time, i.room, if (i.change.isNotEmpty()) "Changed in the last week" else "")
    m = m.clickable(onClickLabel = "Details", onClick = open).semantics(mergeDescendants = true) { contentDescription = said.filter { it.isNotEmpty() }.joinToString(", ") }
    Row(if (lines == null) m.height(IntrinsicSize.Min) else m) {
        Column(Modifier.width(BAR).fillMaxHeight()) { colours.ifEmpty { listOf(colour) }.forEach { Box(Modifier.weight(1f).fillMaxWidth().background(it)) } }
        Column(Modifier.weight(1f).padding(horizontal = side, vertical = if (lines == null) 5.dp else 2.dp)) {
            Text(
                shown, style = shownStyle, overflow = TextOverflow.Ellipsis,
                textDecoration = if (i.cancelled) TextDecoration.LineThrough else null,
                maxLines = nameLines,
            )
            if (below.isNotEmpty()) Text(below, style = small, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (timeBelow) Text(time, style = small, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (i.change.isNotEmpty()) Box(Modifier.padding(4.dp).size(7.dp).clip(CircleShape).background(if (isSystemInDarkTheme()) ChangeDark else ChangeLight))
    }
}
