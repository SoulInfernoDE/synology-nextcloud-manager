// Google's services on the device, spoken to directly: no Google library,
// no project and no file of Google in the app. The device subscribes to the
// public key of its NAS, as a browser does for Web Push.
package io.github.soulinfernode.ncmanager.keystore

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.os.Bundle
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.Message
import android.os.Messenger

internal object Google {
    private const val PACKAGE = "com.google.android.gms"
    private const val REGISTER = 1
    private const val RECEIVED = 2
    private const val WAIT_MS = 20_000L

    fun available(context: Context): Boolean = try {
        context.packageManager.getApplicationInfo(PACKAGE, 0).enabled
    } catch (e: Exception) {
        false
    }

    /** Asks for a token the holder of `key` may send to. */
    fun subscribe(context: Context, key: String, channel: String, done: (String?) -> Unit) =
        request(context, REGISTER, subscription(key, channel)) { answer ->
            // "0:<channel>:<token>", as asked for with `kid`.
            done(answer?.getBundle("data")?.getString("registration_id")?.split(":", limit = 3)?.getOrNull(2))
        }

    fun unsubscribe(context: Context, key: String, channel: String) =
        request(context, REGISTER, subscription(key, channel).apply { putString("delete", "1") }) {}

    /** Tells Google's services that a nudge has arrived. */
    fun received(context: Context, message: Bundle) {
        val data = Bundle()
        message.getString("google.message_id")?.let { data.putString("google.message_id", it) }
        data.putBoolean("supports_message_handled", true)
        request(context, RECEIVED, data, oneWay = true) {}
    }

    private fun subscription(key: String, channel: String) = Bundle().apply {
        putString("scope", "GCM")
        putString("sender", key)
        putString("subscription", key)
        putString("X-subscription", key)
        putString("subtype", "wp:$channel")
        putString("X-subtype", "wp:$channel")
        putString("kid", "0:$channel")
    }

    private fun request(context: Context, what: Int, data: Bundle, oneWay: Boolean = false, done: (Bundle?) -> Unit) {
        val app = context.applicationContext
        val main = Handler(Looper.getMainLooper())
        main.post {
            var open = true
            lateinit var connection: ServiceConnection
            fun finish(answer: Bundle?) {
                if (!open) return
                open = false
                main.removeCallbacksAndMessages(null)
                try {
                    app.unbindService(connection)
                } catch (e: IllegalArgumentException) {
                    // It never was bound.
                }
                done(answer)
            }
            val answers = Messenger(object : Handler(Looper.getMainLooper()) {
                override fun handleMessage(msg: Message) =
                    finish(msg.data.takeUnless { it.getBoolean("unsupported", false) })
            })
            connection = object : ServiceConnection {
                override fun onServiceConnected(name: ComponentName, binder: IBinder) {
                    try {
                        Messenger(binder).send(Message.obtain().apply {
                            this.what = what
                            arg1 = 1
                            replyTo = answers
                            this.data = Bundle().apply {
                                putBoolean("oneWay", oneWay)
                                putString("pkg", app.packageName)
                                putBundle("data", data)
                            }
                        })
                    } catch (e: Exception) {
                        finish(null)
                    }
                }

                override fun onServiceDisconnected(name: ComponentName) = finish(null)
                override fun onNullBinding(name: ComponentName) = finish(null)
                override fun onBindingDied(name: ComponentName) = finish(null)
            }
            main.postDelayed({ finish(null) }, WAIT_MS)
            val service = Intent("com.google.android.c2dm.intent.REGISTER").setPackage(PACKAGE)
            val bound = try {
                app.bindService(service, connection, Context.BIND_AUTO_CREATE)
            } catch (e: SecurityException) {
                false
            }
            if (!bound) finish(null)
        }
    }
}
