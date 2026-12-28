package fi.todayclasses

import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import androidx.core.content.edit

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

    /** Shows what is due now, then sets the alarm for the next reminder. */
    suspend fun update(ctx: Context, a: Agenda) {
        if (allowed(ctx)) {
            manager(ctx).createNotificationChannels(listOf(
                NotificationChannel(REMINDERS, "Reminders before class", NotificationManager.IMPORTANCE_HIGH),
                NotificationChannel(CHANGES, "Timetable changes", NotificationManager.IMPORTANCE_DEFAULT),
            ))
            if (remind(ctx)) showDue(ctx, a)
            if (changes(ctx)) Core.takeChanges(ctx).forEach { (title, text) ->
                show(ctx, "change|$title|$text", CHANGES, title, text)
            }
        }
        schedule(ctx, a)
    }

    private fun classes(a: Agenda) = a.mine.filter { !it.allDay && !it.cancelled }

    private fun showDue(ctx: Context, a: Agenda) {
        val now = System.currentTimeMillis() / 1000
        val sent = prefs(ctx).getStringSet("sent", emptySet())!!
        val due = classes(a).filter { it.startTs > now && it.startTs - now <= minutes(ctx) * 60 }
        val fresh = due.filter { key(it) !in sent }
        fresh.forEach { i ->
            val text = "${i.start}–${i.end}" + if (i.room.isEmpty()) "" else " · ${i.room}"
            // Goes away by itself a while after the class has started.
            show(ctx, key(i), REMINDERS, "${i.title} in ${(i.startTs - now + 59) / 60} min", text, until = i.startTs + 15 * 60)
        }
        if (fresh.isNotEmpty()) prefs(ctx).edit { putStringSet("sent", due.map(::key).toSet()) }
    }

    private fun key(i: Item) = "${i.startTs}|${i.title}"

    private fun show(ctx: Context, tag: String, channel: String, title: String, text: String, until: Long? = null) {
        val open = PendingIntent.getActivity(ctx, 0, Intent(ctx, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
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
        val alarms = ctx.getSystemService(AlarmManager::class.java)
        val pi = PendingIntent.getBroadcast(ctx, 1, Intent(ctx, TickReceiver::class.java), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val now = System.currentTimeMillis() / 1000
        val next = if (remind(ctx)) classes(a).map { it.startTs - minutes(ctx) * 60 }.filter { it > now }.minOrNull() else null
        // Unlike the widget's alarm, this one wakes a sleeping phone.
        if (next == null) alarms.cancel(pi) else alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, next * 1000, pi)
    }
}
