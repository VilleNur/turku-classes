package fi.todayclasses

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import androidx.glance.appwidget.updateAll
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import java.time.LocalDate
import java.time.ZoneId
import java.util.concurrent.TimeUnit

/** Keeps the widget right: a download every 30 minutes, a redraw when a class starts or ends and at midnight, and the reminders. */
object Updates {
    /** Whether the timetable is so old that the widget should say so. */
    fun old(lastSuccess: Long?, now: Long) = lastSuccess != null && now - lastSuccess > 24 * 3600

    fun schedule(ctx: Context) {
        val work = PeriodicWorkRequestBuilder<RefreshWorker>(30, TimeUnit.MINUTES)
            .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
            .build()
        WorkManager.getInstance(ctx).enqueueUniquePeriodicWork("refresh", ExistingPeriodicWorkPolicy.KEEP, work)
    }

    suspend fun redraw(ctx: Context, a: Agenda) {
        ClassesWidget().updateAll(ctx)
        Notices.update(ctx, a)
        val now = System.currentTimeMillis() / 1000
        val midnight = LocalDate.now().plusDays(1).atStartOfDay(ZoneId.systemDefault()).toEpochSecond()
        val next = a.days.flatMap { it.items }.filter { !it.allDay }
            .flatMap { listOf(it.startTs, it.endTs) }.filter { it > now }.plus(midnight).min()
        val pi = PendingIntent.getBroadcast(ctx, 0, Intent(ctx, TickReceiver::class.java), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        // RTC does not wake a sleeping phone; the redraw then happens when it next wakes.
        Alarms.set(ctx, next + 1, wake = false, pi)
    }
}

class RefreshWorker(ctx: Context, params: WorkerParameters) : CoroutineWorker(ctx, params) {
    override suspend fun doWork(): Result = try {
        Updates.redraw(applicationContext, Core.loadAgenda(applicationContext, offline = false))
        Result.success()
    } catch (_: CoreError) {
        Result.retry()
    }
}

class TickReceiver : BroadcastReceiver() {
    override fun onReceive(ctx: Context, intent: Intent) {
        val pending = goAsync()
        CoroutineScope(Dispatchers.Default).launch {
            try {
                Updates.schedule(ctx)
                Updates.redraw(ctx, Core.loadAgenda(ctx, offline = true))
            } catch (_: CoreError) {
            } finally {
                pending.finish()
            }
        }
    }
}
