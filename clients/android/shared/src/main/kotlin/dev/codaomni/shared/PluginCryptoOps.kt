// Android 端插件沙盒原生密码学、编解码、压缩与 URL 解析宿主原语（无第三方加密依赖）。

package dev.codaomni.shared

import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.math.BigInteger
import java.net.URI
import java.security.KeyFactory
import java.security.MessageDigest
import java.security.SecureRandom
import java.security.spec.MGF1ParameterSpec
import java.security.spec.X509EncodedKeySpec
import java.util.Base64
import java.util.UUID
import java.util.zip.Deflater
import java.util.zip.GZIPInputStream
import java.util.zip.GZIPOutputStream
import java.util.zip.Inflater
import javax.crypto.Cipher
import javax.crypto.Mac
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.IvParameterSpec
import javax.crypto.spec.OAEPParameterSpec
import javax.crypto.spec.PSource
import javax.crypto.spec.SecretKeySpec

internal object PluginCryptoOps {
    private val secureRandom = SecureRandom()

    fun decodeHostBytes(raw: Any?): ByteArray {
        if (raw == null || raw === JSONObject.NULL) return ByteArray(0)
        if (raw is String) return raw.toByteArray(Charsets.UTF_8)
        if (raw is JSONObject) {
            if (raw.has("base64")) {
                return DirectHttp.base64Decode(raw.optString("base64")) ?: ByteArray(0)
            }
            if (raw.has("hex")) {
                return hexToBytes(raw.optString("hex"))
            }
        }
        return raw.toString().toByteArray(Charsets.UTF_8)
    }

    fun formatOutput(bytes: ByteArray, output: String): Any = when (output.lowercase()) {
        "hex" -> DirectHttp.bytesToHex(bytes, upper = false)
        "base64" -> Base64.getEncoder().encodeToString(bytes)
        "base64url" -> Base64.getUrlEncoder().withoutPadding().encodeToString(bytes)
        "utf8" -> bytes.toString(Charsets.UTF_8)
        else -> JSONObject().put("base64", Base64.getEncoder().encodeToString(bytes))
    }

    fun bytesToJsonArray(bytes: ByteArray): JSONArray {
        val arr = JSONArray()
        for (b in bytes) arr.put(b.toInt() and 0xFF)
        return arr
    }

    fun hexToBytes(raw: String): ByteArray {
        val clean = raw.replace(Regex("\\s+"), "")
        val len = clean.length / 2
        val out = ByteArray(len)
        for (i in 0 until len) {
            out[i] = clean.substring(i * 2, i * 2 + 2).toInt(16).toByte()
        }
        return out
    }

    fun handleSyncOp(op: String, p: JSONObject): Any? = when (op) {
        "codec_b64_encode" -> {
            val latin1 = p.optString("latin1")
            val bytes = ByteArray(latin1.length) { i -> (latin1[i].code and 0xFF).toByte() }
            if (p.optBoolean("url", false)) Base64.getUrlEncoder().withoutPadding().encodeToString(bytes)
            else Base64.getEncoder().encodeToString(bytes)
        }
        "codec_b64_bytes" -> {
            val bytes = decodeHostBytes(p.opt("data"))
            if (p.optBoolean("url", false)) Base64.getUrlEncoder().withoutPadding().encodeToString(bytes)
            else Base64.getEncoder().encodeToString(bytes)
        }
        "codec_b64_decode_arr" -> bytesToJsonArray(DirectHttp.base64Decode(p.optString("text")) ?: ByteArray(0))
        "codec_atob" -> {
            val decoded = DirectHttp.base64Decode(p.optString("text")) ?: ByteArray(0)
            String(decoded, Charsets.ISO_8859_1)
        }
        "codec_btoa" -> {
            val text = p.optString("text")
            val bytes = ByteArray(text.length) { i -> (text[i].code and 0xFF).toByte() }
            Base64.getEncoder().encodeToString(bytes)
        }
        "codec_utf8_encode_arr" -> bytesToJsonArray(p.optString("text").toByteArray(Charsets.UTF_8))
        "codec_utf8_decode" -> decodeHostBytes(p.opt("data")).toString(Charsets.UTF_8)
        "codec_hex_encode" -> DirectHttp.bytesToHex(decodeHostBytes(p.opt("data")), upper = false)
        "codec_hex_decode_arr" -> bytesToJsonArray(hexToBytes(p.optString("text")))
        "codec_inflate" -> {
            val data = decodeHostBytes(p.opt("data"))
            val fmt = p.optString("format", "auto").lowercase()
            val out = inflateBytes(data, fmt)
            JSONObject().put("base64", Base64.getEncoder().encodeToString(out))
        }
        "codec_deflate" -> {
            val data = decodeHostBytes(p.opt("data"))
            val fmt = p.optString("format", "zlib").lowercase()
            val out = deflateBytes(data, fmt)
            JSONObject().put("base64", Base64.getEncoder().encodeToString(out))
        }
        "crypto_hash" -> {
            val alg = when (p.optString("alg", "sha256").lowercase()) {
                "md5" -> "MD5"
                "sha1", "sha-1" -> "SHA-1"
                "sha512", "sha-512" -> "SHA-512"
                else -> "SHA-256"
            }
            val digest = MessageDigest.getInstance(alg).digest(decodeHostBytes(p.opt("data")))
            formatOutput(digest, p.optString("output", "hex"))
        }
        "crypto_hmac" -> {
            val alg = when (p.optString("alg", "sha256").lowercase()) {
                "md5" -> "HmacMD5"
                "sha1", "sha-1" -> "HmacSHA1"
                "sha512", "sha-512" -> "HmacSHA512"
                else -> "HmacSHA256"
            }
            val mac = Mac.getInstance(alg)
            mac.init(SecretKeySpec(decodeHostBytes(p.opt("key")), alg))
            val out = mac.doFinal(decodeHostBytes(p.opt("data")))
            formatOutput(out, p.optString("output", "hex"))
        }
        "crypto_sym" -> handleSymmetric(p)
        "crypto_rsa" -> handleRsaEncrypt(p)
        "crypto_modpow" -> handleModPow(p)
        "crypto_random" -> {
            val len = p.optInt("len", 16).coerceIn(1, 4096)
            val bytes = ByteArray(len)
            secureRandom.nextBytes(bytes)
            JSONObject().put("base64", Base64.getEncoder().encodeToString(bytes))
        }
        "crypto_uuid" -> UUID.randomUUID().toString()
        "parse_url" -> parseUrlToJson(p.optString("url"))
        "net_multipart" -> buildMultipart(p.optJSONArray("fields"))
        else -> null
    }

    private fun handleSymmetric(p: JSONObject): Any {
        val family = p.optString("family", "aes").lowercase()
        val encrypt = p.optBoolean("encrypt", true)
        val mode = p.optString("mode", "cbc").lowercase()
        val padding = p.optBoolean("padding", true)
        val data = decodeHostBytes(p.opt("data"))
        val key = decodeHostBytes(p.opt("key"))
        val iv = if (p.isNull("iv")) null else decodeHostBytes(p.opt("iv"))
        val aad = if (p.isNull("aad")) null else decodeHostBytes(p.opt("aad"))
        val tag = if (p.isNull("tag")) null else decodeHostBytes(p.opt("tag"))
        val output = p.optString("output", "bytes")

        val keyAlg = when (family) {
            "des" -> "DES"
            "3des" -> "DESede"
            else -> "AES"
        }
        val modeUpper = mode.uppercase()
        val padName = if (modeUpper == "CTR" || modeUpper == "GCM" || !padding) "NoPadding" else "PKCS5Padding"
        val cipher = Cipher.getInstance("$keyAlg/$modeUpper/$padName")
        val opMode = if (encrypt) Cipher.ENCRYPT_MODE else Cipher.DECRYPT_MODE
        val keySpec = SecretKeySpec(key, keyAlg)

        when (modeUpper) {
            "ECB" -> cipher.init(opMode, keySpec)
            "GCM" -> {
                val nonce = iv ?: ByteArray(12)
                cipher.init(opMode, keySpec, GCMParameterSpec(128, nonce))
                if (aad != null && aad.isNotEmpty()) cipher.updateAAD(aad)
            }
            else -> {
                val ivBytes = iv ?: ByteArray(if (keyAlg == "AES") 16 else 8)
                cipher.init(opMode, keySpec, IvParameterSpec(ivBytes))
            }
        }
        val inputBytes = if (!encrypt && modeUpper == "GCM" && tag != null && tag.isNotEmpty()) data + tag else data
        val out = cipher.doFinal(inputBytes)
        return formatOutput(out, output)
    }

    private fun handleModPow(p: JSONObject): String {
        val baseHex = p.optString("baseHex", "0").replace(Regex("\\s+"), "")
        val expHex = p.optString("exponentHex", "1").replace(Regex("\\s+"), "")
        val modHex = p.optString("modulusHex", "2").replace(Regex("\\s+"), "")
        val width = if (p.isNull("width")) null else p.optInt("width", 0).takeIf { it in 1..32_768 }
        return modPowHex(baseHex, expHex, modHex, width)
    }

    private fun modPowHex(baseHex: String, expHex: String, modHex: String, width: Int?): String {
        val b = BigInteger(baseHex.ifEmpty { "0" }, 16)
        val e = BigInteger(expHex.ifEmpty { "1" }, 16)
        val m = BigInteger(modHex, 16)
        require(m > BigInteger.ONE) { "modPow 模数必须大于 1" }
        val out = b.modPow(e, m).toString(16)
        return if (width != null && width > out.length) "0".repeat(width - out.length) + out else out
    }

    private fun handleRsaEncrypt(p: JSONObject): Any {
        val data = decodeHostBytes(p.opt("data"))
        val rawKey = p.optString("publicKey")
        val pad = p.optString("padding", "pkcs1").trim().lowercase()
        val output = p.optString("output", "bytes")
        if (pad in setOf("none", "nopadding") && !rawKey.contains("BEGIN")) {
            val modClean = rawKey.replace(Regex("\\s+"), "")
            val dataHex = if (data.isEmpty()) "00" else DirectHttp.bytesToHex(data, upper = false)
            val outHex = modPowHex(dataHex, "10001", modClean, modClean.length)
            val evenHex = if (outHex.length % 2 == 1) "0$outHex" else outHex
            return formatOutput(hexToBytes(evenHex), output)
        }
        val pem = rawKey
            .replace("-----BEGIN PUBLIC KEY-----", "")
            .replace("-----END PUBLIC KEY-----", "")
            .replace(Regex("\\s+"), "")
        val keyBytes = Base64.getDecoder().decode(pem)
        val pubKey = KeyFactory.getInstance("RSA").generatePublic(X509EncodedKeySpec(keyBytes))
        val cipher = when (pad) {
            "none", "nopadding" -> Cipher.getInstance("RSA/ECB/NoPadding").apply {
                init(Cipher.ENCRYPT_MODE, pubKey)
            }
            "oaep-sha256", "oaep_sha256", "oaep256" -> Cipher.getInstance("RSA/ECB/OAEPWithSHA-256AndMGF1Padding").apply {
                init(
                    Cipher.ENCRYPT_MODE,
                    pubKey,
                    OAEPParameterSpec("SHA-256", "MGF1", MGF1ParameterSpec.SHA256, PSource.PSpecified.DEFAULT),
                )
            }
            "oaep", "oaep-sha1", "oaep_sha1" -> Cipher.getInstance("RSA/ECB/OAEPWithSHA-1AndMGF1Padding").apply {
                init(
                    Cipher.ENCRYPT_MODE,
                    pubKey,
                    OAEPParameterSpec("SHA-1", "MGF1", MGF1ParameterSpec.SHA1, PSource.PSpecified.DEFAULT),
                )
            }
            "pkcs1", "pkcs1v15", "" -> Cipher.getInstance("RSA/ECB/PKCS1Padding").apply {
                init(Cipher.ENCRYPT_MODE, pubKey)
            }
            else -> throw IllegalArgumentException("不支持的 RSA 填充模式: $pad")
        }
        return formatOutput(cipher.doFinal(data), output)
    }

    private fun inflateBytes(data: ByteArray, fmt: String): ByteArray {
        val isGzip = fmt == "gzip" || (data.size >= 2 && data[0] == 0x1F.toByte() && data[1] == 0x8B.toByte())
        if (isGzip) {
            return GZIPInputStream(ByteArrayInputStream(data)).use { it.readBytes() }
        }
        val inflater = Inflater(fmt == "raw")
        return try {
            inflater.setInput(data)
            val out = ByteArrayOutputStream()
            val buf = ByteArray(4096)
            while (!inflater.finished()) {
                val count = inflater.inflate(buf)
                if (count == 0) {
                    if (inflater.needsInput() || inflater.needsDictionary()) break
                } else {
                    out.write(buf, 0, count)
                }
            }
            out.toByteArray()
        } finally {
            inflater.end()
        }
    }

    private fun deflateBytes(data: ByteArray, fmt: String): ByteArray {
        if (fmt == "gzip") {
            val out = ByteArrayOutputStream()
            GZIPOutputStream(out).use { it.write(data) }
            return out.toByteArray()
        }
        val deflater = Deflater(Deflater.DEFAULT_COMPRESSION, fmt == "raw")
        return try {
            deflater.setInput(data)
            deflater.finish()
            val out = ByteArrayOutputStream()
            val buf = ByteArray(4096)
            while (!deflater.finished()) {
                val n = deflater.deflate(buf)
                if (n <= 0) break
                out.write(buf, 0, n)
            }
            out.toByteArray()
        } finally {
            deflater.end()
        }
    }

    private fun parseUrlToJson(raw: String): JSONObject {
        val uri = URI(raw)
        val scheme = uri.scheme?.lowercase() ?: "https"
        val hostName = uri.host.orEmpty()
        val portNum = uri.port
        val portStr = if (portNum > 0) portNum.toString() else ""
        val host = if (portNum > 0) "$hostName:$portNum" else hostName
        val origin = "$scheme://$host"
        val path = uri.rawPath?.ifEmpty { "/" } ?: "/"
        val search = uri.rawQuery?.let { "?$it" }.orEmpty()
        val hash = uri.rawFragment?.let { "#$it" }.orEmpty()
        return JSONObject()
            .put("protocol", "$scheme:")
            .put("hostname", hostName)
            .put("host", host)
            .put("port", portStr)
            .put("pathname", path)
            .put("search", search)
            .put("hash", hash)
            .put("origin", origin)
    }

    private fun buildMultipart(fields: JSONArray?): JSONObject {
        val boundary = "----CodaOmniBoundary${UUID.randomUUID().toString().replace("-", "")}"
        val out = ByteArrayOutputStream()
        if (fields != null) {
            for (i in 0 until fields.length()) {
                val f = fields.optJSONObject(i) ?: continue
                val name = f.optString("name")
                val filename = f.optString("filename")
                val ct = f.optString("contentType")
                val value = decodeHostBytes(f.opt("value"))
                out.write("--$boundary\r\n".toByteArray(Charsets.UTF_8))
                if (filename.isNotBlank()) {
                    out.write("Content-Disposition: form-data; name=\"$name\"; filename=\"$filename\"\r\n".toByteArray(Charsets.UTF_8))
                } else {
                    out.write("Content-Disposition: form-data; name=\"$name\"\r\n".toByteArray(Charsets.UTF_8))
                }
                if (ct.isNotBlank()) out.write("Content-Type: $ct\r\n".toByteArray(Charsets.UTF_8))
                out.write("\r\n".toByteArray(Charsets.UTF_8))
                out.write(value)
                out.write("\r\n".toByteArray(Charsets.UTF_8))
            }
        }
        out.write("--$boundary--\r\n".toByteArray(Charsets.UTF_8))
        return JSONObject()
            .put("boundary", boundary)
            .put("base64", Base64.getEncoder().encodeToString(out.toByteArray()))
    }
}
