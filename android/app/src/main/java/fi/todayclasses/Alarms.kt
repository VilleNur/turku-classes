package fi.todayclasses

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.Context

/**
 * Alarms at an exact time. On Android 12 the user can forbid them, and setting one would then
 * crash the app. Since Android 13 a calendar app like this always may.
 */
object Alarms {
    private fun manager(ctx: Context) = ctx.getSystemService(AlarmManager::class.java)

    fun exact(ctx: Context) = manager(ctx).canScheduleExactAlarms()

    /** With [wake] also from a sleeping phone. Comes a little late if exact alarms are forbidden. */
    fun set(ctx: Context, seconds: Long, wake: Boolean, then: PendingIntent) {
        val m = manager(ctx)
        val at = seconds * 1000
        try {
            if (exact(ctx)) return if (wake) m.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, then) else m.setExact(AlarmManager.RTC, at, then)
        } catch (_: SecurityException) {
            // Forbidden just now.
        }
        if (wake) m.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, then) else m.set(AlarmManager.RTC, at, then)
    }

    fun cancel(ctx: Context, then: PendingIntent) = manager(ctx).cancel(then)
}
