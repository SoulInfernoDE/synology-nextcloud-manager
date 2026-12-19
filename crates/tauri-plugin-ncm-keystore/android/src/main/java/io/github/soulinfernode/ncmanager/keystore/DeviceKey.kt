// The key of this device in the Android Keystore: created there, never
// exported. Both the app and the job that fetches messages sign with it.
package io.github.soulinfernode.ncmanager.keystore

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.PrivateKey
import java.security.Signature
import java.security.spec.ECGenParameterSpec

internal object DeviceKey {
    private const val ALIAS = "ncmanager-device"

    private fun store(): KeyStore = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

    fun exists(): Boolean = store().containsAlias(ALIAS)

    private fun ensure() {
        if (exists()) return
        val generator = KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, "AndroidKeyStore")
        generator.initialize(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_SIGN)
                .setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
                .setDigests(KeyProperties.DIGEST_SHA256)
                .build()
        )
        generator.generateKeyPair()
    }

    /** SubjectPublicKeyInfo (DER). */
    fun publicKey(): ByteArray {
        ensure()
        return store().getCertificate(ALIAS).publicKey.encoded
    }

    /** SHA256withECDSA, DER. */
    fun sign(data: ByteArray): ByteArray {
        ensure()
        return Signature.getInstance("SHA256withECDSA").run {
            initSign(store().getKey(ALIAS, null) as PrivateKey)
            update(data)
            sign()
        }
    }

    /** The same signature as the NAS wants it: r and s, 32 bytes each. */
    fun signRaw(data: ByteArray): ByteArray = raw(sign(data))

    internal fun raw(der: ByteArray): ByteArray {
        val out = ByteArray(64)
        // 30 len 02 len r 02 len s; P-256 never needs a long length.
        var at = 3
        for (half in 0..1) {
            val length = der[at].toInt()
            var from = at + 1
            var count = length
            while (count > 32) {
                from++
                count--
            }
            der.copyInto(out, half * 32 + 32 - count, from, from + count)
            at += length + 2
        }
        return out
    }

    fun delete() = store().deleteEntry(ALIAS)
}
