// The device key and the messages of Manager for Nextcloud on Android. Only
// the public key, signatures and the subscription's token leave this side.
package io.github.soulinfernode.ncmanager.keystore

import android.Manifest
import android.app.Activity
import android.app.NotificationManager
import android.os.Build
import android.util.Base64
import app.tauri.PermissionState
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.util.UUID

@InvokeArg
class SignArgs {
    lateinit var data: String
}

@InvokeArg
class SubscribeArgs {
    /** Public key of the NAS. */
    lateinit var key: String
    /** Ask for the permission to show messages if it is missing. */
    var ask: Boolean = false
    /** The sign-up there is has died: make a new one. */
    var fresh: Boolean = false
}

@InvokeArg
class ConfigureArgs {
    lateinit var device: String
    lateinit var addresses: Array<String>
    lateinit var pins: Array<String>
    var after: Long? = null
}

@TauriPlugin(permissions = [Permission(strings = [Manifest.permission.POST_NOTIFICATIONS], alias = "notifications")])
class KeystorePlugin(private val activity: Activity) : Plugin(activity) {
    private fun answer(invoke: Invoke, work: () -> JSObject) {
        try {
            invoke.resolve(work())
        } catch (e: Exception) {
            invoke.reject("keystore: " + e.javaClass.simpleName)
        }
    }

    @Command
    fun publicKey(invoke: Invoke) = answer(invoke) {
        JSObject().apply { put("spki", Base64.encodeToString(DeviceKey.publicKey(), Base64.NO_WRAP)) }
    }

    @Command
    fun sign(invoke: Invoke) = answer(invoke) {
        val data = Base64.decode(invoke.parseArgs(SignArgs::class.java).data, Base64.NO_WRAP)
        JSObject().apply { put("der", Base64.encodeToString(DeviceKey.sign(data), Base64.NO_WRAP)) }
    }

    @Command
    fun delete(invoke: Invoke) = answer(invoke) {
        DeviceKey.delete()
        JSObject()
    }

    private fun allowed(): Boolean = activity.getSystemService(NotificationManager::class.java).areNotificationsEnabled()

    @Command
    fun pushState(invoke: Invoke) = answer(invoke) {
        JSObject().apply {
            put("available", Google.available(activity))
            put("active", Nas(activity).active)
            put("allowed", allowed())
        }
    }

    /** Subscribes to the key of the NAS and answers the token. */
    @Command
    fun pushSubscribe(invoke: Invoke) {
        val args = invoke.parseArgs(SubscribeArgs::class.java)
        if (!Google.available(activity)) return invoke.reject("push-no-google")
        val missing = Build.VERSION.SDK_INT >= 33 && getPermissionState("notifications") != PermissionState.GRANTED
        if (args.ask && missing) return requestPermissionForAlias("notifications", invoke, "permissionAnswered")
        subscribe(invoke, args)
    }

    @PermissionCallback
    fun permissionAnswered(invoke: Invoke) = subscribe(invoke, invoke.parseArgs(SubscribeArgs::class.java))

    private fun subscribe(invoke: Invoke, args: SubscribeArgs) {
        if (!allowed()) return invoke.reject("push-not-allowed")
        val nas = Nas(activity)
        // The same subscription gives the same token; another NAS gets its own.
        val channel = nas.channel?.takeIf { nas.key == args.key && !args.fresh } ?: UUID.randomUUID().toString()
        Google.subscribe(activity, args.key, channel) { token ->
            if (token.isNullOrEmpty()) {
                invoke.reject("push-no-token")
            } else {
                nas.subscribed(args.key, channel)
                invoke.resolve(JSObject().apply { put("token", token) })
            }
        }
    }

    /** What the job needs to fetch messages by itself. */
    @Command
    fun pushConfigure(invoke: Invoke) = answer(invoke) {
        val args = invoke.parseArgs(ConfigureArgs::class.java)
        Nas(activity).configure(args.device, args.addresses.toList(), args.pins.toList(), args.after)
        // Only when they were switched on just now, not at every start.
        if (args.after != null) CheckJob.start(activity)
        JSObject()
    }

    @Command
    fun pushOff(invoke: Invoke) {
        CheckJob.stop(activity)
        // Not on the thread of the window: a check may be asking the NAS.
        Thread {
            answer(invoke) {
                synchronized(Nas.CHANGE) {
                    val nas = Nas(activity)
                    val key = nas.key
                    val channel = nas.channel
                    if (key != null && channel != null) Google.unsubscribe(activity, key, channel)
                    nas.forget()
                }
                JSObject()
            }
        }.start()
    }
}
