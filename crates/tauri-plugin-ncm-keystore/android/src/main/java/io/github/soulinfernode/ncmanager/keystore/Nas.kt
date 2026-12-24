// What the job needs to ask the NAS on its own, without the app running:
// the addresses, the certificates and the device key of the pairing.
package io.github.soulinfernode.ncmanager.keystore

import android.content.Context
import android.content.SharedPreferences
import android.util.Base64
import java.io.IOException
import java.net.URL
import java.security.KeyStore
import java.security.MessageDigest
import java.security.SecureRandom
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SSLContext
import javax.net.ssl.TrustManagerFactory
import javax.net.ssl.X509TrustManager
import org.json.JSONArray
import org.json.JSONObject

internal class Nas(context: Context) {
    private val stored: SharedPreferences = context.getSharedPreferences("ncm-push", Context.MODE_PRIVATE)

    val active: Boolean get() = stored.contains("device") && DeviceKey.exists()
    val key: String? get() = stored.getString("key", null)
    val channel: String? get() = stored.getString("channel", null)

    /** Id of the newest message already shown. */
    var after: Long
        get() = stored.getLong("after", 0)
        set(value) = stored.edit().putLong("after", value).apply()

    /** Checks of the sign-up still allowed (see [CheckJob]). */
    var checks: Int
        get() = stored.getInt("checks", 0)
        set(value) = stored.edit().putInt("checks", value).apply()

    fun subscribed(key: String, channel: String) =
        stored.edit().putString("key", key).putString("channel", channel).apply()

    fun configure(device: String, addresses: List<String>, pins: List<String>, after: Long?) =
        stored.edit().apply {
            putString("device", device)
            putString("addresses", JSONArray(addresses).toString())
            putString("pins", JSONArray(pins).toString())
            if (after != null) putLong("after", after)
        }.apply()

    fun forget() = stored.edit().clear().apply()

    private fun list(name: String): List<String> =
        JSONArray(stored.getString(name, "[]")).let { a -> List(a.length()) { a.getString(it) } }

    /** What is new, oldest first. An exception if no address answers. */
    fun messages(): JSONArray {
        val (code, text) = ask("GET", "/api/v1/messages?after=$after")
        if (code != 200) throw IOException("status $code")
        return try {
            JSONArray(text)
        } catch (e: org.json.JSONException) {
            throw IOException("answer")
        }
    }

    /** Whether this device can still be nudged. */
    fun nudged(): Boolean = when (val code = ask("POST", "/api/v1/push/check").first) {
        200 -> true
        409 -> false
        else -> throw IOException("status $code")
    }

    fun signUp(token: String) {
        val code = ask("PUT", "/api/v1/push", JSONObject().put("token", token).toString()).first
        if (code != 200) throw IOException("status $code")
    }

    /** Asks the first address that answers: status and body. */
    private fun ask(method: String, path: String, body: String = ""): Pair<Int, String> {
        var failed = IOException("no address")
        for (address in list("addresses")) {
            try {
                return ask(address, method, path, body.toByteArray())
            } catch (e: IOException) {
                failed = e
            }
        }
        throw failed
    }

    /** The manager is one of two packages; DSM refuses the address of the other. */
    private fun ask(address: String, method: String, path: String, body: ByteArray): Pair<Int, String> {
        var other: Pair<Int, String>? = null
        for (name in PACKAGES) {
            val (fromManager, answer) = ask(address, name, method, path, body)
            if (fromManager) return answer
            if (other == null) other = answer
        }
        return other ?: throw IOException("no package")
    }

    private fun ask(
        address: String, name: String, method: String, path: String, body: ByteArray,
    ): Pair<Boolean, Pair<Int, String>> {
        val url = URL("$address/webman/3rdparty/$name/api.cgi$path")
        val connection = url.openConnection() as? HttpsURLConnection ?: throw IOException("https only")
        val trust = Trust(list("pins"))
        connection.sslSocketFactory = SSLContext.getInstance("TLS").apply { init(null, arrayOf(trust), null) }.socketFactory
        // A pinned certificate is the NAS whatever the address is; any other
        // has to be valid for the name.
        val usual = HttpsURLConnection.getDefaultHostnameVerifier()
        connection.setHostnameVerifier { host, session ->
            val leaf = session.peerCertificates.firstOrNull() as? X509Certificate
            leaf != null && trust.pinned(leaf) || usual.verify(host, session)
        }
        connection.requestMethod = method
        connection.connectTimeout = 8_000
        connection.readTimeout = 40_000
        connection.instanceFollowRedirects = false
        val time = (System.currentTimeMillis() / 1000).toString()
        val nonce = web(ByteArray(18).also { SecureRandom().nextBytes(it) })
        // The text the NAS checks: method, path, time, nonce and body hash.
        val text = "NCM1\n$method\n$path\n$time\n$nonce\n${hex(sha256(body))}"
        connection.setRequestProperty("x-ncm-client", "app")
        connection.setRequestProperty("x-ncm-device", stored.getString("device", ""))
        connection.setRequestProperty("x-ncm-time", time)
        connection.setRequestProperty("x-ncm-nonce", nonce)
        connection.setRequestProperty("x-ncm-signature", web(DeviceKey.signRaw(text.toByteArray())))
        try {
            if (method != "GET") {
                connection.doOutput = true
                connection.setFixedLengthStreamingMode(body.size)
                if (body.isNotEmpty()) connection.setRequestProperty("Content-Type", "application/json")
                connection.outputStream.use { it.write(body) }
            }
            // The gateway of DSM has the status in a header of its own.
            val http = connection.responseCode
            val own = connection.getHeaderField("x-ncm-status")?.toIntOrNull()
            val code = own ?: http
            if (own == 401) throw Unpaired()
            val stream = if (http < 400) connection.inputStream else connection.errorStream
            return (own != null) to (code to (stream?.bufferedReader()?.use { it.readText() } ?: ""))
        } finally {
            connection.disconnect()
        }
    }

    /** The NAS no longer knows this device: nothing to try again. */
    class Unpaired : RuntimeException()

    private companion object {
        /** As `PACKAGES` in ncm-api. */
        val PACKAGES = listOf("NCManager", "manager-for-nextcloud")
    }

    private class Trust(private val pins: List<String>) : X509TrustManager {
        private val system = TrustManagerFactory.getInstance(TrustManagerFactory.getDefaultAlgorithm())
            .apply { init(null as KeyStore?) }.trustManagers.filterIsInstance<X509TrustManager>().first()

        fun pinned(certificate: X509Certificate) = hex(sha256(certificate.encoded)).let { p -> pins.any { it.equals(p, true) } }

        override fun checkServerTrusted(chain: Array<X509Certificate>?, type: String?) {
            if (chain.isNullOrEmpty()) throw CertificateException("no certificate")
            if (!pinned(chain[0])) system.checkServerTrusted(chain, type)
        }

        override fun checkClientTrusted(chain: Array<X509Certificate>?, type: String?) =
            throw CertificateException("not a server")

        override fun getAcceptedIssuers(): Array<X509Certificate> = system.acceptedIssuers
    }

    companion object {
        /** Held while a sign-up changes: switching off waits for it. */
        val CHANGE = Any()

        private fun sha256(data: ByteArray): ByteArray = MessageDigest.getInstance("SHA-256").digest(data)
        private fun hex(data: ByteArray) = data.joinToString("") { "%02x".format(it) }
        private fun web(data: ByteArray): String = Base64.encodeToString(data, Base64.URL_SAFE or Base64.NO_WRAP or Base64.NO_PADDING)
    }
}
