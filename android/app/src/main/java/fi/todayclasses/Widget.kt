package fi.todayclasses

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.glance.GlanceId
import androidx.glance.GlanceModifier
import androidx.glance.GlanceTheme
import androidx.glance.action.actionStartActivity
import androidx.glance.action.clickable
import androidx.glance.appwidget.GlanceAppWidget
import androidx.glance.appwidget.GlanceAppWidgetReceiver
import androidx.glance.appwidget.components.Scaffold
import androidx.glance.appwidget.cornerRadius
import androidx.glance.appwidget.lazy.LazyColumn
import androidx.glance.appwidget.lazy.items
import androidx.glance.appwidget.provideContent
import androidx.glance.background
import androidx.glance.color.ColorProvider
import androidx.glance.layout.Alignment
import androidx.glance.layout.Box
import androidx.glance.layout.Column
import androidx.glance.layout.Row
import androidx.glance.layout.fillMaxSize
import androidx.glance.layout.fillMaxWidth
import androidx.glance.layout.height
import androidx.glance.layout.padding
import androidx.glance.layout.size
import androidx.glance.layout.width
import androidx.glance.semantics.contentDescription
import androidx.glance.semantics.semantics
import androidx.glance.text.FontWeight
import androidx.glance.text.Text
import androidx.glance.text.TextDecoration
import androidx.glance.text.TextStyle
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

class ClassesWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget = ClassesWidget()
    override fun onEnabled(context: Context) {
        super.onEnabled(context)
        Updates.schedule(context)
        context.sendBroadcast(android.content.Intent(context, TickReceiver::class.java))
    }
}

/** A week or more ahead; the same amber as on the computer. */
private val farColor = ColorProvider(day = FarLight, night = FarDark)
private val changeColor = ColorProvider(day = ChangeLight, night = ChangeDark)

class ClassesWidget : GlanceAppWidget() {
    override suspend fun provideGlance(context: Context, id: GlanceId) {
        runCatching { Core.loadAgenda(context, offline = true) }
        provideContent {
            val a by Core.agenda.collectAsState()
            GlanceTheme { Content(a) }
        }
    }

    @Composable
    private fun Content(a: Agenda?) {
        val open = actionStartActivity<MainActivity>()
        Scaffold(modifier = GlanceModifier.clickable(open), horizontalPadding = 14.dp) {
            val message = when {
                a == null -> "Loading…"
                a.needsSetup -> "Tap to add your timetable"
                a.days.isEmpty() -> "No upcoming classes"
                else -> null
            }
            // A failed update shows nowhere else on the home screen.
            val updated = a?.lastSuccess?.takeIf { Updates.old(it, System.currentTimeMillis() / 1000) }
                ?.let { "Updated " + DateTimeFormatter.ofPattern("d.M.").format(Instant.ofEpochSecond(it).atZone(ZoneId.systemDefault())) }
            if (message != null) {
                Box(GlanceModifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    Text(listOfNotNull(message, updated).joinToString("\n"), style = TextStyle(color = GlanceTheme.colors.onSurfaceVariant, fontSize = 14.sp))
                }
            } else {
                val rows: List<Pair<Day, Item?>> = a!!.days.flatMap { d -> listOf(d to null) + d.items.map { d to it } }
                LazyColumn(GlanceModifier.fillMaxSize().padding(top = 10.dp, bottom = 6.dp)) {
                    if (updated != null) item {
                        Box(GlanceModifier.fillMaxWidth().clickable(open)) { Text(updated, maxLines = 1, style = TextStyle(color = GlanceTheme.colors.error, fontSize = 12.sp)) }
                    }
                    items(rows) { (d, i) ->
                        Box(GlanceModifier.fillMaxWidth().clickable(open)) {
                            if (i == null) Heading(d) else ClassRow(i, d.far, a.showBars)
                        }
                    }
                }
            }
        }
    }

    @Composable
    private fun Heading(d: Day) = Text(
        d.heading, maxLines = 1, modifier = GlanceModifier.padding(top = 4.dp, bottom = 2.dp),
        style = TextStyle(color = if (d.far) farColor else GlanceTheme.colors.primary, fontSize = 14.sp, fontWeight = FontWeight.Bold),
    )

    @Composable
    private fun ClassRow(i: Item, far: Boolean, bars: Boolean) {
        val base = GlanceModifier.fillMaxWidth().padding(horizontal = if (i.ongoing && i.mine) 6.dp else 0.dp, vertical = 4.dp)
        val colors = GlanceTheme.colors
        val on = i.ongoing && i.mine
        // Others' classes are only shown, in lighter text.
        val text = when { on -> colors.onPrimaryContainer; i.cancelled || !i.mine -> colors.outline; else -> colors.onSurface }
        Row(if (on) base.background(colors.primaryContainer).cornerRadius(8.dp) else base) {
            if (bars) Column(GlanceModifier.width(10.dp)) {
                i.colours.mapNotNull(CalendarColours::get).forEach { (light, dark) ->
                    Box(GlanceModifier.width(4.dp).height((32 / i.colours.size).dp).background(ColorProvider(day = light, night = dark))) {}
                }
            }
            Text(i.time, maxLines = 1, modifier = GlanceModifier.width(88.dp), style = TextStyle(color = if (on || !i.mine) text else if (far) farColor else colors.primary, fontSize = 13.sp))
            Column(GlanceModifier.defaultWeight()) {
                Text(
                    i.starred, maxLines = 2,
                    style = TextStyle(color = text, fontSize = 13.sp, fontWeight = if (i.important) FontWeight.Bold else null, textDecoration = if (i.cancelled) TextDecoration.LineThrough else TextDecoration.None),
                )
                if (i.room.isNotEmpty())
                    Text(i.room, maxLines = 1, style = TextStyle(color = if (on || !i.mine) text else colors.onSurfaceVariant, fontSize = 12.sp))
            }
            if (i.change.isNotEmpty()) Box(GlanceModifier.padding(start = 6.dp, top = 5.dp)) {
                Box(GlanceModifier.size(7.dp).cornerRadius(4.dp).background(changeColor).semantics { contentDescription = "Changed in the last week" }) {}
            }
        }
    }
}
