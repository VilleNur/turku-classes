package fi.todayclasses

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.launch
import java.time.LocalDate

/** Everything that is known about one class, and what can be done to it. [low]: on a phone on its side, where there is no height for three buttons. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ClassDetails(day: String, i: Item, several: Boolean, low: Boolean, close: () -> Unit, mark: () -> Unit, hideClass: () -> Unit, hideCourse: () -> Unit) {
    val facts = listOf(
        "Changed in the last week" to i.change,
        "Day" to day,
        "Time" to if (i.allDay) "All day" else "${i.start}–${i.end}",
        "Room" to i.location,
        "Calendar" to if (several) i.calendars.joinToString(" + ") else "",
        "Description" to i.description,
    ).filter { it.second.isNotBlank() }
    ModalBottomSheet(close, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(24.dp, 0.dp, 24.dp, 24.dp), Arrangement.spacedBy(12.dp)) {
            // The texts can be copied.
            SelectionContainer {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text(i.fullName, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
                    facts.forEach { (label, text) ->
                        Column {
                            Text(label, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            Text(text, style = MaterialTheme.typography.bodyLarge)
                        }
                    }
                }
            }
            val buttons = @Composable { m: Modifier ->
                val space = if (low) PaddingValues(10.dp, 8.dp) else ButtonDefaults.ContentPadding
                FilledTonalButton(mark, m, contentPadding = space) { Text(if (i.important) "Remove the important mark" else "★ Mark as important", textAlign = TextAlign.Center) }
                // No use while the whole course is hidden.
                if (i.classHidden || !i.courseHidden) OutlinedButton(hideClass, m, contentPadding = space) { Text(if (i.classHidden) "Show this class again" else "Hide this class", textAlign = TextAlign.Center) }
                OutlinedButton(hideCourse, m, contentPadding = space) { Text(if (i.courseHidden) "Show the whole course again" else "Hide the whole course", textAlign = TextAlign.Center) }
            }
            if (low) Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), Arrangement.spacedBy(8.dp)) { buttons(Modifier.weight(1f).fillMaxHeight()) }
            else Column(Modifier.fillMaxWidth().padding(top = 4.dp)) { buttons(Modifier.fillMaxWidth()) }
        }
    }
}

/** Every hidden course and class. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun HiddenScreen(close: () -> Unit) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val agenda by Core.agenda.collectAsStateWithLifecycle()
    var problem by remember { mutableStateOf<String?>(null) }
    fun show(h: HiddenEntry) {
        scope.launch {
            problem = attempt {
                if (h.course) Core.hideCourse(ctx, h.title, h.calendarIds, false) else Core.hideClass(ctx, h.title, h.startTs, false)
                reload(ctx, offline = true)
            }
        }
    }
    Scaffold(topBar = { TopAppBar(title = { Text("Hidden") }, actions = { TextButton(close) { Text("Done") } }) }) { pad ->
        LazyColumn(Modifier.padding(pad).fillMaxSize(), contentPadding = PaddingValues(16.dp, 4.dp, 16.dp, 32.dp)) {
            problem?.let { item { Text(it, Modifier.padding(vertical = 8.dp), color = MaterialTheme.colorScheme.error) } }
            if (agenda?.hidden?.isEmpty() == true) item { Text("Nothing is hidden.", color = MaterialTheme.colorScheme.onSurfaceVariant) }
            items(agenda?.hidden.orEmpty()) { h ->
                Row(Modifier.fillMaxWidth().padding(vertical = 6.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text(h.title)
                        Text(h.text(LocalDate.now().year), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                    TextButton({ show(h) }, Modifier.semantics { contentDescription = "Show again: ${h.title}" }) { Text("Show again") }
                }
            }
        }
    }
}
