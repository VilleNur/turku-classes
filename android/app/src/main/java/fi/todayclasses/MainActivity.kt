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
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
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
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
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
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        Updates.schedule(this)
        setContent {
            val colors = if (isSystemInDarkTheme()) dynamicDarkColorScheme(this) else dynamicLightColorScheme(this)
            MaterialTheme(colors) { App() }
        }
    }
}

@Composable
private fun dayColor(far: Boolean) = when {
    !far -> MaterialTheme.colorScheme.primary
    isSystemInDarkTheme() -> FarDark
    else -> FarLight
}

@Composable
private fun calendarColour(name: String): Color? = CalendarColours[name]?.let { (light, dark) -> if (isSystemInDarkTheme()) dark else light }

private suspend fun reload(ctx: Context, offline: Boolean = false) = Updates.redraw(ctx, Core.loadAgenda(ctx, offline))

@Composable
private fun App() {
    var settings by rememberSaveable { mutableStateOf(false) }
    BackHandler(settings) { settings = false }
    if (settings) SettingsScreen { settings = false } else AgendaScreen { settings = true }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun AgendaScreen(openSettings: () -> Unit) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val agenda by Core.agenda.collectAsStateWithLifecycle()
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    // Saved timetable at once, then a download if it is due; re-read every 30 s while visible.
    val owner = LocalLifecycleOwner.current
    LaunchedEffect(owner) {
        owner.lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            error = attempt { reload(ctx, offline = true) }
            while (true) {
                error = attempt { reload(ctx) }
                delay(30_000)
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
            error = attempt { Core.forceRefresh(ctx); reload(ctx, offline = true) }
            busy = false
        }
    }

    Scaffold(
        topBar = {
            TopAppBar(
                title = {
                    Column {
                        Text("Turku Classes")
                        val a = agenda
                        val sub = when {
                            error != null -> null
                            a?.lastError != null -> "Could not update: ${a.lastError}"
                            a?.warning != null -> "${a.warning}."
                            a?.lastSuccess != null -> "Updated ${updated(a.lastSuccess)}"
                            else -> null
                        }
                        if (sub != null) Text(sub, style = MaterialTheme.typography.bodySmall, color = if (a?.lastError != null || a?.warning != null) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 2)
                    }
                },
                actions = { TextButton(onClick = openSettings) { Text("Settings") } },
            )
        },
    ) { pad ->
        PullToRefreshBox(busy, { if (agenda?.hasUrl == true) refresh() }, Modifier.padding(pad).fillMaxSize()) {
            val a = agenda
            when {
                error != null -> Message("Something went wrong", error!!)
                a == null -> Box(Modifier.fillMaxSize(), Alignment.Center) { CircularProgressIndicator() }
                a.needsSetup -> Message("Add your timetable", "Paste your calendar link in the settings, or add single courses there.") {
                    Button(openSettings) { Text("Open settings") }
                }
                a.days.isEmpty() -> Message("No upcoming classes", "Enjoy the free time.")
                else -> LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(16.dp, 4.dp, 16.dp, 32.dp)) {
                    a.days.forEach { d ->
                        item(d.heading) {
                            Text(d.heading, Modifier.padding(top = 18.dp, bottom = 6.dp), color = dayColor(d.far), fontWeight = FontWeight.Bold, style = MaterialTheme.typography.titleMedium)
                        }
                        items(d.items) { ClassRow(it, d.far, a.showBars, a.several) }
                    }
                }
            }
        }
    }
}

@Composable
private fun ClassRow(i: Item, far: Boolean, bars: Boolean, several: Boolean) {
    var open by remember { mutableStateOf(false) }
    val c = MaterialTheme.colorScheme
    val on = i.ongoing && i.mine
    val text = when { on -> c.onPrimaryContainer; i.cancelled -> c.outline; else -> c.onSurface }
    // What a tap shows: whose class it is, the full room and the description.
    val more = listOf(if (several) i.calendars.joinToString(" + ") else "", if (i.location != i.room) i.location else "", i.description).filter { it.isNotBlank() }.joinToString("\n")
    var m = Modifier.fillMaxWidth().height(IntrinsicSize.Min)
    if (on) m = m.background(c.primaryContainer, RoundedCornerShape(12.dp))
    if (more.isNotEmpty()) m = m.clickable { open = !open }
    // Others' classes are only shown, in lighter text.
    val fade = Modifier.alpha(if (i.mine) 1f else 0.6f)
    Row(m.padding(horizontal = if (on) 12.dp else 0.dp, vertical = 9.dp)) {
        if (bars) Column(Modifier.padding(end = 10.dp).width(4.dp).fillMaxHeight().clip(RoundedCornerShape(2.dp))) {
            i.colours.forEach { Box(Modifier.weight(1f).fillMaxWidth().background(calendarColour(it) ?: Color.Transparent)) }
        }
        Text(i.time, fade.width(108.dp), color = if (on) text else dayColor(far), style = MaterialTheme.typography.bodyLarge.merge(TextStyle(fontFeatureSettings = "tnum")))
        Column(fade.weight(1f)) {
            Text(i.title + if (i.cancelled) "  (cancelled)" else "", color = text, style = MaterialTheme.typography.bodyLarge, textDecoration = if (i.cancelled) TextDecoration.LineThrough else null)
            if (i.room.isNotEmpty()) Text(i.room, color = if (on) text else c.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
            if (open) Text(more, Modifier.padding(top = 6.dp), color = text, style = MaterialTheme.typography.bodyMedium)
            if (i.ongoing) {
                val now = System.currentTimeMillis() / 1000
                LinearProgressIndicator({ i.progress(now) }, Modifier.fillMaxWidth().padding(top = 8.dp))
            }
        }
    }
}

@Composable
private fun Message(title: String, text: String, action: @Composable () -> Unit = {}) {
    // Scrollable, so pulling down to refresh also works here.
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(32.dp), Arrangement.Center, Alignment.CenterHorizontally) {
        Text(title, style = MaterialTheme.typography.titleLarge)
        Text(text, Modifier.padding(vertical = 12.dp), color = MaterialTheme.colorScheme.onSurfaceVariant, textAlign = TextAlign.Center)
        action()
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SettingsScreen(close: () -> Unit) {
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
                    Button({ dialog = "calendar" }, Modifier.padding(top = 8.dp), enabled = !busy) { Text("Add link") }
                } else {
                    calendars.forEach { c -> CalendarRow(c, several) { dialog = "calendar ${c.id}" } }
                    if (several && agenda!!.courses.any { it.addedId != null }) CalendarRow(agenda!!.added, true) { dialog = "calendar added" }
                    if (several) Text("Reminders use only the calendars marked as My classes. The others are just shown, in lighter text.", Modifier.padding(vertical = 6.dp), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                    if (calendars.size < agenda!!.maxCalendars) FilledTonalButton({ dialog = "calendar" }, Modifier.padding(top = 4.dp), enabled = !busy) { Text("Add another calendar") }
                }
                Section("Add a single course")
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilledTonalButton({ dialog = "course" }) { Text("From a course page") }
                    FilledTonalButton({ dialog = "paste" }) { Text("Paste times") }
                }
                NoticeSettings(agenda)
                Section("Other devices")
                Text("Copy your hidden and added courses to the computer or another phone, or bring them here.", Modifier.padding(bottom = 8.dp), color = MaterialTheme.colorScheme.onSurfaceVariant)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilledTonalButton({
                        act("Code copied. Paste it in the course settings on the other device.") {
                            ctx.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("Turku Classes", Core.exportCode(ctx)))
                        }
                    }, enabled = !busy) { Text("Copy code") }
                    FilledTonalButton({ dialog = "code" }, enabled = !busy) { Text("Paste code") }
                }
                Section("Home screen widget")
                FilledTonalButton({
                    val m = ctx.getSystemService(AppWidgetManager::class.java)
                    if (!m.requestPinAppWidget(ComponentName(ctx, ClassesWidgetReceiver::class.java), null, null))
                        message = "Add it by holding down on an empty part of the home screen and choosing Widgets."
                }) { Text("Add widget") }
                Section("Courses")
                if (agenda?.courses.isNullOrEmpty()) Text("No courses yet.", color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            items(agenda?.courses.orEmpty(), key = { it.calendar + "|" + it.title }) { c ->
                Row(Modifier.fillMaxWidth().padding(vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text(c.title, color = if (c.hidden) MaterialTheme.colorScheme.outline else MaterialTheme.colorScheme.onSurface)
                        val origin = when (c.origin) { "pasted" -> " · pasted"; "link" -> " · from a course page"; else -> if (agenda!!.calendars.size > 1) " · ${c.calendarName}" else "" }
                        Text("${c.sessions} left$origin" + if (c.hidden) " · hidden" else "", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                    c.addedId?.let { id -> TextButton({ act("Deleted ${c.title}.") { Core.remove(ctx, id) } }, enabled = !busy) { Text("Delete") } }
                    Switch(!c.hidden, { on -> act { Core.setHidden(ctx, c, !on) } }, enabled = !busy)
                }
            }
            item {
                Section("About")
                val version = remember { ctx.packageManager.getPackageInfo(ctx.packageName, 0).versionName }
                Text("Turku Classes $version. An unofficial app, not made or checked by the universities.", color = MaterialTheme.colorScheme.onSurfaceVariant)
                TextButton({ dialog = "licences" }) { Text("Licences") }
            }
        }
        }
    }

    val closeDialog = { dialog = "" }
    when (dialog) {
        "code" -> InputDialog("Code from another device", "{\"todayclasses\":1,…", closeDialog) { code ->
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
            val about = listOf(if (!several) "" else if (c.mine) "My classes" else "Only shown", c.host, if (c.host.isEmpty()) "" else "${c.sessions} classes ahead")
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
        title = { Text(if (c == null) "Add a calendar" else if (added) c.name else "Change calendar") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                if (!added) {
                    OutlinedTextField(link, { link = it }, Modifier.fillMaxWidth(), label = { Text(if (c == null) "Calendar link" else "New link (empty keeps the old)") }, placeholder = { Text("https://… or webcal://…") }, maxLines = 3,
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
    SwitchRow("Remind me before class", remind) { remind = it; Notices.setRemind(ctx, it); apply() }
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
    SwitchRow("Tell me when classes are moved, added or cancelled", changes) { changes = it; Notices.setChanges(ctx, it); apply() }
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
private fun InputDialog(title: String, hint: String, close: () -> Unit, save: (String) -> Unit) {
    var text by remember { mutableStateOf("") }
    AlertDialog(
        close, { TextButton({ save(text.trim()) }, enabled = text.isNotBlank()) { Text("Save") } },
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
        title = { Text("Paste class times") },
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
        title = { Text("Course page") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                OutlinedTextField(link, { link = it }, Modifier.fillMaxWidth(), label = { Text("University of Turku or Åbo Akademi course link") }, maxLines = 3)
                if (busy) LinearProgressIndicator(Modifier.fillMaxWidth().padding(top = 12.dp))
                error?.let { Text(it, Modifier.padding(top = 12.dp), color = MaterialTheme.colorScheme.error) }
                found?.let { list ->
                    val usable = list.filter { it.upcoming > 0 }
                    Text(if (usable.isEmpty()) "No upcoming classes are published for this course." else "Tap the one you attend:", Modifier.padding(top = 12.dp))
                    usable.forEach { o ->
                        Column(Modifier.fillMaxWidth().clickable { add(link.trim(), o) }.padding(vertical = 10.dp)) {
                            Text(listOf(o.code, o.name).filter { it.isNotEmpty() }.joinToString(" · "))
                            Text("${o.university} · ${o.upcoming} classes to come", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                }
            }
        },
    )
}

/** Runs [block]; returns what went wrong, or null. */
private suspend fun attempt(block: suspend () -> Unit): String? = try {
    block(); null
} catch (e: CoreError) {
    e.message
}

private fun updated(ts: Long): String {
    val t = Instant.ofEpochSecond(ts).atZone(ZoneId.systemDefault())
    return t.format(DateTimeFormatter.ofPattern(if (t.toLocalDate() == LocalDate.now()) "HH:mm" else "d.M. HH:mm"))
}
