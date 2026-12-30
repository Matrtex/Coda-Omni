// 验证 Android 端平台无关密码学原语（RSA-OAEP-SHA256 / 裸模数 RSA / modPow）与 coda.media 本地音频通道。

package dev.codaomni.shared

import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.net.URI
import java.security.KeyPairGenerator
import java.security.spec.MGF1ParameterSpec
import java.util.Base64
import javax.crypto.Cipher
import javax.crypto.spec.OAEPParameterSpec
import javax.crypto.spec.PSource

class PluginMediaAndCryptoTest {
    @Test
    fun rsaOaepSha256AndModPowWorkConsistently() {
        val kp = KeyPairGenerator.getInstance("RSA").apply { initialize(2048) }.generateKeyPair()
        val spkiB64 = Base64.getEncoder().encodeToString(kp.public.encoded)
        val pem = "-----BEGIN PUBLIC KEY-----\n$spkiB64\n-----END PUBLIC KEY-----"
        val plain = "coda-omni-generic-oaep256".toByteArray(Charsets.UTF_8)

        val cipherB64 = PluginCryptoOps.handleSyncOp(
            "crypto_rsa",
            JSONObject()
                .put("data", JSONObject().put("base64", Base64.getEncoder().encodeToString(plain)))
                .put("publicKey", pem)
                .put("padding", "oaep-sha256")
                .put("output", "base64"),
        ) as String
        val cipherBytes = Base64.getDecoder().decode(cipherB64)
        assertEquals(256, cipherBytes.size)

        // 使用显式 SHA-256 + MGF1(SHA-256) 参数解密，确保与桌面端 Rust OAEP<Sha256> 严格一致。
        val dec = Cipher.getInstance("RSA/ECB/OAEPWithSHA-256AndMGF1Padding")
        dec.init(
            Cipher.DECRYPT_MODE,
            kp.private,
            OAEPParameterSpec("SHA-256", "MGF1", MGF1ParameterSpec.SHA256, PSource.PSpecified.DEFAULT),
        )
        assertArrayEquals(plain, dec.doFinal(cipherBytes))

        // 验证大整数 modPow：4^13 mod 497 = 445 (0x01bd)
        val mp = PluginCryptoOps.handleSyncOp(
            "crypto_modpow",
            JSONObject()
                .put("baseHex", "04")
                .put("exponentHex", "0d")
                .put("modulusHex", "1f1")
                .put("width", 4),
        ) as String
        assertEquals("01bd", mp)
    }

    @Test
    fun pluginMediaStoreSupportsChunkedWriteDiscardAndCleanup() {
        val tmpBase = File(System.getProperty("java.io.tmpdir"), "coda-media-test-${System.nanoTime()}").apply { mkdirs() }
        val store = PluginMediaStore("generic-demo", tmpBase)
        try {
            val handle = store.create("audio/x-m4a", "m4a")
            assertEquals(8L, store.append(handle, "01234567".toByteArray()))
            assertEquals(16L, store.append(handle, "89abcdef".toByteArray()))
            val done = store.finish(handle)
            assertEquals("audio/mp4", done.getString("mimeType"))
            assertEquals(16L, done.getLong("size"))
            val uri = done.getString("url")
            assertTrue(uri.startsWith("file:"))
            val outFile = File(URI(uri))
            assertTrue(outFile.isFile)
            assertArrayEquals("0123456789abcdef".toByteArray(), outFile.readBytes())

            // 空 Blob 禁止提交
            val emptyHandle = store.create("audio/mpeg", "mp3")
            assertTrue(runCatching { store.finish(emptyHandle) }.isFailure)

            // 主动丢弃可回收文件
            val discardHandle = store.create("audio/flac", "flac")
            store.append(discardHandle, byteArrayOf(1, 2, 3))
            assertTrue(store.discard(discardHandle))
            assertFalse(store.discard(discardHandle))

            store.close()
            assertFalse(outFile.exists())
        } finally {
            tmpBase.deleteRecursively()
        }
    }

    @Test
    fun nativeBridgeFollowsCrossPlatformContractWhenUnapprovedOrUnsupported() {
        val tmpDir = File(System.getProperty("java.io.tmpdir"), "coda-native-android-${System.nanoTime()}").apply { mkdirs() }
        try {
            val basePlugin = InstalledLocalPlugin(
                id = "native-demo",
                name = "Demo",
                shortName = "Demo",
                version = "1.0.0",
                description = "",
                entry = "main.js",
                sourceId = "native-demo",
                brandColor = "#5E9EFF",
                glyph = "D",
                iconPath = null,
                overseas = false,
                order = 100,
                sha256 = "0".repeat(64),
                mode = "enabled",
                dirPath = tmpDir.absolutePath,
                localesJson = "{}",
            )
            File(tmpDir, "plugin.json").writeText("""{"coda":1,"id":"native-demo","permissions":[]}""")
            assertEquals(JSONObject.NULL, PluginNativeBridge.handleAsyncOp(basePlugin, "native_info", JSONObject()))
            val permErr = runCatching {
                PluginNativeBridge.handleAsyncOp(basePlugin, "native_invoke", JSONObject().put("method", "probe"))
            }.exceptionOrNull() as? PluginNativeException
            assertEquals("permission-denied", permErr?.code)

            File(tmpDir, "plugin.json").writeText(
                """{"coda":1,"id":"native-demo","permissions":["native-addon"],"nativeAddons":{"aarch64-linux-android":{"path":"native/liba.so","sha256":"${"a".repeat(64)}"}}}""",
            )
            val unsupportedErr = runCatching {
                PluginNativeBridge.handleAsyncOp(basePlugin, "native_invoke_blob", JSONObject().put("method", "transform"))
            }.exceptionOrNull() as? PluginNativeException
            assertEquals("native-unsupported", unsupportedErr?.code)
        } finally {
            tmpDir.deleteRecursively()
        }
    }
}
