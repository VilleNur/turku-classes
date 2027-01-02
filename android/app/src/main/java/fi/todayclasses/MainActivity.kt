package fi.todayclasses

import android.Manifest
import android.appwidget.AppWidgetManager
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.net.toUri
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter

class MainActivity : ComponentActivity() {
    /** The class of the reminder that was tapped, until its details are open. */
    private val asked = mutableStateOf<String?>(null)

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        asked.value = intent.getStringExtra(CLASS)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Not again when the phone is turned, or when the app is opened from the recent ones.
        if (savedInstanceState == null && intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY == 0) asked.value = intent.getStringExtra(CLASS)
        enableEdgeToEdge()
        Updates.schedule(this)
        setContent {
            val colors = if (isSystemInDarkTheme()) dynamicDarkColorScheme(this) else dynamicLightColorScheme(this)
            MaterialTheme(colors) { App(asked.value) { asked.value = null } }
        }
    }

    companion object {
        /** Opens the app with the details of the class with this [Reminders.key]. */
        const val CLASS = "class"
    }
}

@Composable
internal fun dayColor(far: Boolean) = when {
    !far -> MaterialTheme.colorScheme.primary
    isSystemInDarkTheme() -> FarDark
    else -> FarLight
}

@Composable
internal fun calendarColour(name: String): Color? = CalendarColours[name]?.let { (light, dark) -> if (isSystemInDarkTheme()) dark else light }

internal suspend fun reload(ctx: Context, offline: Boolean = false, opened: Boolean = false) = Updates.redraw(ctx, Core.loadAgenda(ctx, offline, opened))

@Composable
private fun App(asked: String?, opened: () -> Unit) {
    var settings by rememberSaveable { mutableStateOf(false) }
    var hiddenList by rememberSaveable { mutableStateOf(false) }
    var showHidden by rememberSaveable { mutableStateOf(false) }
    var open by rememberSaveable { mutableStateOf<String?>(null) }
    LaunchedEffect(asked) {
        if (asked != null) {
            settings = false
            hiddenList = false
            open = asked
            opened()
        }
    }
    BackHandler(settings || hiddenList) { if (hiddenList) hiddenList = false else settings = false }
    when {
        hiddenList -> HiddenScreen { hiddenList = false }
        settings -> SettingsScreen({ settings = false }, { hiddenList = true })
        else -> AgendaScreen(open, { open = it }, showHidden, { showHidden = it }, { settings = true }, { hiddenList = true })
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun AgendaScreen(open: String?, setOpen: (String?) -> Unit, showHidden: Boolean, setShowHidden: (Boolean) -> Unit, openSettings: () -> Unit, openHidden: () -> Unit) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val agenda by Core.agenda.collectAsStateWithLifecycle()
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    /** The same with the hidden classes, while they are shown. */
    var withHidden by remember { mutableStateOf<Agenda?>(null) }
    val snackbar = remember { SnackbarHostState() }

    // On its side a phone has little height, so the bar is lower, and the week has all of its own texts in it.
    val window = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.let { it.width.toDp() to it.height.toDp() } }
    val low = window.second < 480.dp
    // Half of an upright screen is low too, but not wide.
    val onSide = low && window.first >= 600.dp
    val turned = onSide && Week.sideways(ctx)
    var chosen by remember { mutableStateOf(Week.on(ctx)) }
    /** The list was asked for on a phone on its side. Forgotten when the phone is upright again. */
    var listTurned by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(turned) { if (!turned) listTurned = false }
    val weekOn = if (turned) !listTurned else chosen
    // Here and not in the list, so that it stays in its place while the week is shown.
    val listState = rememberLazyListState()
    val weekDays = remember { Week.days(ctx) }
    val weekend = remember { Week.weekend(ctx) }
    val condense = remember { Week.condense(ctx) }
    /** The pages of the week view that have been looked at, and how many there are up to the last class. */
    val weeks = remember { mutableStateMapOf<Int, WeekPage>() }
    var pages by rememberSaveable { mutableIntStateOf(1) }
    /** How many days from today the first classes are, when the first page has none; otherwise 0. Null until it is known. */
    var start by rememberSaveable { mutableStateOf<Int?>(null) }
    // Opens on the first classes, unless that is turned off. Then the empty page of today before them, page 0, isn't in the pager:
    // there is nothing to see. Another start, such as on the next day, begins again from there.
    val first = if ((start ?: 0) > 0 && remember { Week.next(ctx) }) 1 else 0
    val pager = key(start) { rememberPagerState { maxOf(pages - first, 1) } }
    val go: (Int) -> Unit = { scope.launch { pager.animateScrollToPage(it) } }
    var version by remember { mutableIntStateOf(0) }

    suspend fun load(offline: Boolean, opened: Boolean = false) {
        reload(ctx, offline, opened)
        withHidden = if (showHidden) Core.loadWithHidden(ctx) else null
        version++   // the pages in view read theirs again
    }
    // Saved timetable at once, then a download if it is a minute old; re-read every 30 s while visible.
    val owner = LocalLifecycleOwner.current
    LaunchedEffect(owner, showHidden) {
        owner.lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            error = attempt { load(offline = true) }
            error = attempt { load(offline = false, opened = true) }
            while (true) {
                delay(30_000)
                // Sooner again after a failure, such as an app that was opened before the network was there.
                error = attempt { load(offline = false, opened = Core.agenda.value?.lastError != null) }
            }
        }
    }
    // Android asks once whether the app may show notifications, when there is a timetable to remind about.
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { scope.launch { attempt { reload(ctx, offline = true) } } }
    val ready = agenda?.needsSetup == false
    LaunchedEffect(ready) {
        if (ready && Build.VERSION.SDK_INT >= 33 && !Notices.allowed(ctx)) ask.launch(Manifest.permission.POST_NOTIFICATIONS)
    }
    val refresh: () -> Unit = {
        scope.launch {
            busy = true
            val problem = attempt { Core.forceRefresh(ctx) }
            error = attempt { load(offline = true) }
            busy = false
            // Beside the timetable, which is still there.
            if (problem != null) snackbar.showSnackbar(problem, withDismissAction = true)
        }
    }
    /** Makes a small change and says what went wrong, or [done] with a way back. */
    fun act(done: String? = null, undo: suspend () -> Unit = {}, block: suspend () -> Unit) {
        scope.launch {
            val problem = attempt { block(); load(offline = true) }
            if (problem != null || done != null) setOpen(null)
            snackbar.currentSnackbarData?.dismiss()
            if (problem != null) snackbar.showSnackbar(problem, withDismissAction = true)
            else if (done != null && snackbar.showSnackbar(done, "Undo", duration = SnackbarDuration.Long) == SnackbarResult.ActionPerformed) act(block = undo)
        }
    }
    val noneHidden = agenda?.hidden?.isEmpty() == true
    LaunchedEffect(noneHidden) { if (noneHidden) setShowHidden(false) }

    val showWeek = weekOn && error == null && agenda?.needsSetup == false
    LaunchedEffect(showWeek, version) {
        if (showWeek) attempt { Core.loadWeek(ctx, null, weekDays, showHidden).let { w ->
            if (w.from != start) { weeks.clear(); pages = 1; start = w.from }
        } }
    }
    val nav = @Composable { WeekNav(pager.currentPage, pager.currentPage >= pager.pageCount - 1, weeks[pager.currentPage + first], if (first > 0) weeks[first] else null, go) }
    val compact = onSide && showWeek
    val problem = agenda?.lastError != null || agenda?.warning != null
    // On a small phone or with large text the bar has no room for everything: a problem comes first, and the time of the update last.
    val tight = compact && window.first < with(LocalDensity.current) { 16.sp.toDp() } * 44
    Scaffold(
        topBar = {
            TopAppBar(
                expandedHeight = if (compact) 48.dp else if (low) 52.dp else TopAppBarDefaults.TopAppBarExpandedHeight,
                title = {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                    if (compact) {
                        nav()
                        if (!tight || !problem) weeks[pager.currentPage + first]?.first?.let { LaterNotice(it, 4.dp, Modifier.padding(start = 8.dp)) }
                    }
                    Column(Modifier.weight(1f, fill = false).padding(start = if (compact) 16.dp else 0.dp)) {
                        if (!compact) Text("Vartti", maxLines = 1, overflow = TextOverflow.Ellipsis)
                        val a = agenda
                        val sub = when {
                            error != null -> null
                            a?.lastError != null -> "Could not update: ${a.lastError}"
                            a?.warning != null -> "${a.warning}."
                            tight -> null
                            a?.lastSuccess != null -> "Updated ${updated(a.lastSuccess)}"
                            else -> null
                        }
                        if (sub != null) Text(sub, style = MaterialTheme.typography.bodySmall, color = if (problem) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant, maxLines = if (low) 1 else 2, overflow = TextOverflow.Ellipsis)
                    }
                    if (low && showWeek && !compact) Box(Modifier.padding(start = 16.dp)) { nav() }
                    }
                },
                actions = {
                    // Only when there is something hidden.
                    if (agenda?.hidden?.isNotEmpty() == true) IconButton({ setShowHidden(!showHidden) }) {
                        Icon(
                            painterResource(if (showHidden) R.drawable.ic_eye else R.drawable.ic_eye_off), if (showHidden) "Don't show hidden classes" else "Show hidden classes",
                            tint = if (showHidden) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    IconButton({ if (turned) listTurned = !listTurned else { chosen = !chosen; Week.setOn(ctx, chosen) } }) {
                        Icon(painterResource(if (weekOn) R.drawable.ic_list else R.drawable.ic_week), if (weekOn) "Show the list" else "Show the week", tint = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                    TextButton(onClick = openSettings) { Text("Settings") }
                },
            )
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { pad ->
        Column(Modifier.padding(pad).fillMaxSize()) {
        // Above the list and not in it, where it would appear out of sight.
        if (withHidden != null && !low) Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Text("Hidden classes are shown faintly.", Modifier.weight(1f), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
            TextButton(openHidden) { Text("See list") }
        }
        if (showWeek && !low) nav()
        PullToRefreshBox(busy, { if (agenda?.needsSetup == false) refresh() }, Modifier.weight(1f).fillMaxWidth()) {
            val a = withHidden ?: agenda
            when {
                error != null -> Message("Something went wrong", error!!)
                a == null -> Box(Modifier.fillMaxSize(), Alignment.Center) { CircularProgressIndicator() }
                a.needsSetup -> Message("Add your timetable", "Paste your calendar link in the settings, or add single courses there.") {
                    Button(openSettings) { Text("Open settings") }
                }
                weekOn -> start?.let { from -> HorizontalPager(pager, Modifier.fillMaxSize(), beyondViewportPageCount = 1) { place ->
                    val page = place + first
                    LaunchedEffect(page, version, from) {
                        attempt { Core.loadWeek(ctx, Week.from(page, from, weekDays), weekDays, showHidden).let { w ->
                            weeks[page] = w
                            pages = if (w.later == null) page + 1 else maxOf(pages, Week.page(w.later.daysAway, from, weekDays) + 1)
                        } }
                    }
                    weeks[page]?.let { w -> WeekDays(w, weekend, condense, compact, { setOpen(Reminders.key(it)) }) { days -> go(Week.page(days, from, weekDays) - first) } }
                } }
                a.days.isEmpty() -> Message("No upcoming classes", "Enjoy the free time.")
                else -> LazyColumn(Modifier.fillMaxSize(), listState, contentPadding = PaddingValues(16.dp, 4.dp, 16.dp, 32.dp)) {
                    a.days.forEach { d ->
                        item(d.heading) {
                            Text(d.heading, Modifier.padding(top = 18.dp, bottom = 6.dp), color = dayColor(d.far), fontWeight = FontWeight.Bold, style = MaterialTheme.typography.titleMedium)
                        }
                        items(d.items) { ClassRow(it, d.far, a.showBars) { setOpen(Reminders.key(it)) } }
                    }
                }
            }
        }
        }
    }

    // Found again after every reload, so it shows a new mark at once and closes when the class is over.
    val a = withHidden ?: agenda
    fun find(items: List<Item>) = items.find { Reminders.key(it) == open }
    // In both, because the view can change while the details are open.
    val found = if (open == null || a == null) null
    else a.days.firstNotNullOfOrNull { d -> find(d.items)?.let { d.heading to it } }
        ?: weeks.values.flatMap { it.days }.firstNotNullOfOrNull { d -> find(d.slots.map(Slot::item))?.let { d.heading to it } }
    found?.let { (day, i) ->
        ClassDetails(
            day, i, a!!.several, onSide, { setOpen(null) },
            mark = { act { Core.setImportant(ctx, i, !i.important) } },
            hideClass = {
                if (i.classHidden) act { Core.hideClass(ctx, i.title, i.startTs, false) }
                else act("Hidden, only this class: ${i.title}", { Core.hideClass(ctx, i.title, i.startTs, false) }) { Core.hideClass(ctx, i.title, i.startTs, true) }
            },
            hideCourse = {
                if (i.courseHidden) act { Core.hideCourse(ctx, i.title, i.calendarIds, false) }
                else act("Hidden, the whole course: ${i.title}", { Core.hideCourse(ctx, i.title, i.calendarIds, false) }) { Core.hideCourse(ctx, i.title, i.calendarIds, true) }
            },
        )
    }
}

@Composable
private fun ClassRow(i: Item, far: Boolean, bars: Boolean, open: () -> Unit) {
    val c = MaterialTheme.colorScheme
    val on = i.ongoing && i.mine
    val text = when { on -> c.onPrimaryContainer; i.cancelled -> c.outline; else -> c.onSurface }
    var m = Modifier.fillMaxWidth().height(IntrinsicSize.Min)
    if (on) m = m.background(c.primaryContainer, RoundedCornerShape(12.dp))
    m = m.clickable(onClickLabel = "Details", onClick = open)
    // Others' classes are only shown, in lighter text. Hidden ones are fainter still.
    val fade = Modifier.alpha(if (i.hidden) 0.4f else if (i.mine) 1f else 0.6f)
    Row(m.padding(horizontal = if (on) 12.dp else 0.dp, vertical = 9.dp)) {
        if (bars) Column(Modifier.padding(end = 10.dp).width(4.dp).fillMaxHeight().clip(RoundedCornerShape(2.dp))) {
            i.colours.forEach { Box(Modifier.weight(1f).fillMaxWidth().background(calendarColour(it) ?: Color.Transparent)) }
        }
        // 108 dp, and wider with a larger system font, so that a time stays on one line. Android
        // enlarges small sizes more than large ones: what counts is the text's own, 16 sp.
        Text(i.time, fade.width(with(LocalDensity.current) { 16.sp.toDp() } * 6.75f), color = if (on) text else dayColor(far), style = MaterialTheme.typography.bodyLarge.merge(TextStyle(fontFeatureSettings = "tnum")))
        Column(fade.weight(1f)) {
            Text(i.name, color = text, style = MaterialTheme.typography.bodyLarge, fontWeight = if (i.important) FontWeight.Bold else null, textDecoration = if (i.cancelled) TextDecoration.LineThrough else null)
            if (i.room.isNotEmpty()) Text(i.room, color = if (on) text else c.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
            if (i.ongoing) {
                val now = System.currentTimeMillis() / 1000
                LinearProgressIndicator({ i.progress(now) }, Modifier.fillMaxWidth().padding(top = 8.dp))
            }
        }
        if (i.hidden) Icon(painterResource(R.drawable.ic_eye_off), "Hidden", Modifier.padding(start = 8.dp).size(18.dp), tint = c.outline)
        if (i.change.isNotEmpty()) Box(
            Modifier.padding(start = 8.dp, top = 8.dp).size(8.dp).clip(CircleShape).background(if (isSystemInDarkTheme()) ChangeDark else ChangeLight)
                .semantics { contentDescription = "Changed in the last week" },
        )
    }
}

@Composable
internal fun Message(title: String, text: String, action: @Composable () -> Unit = {}) {
    // Scrollable, so pulling down to refresh also works here.
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(32.dp), Arrangement.Center, Alignment.CenterHorizontally) {
        Text(title, style = MaterialTheme.typography.titleLarge)
        Text(text, Modifier.padding(vertical = 12.dp), color = MaterialTheme.colorScheme.onSurfaceVariant, textAlign = TextAlign.Center)
        action()
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SettingsScreen(close: () -> Unit, openHidden: () -> Unit) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val agenda by Core.agenda.collectAsStateWithLifecycle()
    var busy by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf<String?>(null) }
    var dialog by rememberSaveable { mutableStateOf("") }

    fun act(done: String? = null, block: suspend () -> Unit) {
        scope.launch {
            busy = true
            message = attempt { block(); reload(ctx, offline = true) } ?: done
            busy = false
        }
    }

    val courseRow: @Composable (Course) -> Unit = { c ->
        Row(Modifier.fillMaxWidth().padding(vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f).padding(end = 12.dp)) {
                Text(c.title, color = if (c.hidden) MaterialTheme.colorScheme.outline else MaterialTheme.colorScheme.onSurface)
                val origin = when (c.origin) { "pasted" -> " · pasted"; "link" -> " · from a course link"; else -> if (agenda!!.calendars.size > 1) " · ${c.calendarName}" else "" }
                Text("${if (c.sessions == 1) "1 class" else "${c.sessions} classes"} to come$origin" + if (c.hidden) " · hidden" else "", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                c.checkError?.let { Text("Could not check for changes: $it", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error) }
            }
            c.addedId?.let { id -> TextButton({ act("Removed ${c.title}.") { Core.remove(ctx, id) } }, enabled = !busy) { Text("Remove") } }
            Switch(!c.hidden, { on -> act { Core.hideCourse(ctx, c.title, listOf(c.calendar), !on) } }, enabled = !busy)
        }
    }

    Scaffold(
        topBar = { TopAppBar(title = { Text("Settings") }, actions = { TextButton(onClick = close) { Text("Done") } }) },
    ) { pad ->
        // The message stays in view above the list, however far it is scrolled.
        Column(Modifier.padding(pad).imePadding().fillMaxSize()) {
        if (busy) LinearProgressIndicator(Modifier.fillMaxWidth()) else Spacer(Modifier.height(4.dp))
        message?.let { Text(it, Modifier.padding(16.dp, 8.dp), color = MaterialTheme.colorScheme.tertiary) }
        LazyColumn(Modifier.weight(1f).fillMaxWidth(), contentPadding = PaddingValues(16.dp, 0.dp, 16.dp, 32.dp)) {
            item {
                val calendars = agenda?.calendars.orEmpty()
                val several = agenda?.several == true
                Section(if (calendars.size > 1) "Calendars" else "Calendar")
                if (calendars.isEmpty()) {
                    Text("The calendar subscription link (.ics) from your school's timetable service.", color = MaterialTheme.colorScheme.onSurfaceVariant)
                    Button({ dialog = "calendar" }, Modifier.padding(top = 8.dp), enabled = !busy) { Text("Add calendar") }
                } else {
                    calendars.forEach { c -> CalendarRow(c, several) { dialog = "calendar ${c.id}" } }
                    if (several) Text("Notifications are only for what is marked as My classes. Everything else is shown in lighter text.", Modifier.padding(vertical = 6.dp), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                    if (calendars.size < agenda!!.maxCalendars) FilledTonalButton({ dialog = "calendar" }, Modifier.padding(top = 4.dp), enabled = !busy) { Text("Add calendar") }
                }
                Section("Courses")
                Text("Add a course:", style = MaterialTheme.typography.bodyMedium)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilledTonalButton({ dialog = "course" }) { Text("Course link") }
                    FilledTonalButton({ dialog = "paste" }) { Text("Paste timetable") }
                }
                if (agenda?.courses.isNullOrEmpty()) Text("No upcoming courses yet.", Modifier.padding(top = 8.dp), color = MaterialTheme.colorScheme.onSurfaceVariant)
                if (agenda?.hidden?.isNotEmpty() == true) FilledTonalButton(openHidden, Modifier.padding(bottom = 4.dp)) { Text("See everything hidden") }
            }
            val (separate, fromCalendars) = agenda?.courses.orEmpty().partition { it.addedId != null }
            items(fromCalendars, key = { it.calendar + "|" + it.title }) { courseRow(it) }
            if (separate.isNotEmpty() && agenda?.several == true) item { CalendarRow(agenda!!.added, true) { dialog = "calendar added" } }
            items(separate, key = { it.calendar + "|" + it.title }) { courseRow(it) }
            item {
                NoticeSettings(agenda)
                WeekSettings()
                Section("Home screen widget")
                FilledTonalButton({
                    val m = ctx.getSystemService(AppWidgetManager::class.java)
                    if (!m.requestPinAppWidget(ComponentName(ctx, ClassesWidgetReceiver::class.java), null, null))
                        message = "Add it by holding down on an empty part of the home screen and choosing Widgets."
                }) { Text("Add widget") }
                Section("Other devices")
                Text("Copy a code with the courses you added separately and what you have hidden or marked as important, and paste it on the computer or another phone.", Modifier.padding(bottom = 8.dp), color = MaterialTheme.colorScheme.onSurfaceVariant)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilledTonalButton({
                        act("Code copied. Paste it on the other device, in the Vartti settings under Other devices.") {
                            ctx.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Vartti", Core.exportCode(ctx)))
                        }
                    }, enabled = !busy) { Text("Copy code") }
                    FilledTonalButton({ dialog = "code" }, enabled = !busy) { Text("Paste code") }
                }
                Section("About")
                val version = remember { ctx.packageManager.getPackageInfo(ctx.packageName, 0).versionName }
                Text("Vartti $version. An unofficial app, not made or checked by the universities.", color = MaterialTheme.colorScheme.onSurfaceVariant)
                TextButton({ dialog = "licences" }) { Text("Licences") }
            }
        }
        }
    }

    val closeDialog = { dialog = "" }
    when (dialog) {
        "code" -> InputDialog("Paste code from another device", "TC2:…", "Use code", closeDialog) { code ->
            var done = ""
            scope.launch {
                busy = true
                message = attempt { done = Core.importCode(ctx, code); reload(ctx, offline = true) } ?: done
                busy = false
            }
            closeDialog()
        }
        "licences" -> {
            val parts = remember { ctx.assets.open("licences.txt").bufferedReader().use { it.readText() }.split("\n\n") }
            AlertDialog(
                closeDialog, { TextButton(closeDialog) { Text("Close") } }, title = { Text("Licences") },
                text = { LazyColumn { items(parts) { Text(it, Modifier.padding(bottom = 8.dp), style = MaterialTheme.typography.bodySmall) } } },
            )
        }
        "course" -> CourseDialog(closeDialog) { link, o -> act("Course added.") { Core.addLink(ctx, link, o.id) }; closeDialog() }
        "paste" -> PasteDialog(closeDialog) { name, text -> act("Course added.") { Core.paste(ctx, name, text) }; closeDialog() }
        else -> agenda?.takeIf { dialog.startsWith("calendar") }?.let { a ->
            val id = dialog.removePrefix("calendar").trim()
            val c = if (id == "added") a.added else a.calendars.find { it.id == id }
            // The calendar may be gone when the app comes back to this dialog.
            if (id.isEmpty() || c != null) CalendarDialog(c, a.several, closeDialog, { closeDialog(); act(it) {} }) {
                closeDialog()
                act("${c!!.name} removed.") { Core.removeCalendar(ctx, id) }
            }
        }
    }
}

@Composable
private fun CalendarRow(c: Calendar, several: Boolean, change: () -> Unit) =
    Row(Modifier.fillMaxWidth().clickable(onClick = change).padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        if (several) Box(Modifier.padding(end = 10.dp).width(4.dp).height(36.dp).background(calendarColour(c.colour) ?: Color.Transparent, RoundedCornerShape(2.dp)))
        Column(Modifier.weight(1f)) {
            Text(c.name)
            val about = listOf(if (!several) "" else if (c.mine) "My classes" else "Only shown", c.host, if (c.host.isEmpty()) "" else "${if (c.sessions == 1) "1 class" else "${c.sessions} classes"} to come")
            Text(about.filter { it.isNotEmpty() }.joinToString(" · "), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            (c.lastError?.let { "Could not update: $it" } ?: c.warning?.let { "$it." })?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error) }
        }
        TextButton(change) { Text("Change") }
    }

/** Adds a calendar ([c] is null) or changes one. It stays open until the link has worked. */
@Composable
private fun CalendarDialog(c: Calendar?, several: Boolean, close: () -> Unit, saved: (String) -> Unit, remove: () -> Unit) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val added = c?.id == "added"
    var link by remember { mutableStateOf("") }
    var name by remember { mutableStateOf(c?.name.orEmpty()) }
    var colour by remember { mutableStateOf(c?.colour.orEmpty()) }
    var mine by remember { mutableStateOf(c?.mine ?: true) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var removing by remember { mutableStateOf(false) }
    val save: () -> Unit = {
        scope.launch {
            busy = true
            error = attempt {
                if (c == null) Core.addCalendar(ctx, link.trim(), name.trim())
                else Core.setCalendar(ctx, c.copy(name = name.trim(), colour = colour, mine = mine), link.trim())
            }
            busy = false
            if (error == null) saved(if (c == null) "Calendar added." else "Saved.")
        }
    }
    if (removing) return AlertDialog(
        close, { TextButton(remove) { Text("Remove") } },
        dismissButton = { TextButton({ removing = false }) { Text("Cancel") } },
        title = { Text("Remove ${c!!.name}?") }, text = { Text("Its timetable is removed from this phone. You need the link to add it again.") },
    )
    AlertDialog(
        close, { TextButton(save, enabled = !busy && if (c == null) link.isNotBlank() else name.isNotBlank()) { Text(if (c == null) "Add" else "Save") } },
        dismissButton = { TextButton(close) { Text("Cancel") } },
        title = { Text(if (c == null) "Add calendar" else if (added) c.name else "Change calendar") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                if (!added) {
                    OutlinedTextField(link, { link = it }, Modifier.fillMaxWidth(), label = { Text(if (c == null) "Calendar link" else "New link (empty keeps the old one)") }, placeholder = { Text("https://… or webcal://…") }, maxLines = 3,
                        // The link is like a password: the keyboard should not correct or suggest it.
                        keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Uri))
                    OutlinedTextField(name, { name = it }, Modifier.fillMaxWidth().padding(top = 8.dp), label = { Text(if (c == null) "Name (optional)" else "Name") }, placeholder = { Text("For example Turku AMK") }, singleLine = true)
                }
                // A new calendar gets a free colour by itself. With a single calendar there is nothing to tell apart.
                if (c != null && (several || colour.isNotEmpty() || !mine)) {
                    Text("Colour", Modifier.padding(top = 16.dp, bottom = 4.dp))
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        (listOf("") + CalendarColours.keys).forEach { n ->
                            FilterChip(colour == n, { colour = n }, { Text(n.ifEmpty { "none" }.replaceFirstChar(Char::uppercase)) }, leadingIcon = calendarColour(n)?.let { col ->
                                { Box(Modifier.size(14.dp).background(col, CircleShape)) }
                            })
                        }
                    }
                    SwitchRow("My classes", mine) { mine = it }
                }
                if (busy) LinearProgressIndicator(Modifier.fillMaxWidth().padding(top = 12.dp))
                error?.let { Text(it, Modifier.padding(top = 12.dp), color = MaterialTheme.colorScheme.error) }
                if (c != null && !added) TextButton({ removing = true }, enabled = !busy) { Text("Remove this calendar", color = MaterialTheme.colorScheme.error) }
            }
        },
    )
}

@Composable
private fun NoticeSettings(agenda: Agenda?) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    var remind by remember { mutableStateOf(Notices.remind(ctx)) }
    var minutes by remember { mutableStateOf(Notices.minutes(ctx)) }
    var changes by remember { mutableStateOf(Notices.changes(ctx)) }
    var allowed by remember { mutableStateOf(Notices.allowed(ctx)) }
    val owner = LocalLifecycleOwner.current
    var exact by remember { mutableStateOf(Alarms.exact(ctx)) }
    LaunchedEffect(owner) { owner.lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) { allowed = Notices.allowed(ctx); exact = Alarms.exact(ctx) } }
    // Sets the alarm again, or removes it.
    val apply: () -> Unit = { agenda?.let { a -> scope.launch { attempt { Notices.update(ctx, a) } } } }

    Section("Notifications")
    if (!allowed) {
        Text("Notifications are turned off for this app, so nothing below can be shown.", color = MaterialTheme.colorScheme.error)
        Button({
            ctx.startActivity(Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, ctx.packageName))
        }, Modifier.padding(vertical = 8.dp)) { Text("Allow notifications") }
    }
    SwitchRow("Before each class", remind) { remind = it; Notices.setRemind(ctx, it); apply() }
    if (remind) FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        listOf(5, 10, 15, 30, 60).forEach { m ->
            FilterChip(minutes == m, { minutes = m; Notices.setMinutes(ctx, m); apply() }, { Text("$m min") })
        }
    }
    // Only on Android 12, where this can be turned off.
    if (remind && !exact) {
        Text("Reminders may come late, because this phone doesn't let the app set exact alarms.", color = MaterialTheme.colorScheme.error)
        Button({ ctx.startActivity(Intent(Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM, "package:${ctx.packageName}".toUri())) }, Modifier.padding(vertical = 8.dp)) { Text("Allow exact alarms") }
    }
    SwitchRow("When a class is moved, added or cancelled, or its room changes", changes) { changes = it; Notices.setChanges(ctx, it); apply() }
}

@Composable
private fun WeekSettings() {
    val ctx = LocalContext.current
    var days by remember { mutableIntStateOf(Week.days(ctx)) }
    var next by remember { mutableStateOf(Week.next(ctx)) }
    var weekend by remember { mutableStateOf(Week.weekend(ctx)) }
    var condense by remember { mutableStateOf(Week.condense(ctx)) }
    var sideways by remember { mutableStateOf(Week.sideways(ctx)) }
    Section("Week view")
    SwitchRow("Show the week when the phone is on its side", sideways) { sideways = it; Week.setSideways(ctx, it) }
    Text("Days to show, from today", style = MaterialTheme.typography.bodyMedium)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(2.dp)) {
        (1..7).forEach { n -> FilterChip(days == n, { days = n; Week.setDays(ctx, n) }, { Text("$n") }) }
    }
    SwitchRow("Open on the next classes when these days have none", next) { next = it; Week.setNext(ctx, it) }
    Text("Weekend days without classes", Modifier.padding(top = 8.dp), style = MaterialTheme.typography.bodyMedium)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        listOf(Week.LINE to "A thin line", Week.SHOW to "Like other days", Week.HIDE to "Hidden").forEach { (value, text) ->
            FilterChip(weekend == value, { weekend = value; Week.setWeekend(ctx, value) }, { Text(text) })
        }
    }
    Text("Free hours between classes, when the days are columns", Modifier.padding(top = 8.dp), style = MaterialTheme.typography.bodyMedium)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        listOf(true to "A narrow band", false to "Like other hours").forEach { (value, text) ->
            FilterChip(condense == value, { condense = value; Week.setCondense(ctx, value) }, { Text(text) })
        }
    }
}

@Composable
private fun SwitchRow(text: String, on: Boolean, set: (Boolean) -> Unit) =
    Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Text(text, Modifier.weight(1f))
        Switch(on, set)
    }

@Composable
private fun Section(title: String) =
    Text(title, Modifier.padding(top = 22.dp, bottom = 8.dp), color = MaterialTheme.colorScheme.primary, fontWeight = FontWeight.Bold)

@Composable
private fun InputDialog(title: String, hint: String, ok: String, close: () -> Unit, save: (String) -> Unit) {
    var text by remember { mutableStateOf("") }
    AlertDialog(
        close, { TextButton({ save(text.trim()) }, enabled = text.isNotBlank()) { Text(ok) } },
        dismissButton = { TextButton(close) { Text("Cancel") } },
        title = { Text(title) },
        text = { OutlinedTextField(text, { text = it }, Modifier.fillMaxWidth(), placeholder = { Text(hint) }, maxLines = 4) },
    )
}

@Composable
private fun PasteDialog(close: () -> Unit, save: (String, String) -> Unit) {
    var name by remember { mutableStateOf("") }
    var text by remember { mutableStateOf("") }
    AlertDialog(
        close, { TextButton({ save(name.trim(), text) }, enabled = name.isNotBlank() && text.isNotBlank()) { Text("Add") } },
        dismissButton = { TextButton(close) { Text("Cancel") } },
        title = { Text("Paste timetable") },
        text = {
            Column {
                OutlinedTextField(name, { name = it }, Modifier.fillMaxWidth(), label = { Text("Course name") }, singleLine = true)
                OutlinedTextField(text, { text = it }, Modifier.fillMaxWidth().padding(top = 8.dp), label = { Text("One class per line") }, placeholder = { Text("tis 01.09.2026 08:15-09:45 AUR-C104, Aurum") }, minLines = 4, maxLines = 8)
            }
        },
    )
}

@Composable
private fun CourseDialog(close: () -> Unit, add: (String, Offering) -> Unit) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    var link by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var found by remember { mutableStateOf<List<Offering>?>(null) }
    AlertDialog(
        close,
        {
            TextButton({
                scope.launch { busy = true; found = null; error = attempt { found = Core.offerings(ctx, link.trim()) }; busy = false }
            }, enabled = link.isNotBlank() && !busy) { Text("Find") }
        },
        dismissButton = { TextButton(close) { Text("Cancel") } },
        title = { Text("Course link") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                OutlinedTextField(link, { link = it }, Modifier.fillMaxWidth(), label = { Text("University of Turku or Åbo Akademi course link") }, maxLines = 3)
                if (busy) LinearProgressIndicator(Modifier.fillMaxWidth().padding(top = 12.dp))
                error?.let { Text(it, Modifier.padding(top = 12.dp), color = MaterialTheme.colorScheme.error) }
                found?.let { list ->
                    val usable = list.filter { it.upcoming > 0 }
                    Text(if (usable.isEmpty()) "No upcoming class times are published for this course. If you have them from somewhere else, use Paste timetable." else "Choose the one you attend:", Modifier.padding(top = 12.dp))
                    usable.forEach { o ->
                        Column(Modifier.fillMaxWidth().clickable { add(link.trim(), o) }.padding(vertical = 10.dp)) {
                            Text(listOf(o.code, o.name).filter { it.isNotEmpty() }.joinToString(" · "))
                            Text("${o.university} · ${if (o.upcoming == 1) "1 class" else "${o.upcoming} classes"} to come", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                }
            }
        },
    )
}

/** Runs [block]; returns what went wrong, as a sentence, or null. */
internal suspend fun attempt(block: suspend () -> Unit): String? = try {
    block(); null
} catch (e: CoreError) {
    e.message?.replaceFirstChar(Char::uppercase)
}

private fun updated(ts: Long): String {
    val t = Instant.ofEpochSecond(ts).atZone(ZoneId.systemDefault())
    return t.format(DateTimeFormatter.ofPattern(if (t.toLocalDate() == LocalDate.now()) "HH:mm" else "d.M. HH:mm"))
}
