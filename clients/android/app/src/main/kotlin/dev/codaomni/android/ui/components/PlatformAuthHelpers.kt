// Android 平台登录辅助工具：后台线程零卡顿二维码渲染、免权限相册存图（MediaStore）与系统浏览器官方授权页打开。

package dev.codaomni.android.ui.components

import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color as AndroidColor
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.util.Base64
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PureQrEncoder
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

internal data class RenderedQrBitmap(
    val raw: Bitmap,
    val compose: ImageBitmap,
)

internal object PlatformAuthHelpers {
    /** 在后台线程解码 Base64 或生成 ISO 二维码位图，彻底避免主线程掉帧与弹窗二次重排闪现。 */
    suspend fun buildQrBitmap(imageBase64: String?, qrUrl: String?): RenderedQrBitmap? = withContext(Dispatchers.Default) {
        if (!imageBase64.isNullOrBlank()) {
            val bmp = runCatching {
                val bytes = Base64.decode(imageBase64.substringAfter("base64,"), Base64.DEFAULT)
                BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
            }.getOrNull()
            if (bmp != null) return@withContext RenderedQrBitmap(bmp, bmp.asImageBitmap())
        }
        if (!qrUrl.isNullOrBlank()) {
            val bmp = renderQrUrlToBitmap(qrUrl)
            if (bmp != null) return@withContext RenderedQrBitmap(bmp, bmp.asImageBitmap())
        }
        null
    }

    private fun renderQrUrlToBitmap(url: String): Bitmap? = runCatching {
        val matrix = PureQrEncoder.encode(url, quietZone = 4) ?: return@runCatching null
        val dim = matrix.size
        val scale = maxOf(6, 540 / dim)
        val pxSize = dim * scale
        val pixels = IntArray(pxSize * pxSize)
        for (y in 0 until dim) {
            val row = matrix[y]
            for (x in 0 until dim) {
                val col = if (row[x]) AndroidColor.BLACK else AndroidColor.WHITE
                val baseY = y * scale
                val baseX = x * scale
                for (dy in 0 until scale) {
                    val off = (baseY + dy) * pxSize + baseX
                    for (dx in 0 until scale) {
                        pixels[off + dx] = col
                    }
                }
            }
        }
        Bitmap.createBitmap(pixels, pxSize, pxSize, Bitmap.Config.ARGB_8888)
    }.getOrNull()

    /** 将登录二维码高清 PNG 保存到系统相册（Pictures/CodaOmni），Android 10+ 无需申请存储权限。 */
    suspend fun saveQrToGallery(context: Context, bitmap: Bitmap, filePrefix: String): Boolean = withContext(Dispatchers.IO) {
        runCatching {
            val filename = "coda_qr_${filePrefix}_${System.currentTimeMillis()}.png"
            val values = ContentValues().apply {
                put(MediaStore.Images.Media.DISPLAY_NAME, filename)
                put(MediaStore.Images.Media.MIME_TYPE, "image/png")
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    put(MediaStore.Images.Media.RELATIVE_PATH, "${Environment.DIRECTORY_PICTURES}/CodaOmni")
                    put(MediaStore.Images.Media.IS_PENDING, 1)
                }
            }
            val resolver = context.contentResolver
            val uri = resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values) ?: return@runCatching false
            resolver.openOutputStream(uri)?.use { out ->
                bitmap.compress(Bitmap.CompressFormat.PNG, 100, out)
            } ?: return@runCatching false
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                val done = ContentValues().apply { put(MediaStore.Images.Media.IS_PENDING, 0) }
                resolver.update(uri, done, null, null)
            }
            true
        }.getOrDefault(false)
    }

    fun quickJumpButtonLabel(platform: PlatformAccountModel, hasQrUrl: Boolean): String = when {
        hasQrUrl -> "保存二维码并打开官方授权页"
        !platform.webLoginUrl.isNullOrBlank() -> "打开 ${platform.name} 官方登录页"
        else -> "保存二维码到相册"
    }

    /** 通用安全跳转：通过系统默认浏览器打开插件声明的官方授权链接或二维码链接（零商业包名硬编码）。 */
    fun launchOfficialUrl(context: Context, qrUrl: String?, webLoginUrl: String?): String {
        val target = qrUrl?.takeIf { it.startsWith("http", ignoreCase = true) }
            ?: webLoginUrl?.takeIf { it.startsWith("http", ignoreCase = true) }
        if (target != null && tryOpenUri(context, target)) {
            return "已为您打开官方页面，请在页面中完成授权确认"
        }
        return "二维码已保存至相册，请在对应手机 App 扫一扫中选取确认"
    }

    private fun tryOpenUri(context: Context, uriStr: String): Boolean = runCatching {
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(uriStr)).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
        true
    }.getOrDefault(false)
}
