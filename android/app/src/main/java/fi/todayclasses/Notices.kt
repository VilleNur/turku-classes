package fi.todayclasses

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import androidx.core.content.edit
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/** Reminders before class, and notices when the timetable changed. */
object Notices {
    private const val REMINDERS = "reminders"
    private const val CHANGES = "changes"

    private fun prefs(ctx: Context) = ctx.getSharedPreferences("notices", Context.MODE_PRIVATE)
    fun remind(ctx: Context) = prefs(ctx).getBoolean("remind", true)
    fun minutes(ctx: Context) = prefs(ctx).getInt("minutes", 10)
    fun changes(ctx: Context) = prefs(ctx).getBoolean("changes", true)
    fun setRemind(ctx: Context, on: Boolean) = prefs(ctx).edit { putBoolean("remind", on) }
    fun setMinutes(ctx: Context, m: Int) = prefs(ctx).edit { putInt("minutes", m) }
    fun setChanges(ctx: Context, on: Boolean) = prefs(ctx).edit { putBoolean("changes", on) }

    private fun manager(ctx: Context) = ctx.getSystemService(NotificationManager::class.java)
    fun allowed(ctx: Context) = manager(ctx).areNotificationsEnabled()

    /** The app, its widget and the alarms may all want to at the same moment; one reminder is enough. */
    private val mutex = Mutex()

    /** Shows what is due now, then sets the alarm for the next reminder. */
    suspend fun update(ctx: Context, a: Agenda) = mutex.withLock {
        // First, so that nothing that goes wrong below can cost the next reminder.
        schedule(ctx, a)
        if (allowed(ctx)) {
            manager(ctx).createNotificationChannels(listOf(
                NotificationChannel(REMINDERS, "Reminders before class", NotificationManager.IMPORTANCE_HIGH),
                NotificationChannel(CHANGES, "Timetable changes", NotificationManager.IMPORTANCE_DEFAULT),
            ))
            takeBack(ctx, a)
            if (remind(ctx)) showDue(ctx, a)
            // Each change is given out once, so closing the app must not come between.
            if (changes(ctx)) withContext(NonCancellable) {
                Core.takeChanges(ctx).forEach { (title, text) -> show(ctx, "change|$title|$text", CHANGES, title, text) }
            }
        }
    }

    /** Removes reminders of classes that were meanwhile cancelled, moved, hidden or removed. */
    private fun takeBack(ctx: Context, a: Agenda) {
        val valid = Reminders.classes(a.mine).map(Reminders::key)
        manager(ctx).activeNotifications.filter { it.notification.channelId == REMINDERS && it.tag != null && it.tag !in valid }.forEach { manager(ctx).cancel(it.tag, it.id) }
    }

    private fun showDue(ctx: Context, a: Agenda) {
        val now = System.currentTimeMillis() / 1000
        val sent = prefs(ctx).getStringSet("sent", emptySet())!!
        val due = Reminders.due(a.mine, now, minutes(ctx))
        val fresh = due.filter { Reminders.key(it) !in sent }
        fresh.forEach { i ->
            val text = "${i.start}–${i.end}" + if (i.room.isEmpty()) "" else " · ${i.room}"
            // Goes away by itself a while after the class has started.
            show(ctx, Reminders.key(i), REMINDERS, "${i.short} in ${(i.startTs - now + 59) / 60} min", text, until = i.startTs + 15 * 60)
        }
        if (fresh.isNotEmpty()) prefs(ctx).edit { putStringSet("sent", due.map(Reminders::key).toSet()) }
    }

    private fun show(ctx: Context, tag: String, channel: String, title: String, text: String, until: Long? = null) {
        val app = Intent(ctx, MainActivity::class.java)
        // A reminder opens its class. Each needs an intent of its own, and extras alone don't make one different.
        if (channel == REMINDERS) app.setIdentifier(tag).putExtra(MainActivity.CLASS, tag)
        val open = PendingIntent.getActivity(ctx, 0, app, PendingIntent.FLAG_IMMUTABLE)
        val n = Notification.Builder(ctx, channel)
            .setSmallIcon(R.drawable.ic_notice)
            .setColor(0xFFE2600A.toInt())
            .setContentTitle(title)
            .setContentText(text)
            .setStyle(Notification.BigTextStyle().bigText(text))
            .setCategory(if (channel == REMINDERS) Notification.CATEGORY_REMINDER else Notification.CATEGORY_EVENT)
            .setContentIntent(open)
            .setAutoCancel(true)
        if (until != null) n.setTimeoutAfter(until * 1000 - System.currentTimeMillis())
        manager(ctx).notify(tag, 1, n.build())
    }

    private fun schedule(ctx: Context, a: Agenda) {
        val pi = PendingIntent.getBroadcast(ctx, 1, Intent(ctx, TickReceiver::class.java), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val now = System.currentTimeMillis() / 1000
        val next = if (remind(ctx)) Reminders.next(a.mine, now, minutes(ctx)) else null
        // Unlike the widget's alarm, this one wakes a sleeping phone.
        if (next == null) Alarms.cancel(ctx, pi) else Alarms.set(ctx, next, wake = true, pi)
    }
}
