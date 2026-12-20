// From a nudge to a notification: Google's services wake the receiver, the
// job fetches what is new from the NAS and shows it.
package io.github.soulinfernode.ncmanager.keystore

import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import java.util.UUID
import org.json.JSONObject

class PushReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != "com.google.android.c2dm.intent.RECEIVE") return
        // Google's services ask whether the nudge was taken.
        if (isOrderedBroadcast) resultCode = Activity.RESULT_OK
        intent.extras?.let { Google.received(context, it) }
        val nas = Nas(context)
        // The nudge itself says nothing, so nothing in it is looked at.
        if (nas.active && intent.getStringExtra("subtype") == "wp:${nas.channel}") FetchJob.start(context)
    }
}

class FetchJob : JobService() {
    override fun onStartJob(params: JobParameters): Boolean {
        running = true
        Thread {
            var again = false
            do {
                waiting = false
                try {
                    fetch()
                } catch (e: Nas.Unpaired) {
                    Nas(this).forget()
                } catch (e: Exception) {
                    // Not reachable from here: say so once, then keep trying.
                    again = true
                    tries++
                    if (tries == 3) Notices(this).unreachable()
                }
            } while (waiting && !again)
            running = false
            jobFinished(params, again)
        }.start()
        return true
    }

    override fun onStopJob(params: JobParameters): Boolean {
        running = false
        return true
    }

    /** The request in flight ends by itself; the next try uses the new one. */
    override fun onNetworkChanged(params: JobParameters) = Unit

    private fun fetch() {
        val nas = Nas(this)
        if (!nas.active) return
        val list = nas.messages()
        tries = 0
        val notices = Notices(this)
        notices.reachable()
        for (i in 0 until list.length()) {
            val message = list.getJSONObject(i)
            notices.show(message)
            nas.after = maxOf(nas.after, message.getLong("id"))
        }
    }

    companion object {
        private const val ID = 4711
        @Volatile private var running = false
        /** A nudge came while the job was asking. */
        @Volatile private var waiting = false
        @Volatile private var tries = 0

        fun start(context: Context) {
            if (running) {
                waiting = true
                return
            }
            running = true
            val job = JobInfo.Builder(ID, ComponentName(context, FetchJob::class.java))
                .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                .setBackoffCriteria(30_000, JobInfo.BACKOFF_POLICY_EXPONENTIAL)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) job.setExpedited(true)
            val scheduler = context.getSystemService(JobScheduler::class.java)
            if (scheduler.schedule(job.build()) != JobScheduler.RESULT_SUCCESS) {
                // Out of expedited time for today: as a normal job.
                val plain = JobInfo.Builder(ID, ComponentName(context, FetchJob::class.java))
                    .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY).setOverrideDeadline(0)
                scheduler.schedule(plain.build())
            }
        }
    }
}

/**
 * Looks once, a little after messages were switched on, whether the sign-up
 * holds. When the app was removed and installed again shortly before, Google
 * tidies up the old sign-up with a delay and takes the new one along: the
 * device would stay silent without anybody noticing.
 */
class CheckJob : JobService() {
    override fun onStartJob(params: JobParameters): Boolean {
        Thread {
            val nas = Nas(this)
            val again = try {
                if (!nas.active) false else if (nas.nudged()) {
                    nas.checks = 0
                    // A message may have been lost with the old sign-up.
                    FetchJob.start(this)
                    false
                } else {
                    signUpAgain(nas) { jobFinished(params, false) }
                    return@Thread
                }
            } catch (e: Nas.Unpaired) {
                nas.forget()
                false
            } catch (e: Exception) {
                nas.checks--
                nas.checks > 0
            }
            jobFinished(params, again)
        }.start()
        return true
    }

    private fun signUpAgain(nas: Nas, done: () -> Unit) {
        val key = nas.key
        val old = nas.channel
        if (key == null || old == null) return done()
        val channel = UUID.randomUUID().toString()
        Google.subscribe(this, key, channel) { token ->
            Thread {
                // Switched off meanwhile: then it stays off.
                synchronized(Nas.CHANGE) {
                    if (token != null && nas.active && nas.channel == old) try {
                        nas.signUp(token)
                        nas.subscribed(key, channel)
                        FetchJob.start(this)
                    } catch (e: Exception) {
                        // The next check or start of the app does it.
                    }
                }
                nas.checks--
                if (nas.checks > 0) schedule(this)
                done()
            }.start()
        }
    }

    override fun onStopJob(params: JobParameters) = true

    override fun onNetworkChanged(params: JobParameters) = Unit

    companion object {
        private const val ID = 4712
        private const val AFTER_MS = 120_000L

        /** Messages were switched on: look in two minutes. */
        fun start(context: Context) {
            Nas(context).checks = 4
            schedule(context)
        }

        private fun schedule(context: Context) {
            val job = JobInfo.Builder(ID, ComponentName(context, CheckJob::class.java))
                .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                .setMinimumLatency(AFTER_MS)
                .setBackoffCriteria(AFTER_MS, JobInfo.BACKOFF_POLICY_EXPONENTIAL)
            context.getSystemService(JobScheduler::class.java).schedule(job.build())
        }

        fun stop(context: Context) = context.getSystemService(JobScheduler::class.java).cancel(ID)
    }
}

internal class Notices(private val context: Context) {
    private val manager = context.getSystemService(NotificationManager::class.java)

    private fun post(id: Int, title: String, text: String) {
        val channel = NotificationChannel("messages", context.getString(R.string.ncm_channel), NotificationManager.IMPORTANCE_DEFAULT)
        channel.description = context.getString(R.string.ncm_channel_about)
        manager.createNotificationChannel(channel)
        val open = context.packageManager.getLaunchIntentForPackage(context.packageName)
            ?.let { PendingIntent.getActivity(context, 0, it, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT) }
        manager.notify(
            id,
            Notification.Builder(context, "messages")
                .setSmallIcon(R.drawable.ic_ncm_message)
                .setColor(0xFF2160CC.toInt())
                .setContentTitle(title)
                .setContentText(text)
                .setStyle(Notification.BigTextStyle().bigText(text))
                .setContentIntent(open)
                .setAutoCancel(true)
                // What it is about is not for the lock screen.
                .setVisibility(Notification.VISIBILITY_PRIVATE)
                .build()
        )
    }

    fun show(message: JSONObject) {
        val names = message.optJSONArray("names")?.let { a -> (0 until a.length()).joinToString(", ") { a.getString(it) } }.orEmpty()
        val count = message.optInt("count")
        val text = { id: Int -> context.getString(id) }
        val (title, body) = when (message.optString("kind")) {
            "problems_found" ->
                context.resources.getQuantityString(R.plurals.ncm_problems, count, names, count) to text(R.string.ncm_problems_text)
            "backup_failed" -> context.getString(R.string.ncm_backup, names) to text(R.string.ncm_backup_text)
            "test" -> text(R.string.ncm_test) to text(R.string.ncm_test_text)
            // A kind of a newer NAS.
            else -> text(R.string.ncm_other) to text(R.string.ncm_other_text)
        }
        post(1000 + (message.getLong("id") % 1_000_000).toInt(), title, body)
    }

    fun unreachable() = post(1, context.getString(R.string.ncm_other), context.getString(R.string.ncm_unreachable_text))

    fun reachable() = manager.cancel(1)
}
