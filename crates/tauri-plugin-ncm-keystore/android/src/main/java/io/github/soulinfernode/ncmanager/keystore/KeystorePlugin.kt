// Device key of Manager for Nextcloud in the Android Keystore: created
// inside the Keystore, never exported; only the public key and signatures
// leave it.
package io.github.soulinfernode.ncmanager.keystore

import android.app.Activity
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.PrivateKey
import java.security.Signature
import java.security.spec.ECGenParameterSpec

@InvokeArg
class SignArgs {
    lateinit var data: String
}

@TauriPlugin
class KeystorePlugin(private val activity: Activity) : Plugin(activity) {
    private val alias = "ncmanager-device"

    private fun keyStore(): KeyStore = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

    private fun ensureKey() {
        if (keyStore().containsAlias(alias)) return
        val generator = KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, "AndroidKeyStore")
        generator.initialize(
            KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_SIGN)
                .setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
                .setDigests(KeyProperties.DIGEST_SHA256)
                .build()
        )
        generator.generateKeyPair()
    }

    @Command
    fun publicKey(invoke: Invoke) {
        try {
            ensureKey()
            val cert = keyStore().getCertificate(alias)
            val result = JSObject()
            result.put("spki", Base64.encodeToString(cert.publicKey.encoded, Base64.NO_WRAP))
            invoke.resolve(result)
        } catch (e: Exception) {
            invoke.reject("keystore: " + e.javaClass.simpleName)
        }
    }

    @Command
    fun sign(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(SignArgs::class.java)
            ensureKey()
            val key = keyStore().getKey(alias, null) as PrivateKey
            val signer = Signature.getInstance("SHA256withECDSA")
            signer.initSign(key)
            signer.update(Base64.decode(args.data, Base64.NO_WRAP))
            val result = JSObject()
            result.put("der", Base64.encodeToString(signer.sign(), Base64.NO_WRAP))
            invoke.resolve(result)
        } catch (e: Exception) {
            invoke.reject("keystore: " + e.javaClass.simpleName)
        }
    }

    @Command
    fun delete(invoke: Invoke) {
        try {
            keyStore().deleteEntry(alias)
            invoke.resolve(JSObject())
        } catch (e: Exception) {
            invoke.reject("keystore: " + e.javaClass.simpleName)
        }
    }
}
