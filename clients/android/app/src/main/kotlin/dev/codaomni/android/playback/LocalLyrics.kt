// 仅枚举用户明确授权的目录根层，单个文件 URI 只用于读取自身标签。
package dev.codaomni.android.playback

import android.content.ContentResolver
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import dev.codaomni.shared.LyricParser
import dev.codaomni.shared.LyricPayload
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.readEmbeddedLyrics
import java.io.ByteArrayOutputStream
import java.io.InputStream

private const val MAX_LYRIC_BYTES = 2 * 1024 * 1024

private data class Entry(val uri: Uri, val name: String, val type: String)

private fun ContentResolver.entries(tree: Uri): List<Entry> = buildList {
    val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
    val columns = arrayOf(Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE)
    query(children, columns, null, null, null)?.use { cursor ->
        while (cursor.moveToNext()) {
            val uri = DocumentsContract.buildDocumentUriUsingTree(tree, cursor.getString(0))
            add(Entry(uri, cursor.getString(1) ?: continue, cursor.getString(2).orEmpty()))
        }
    }
}

internal fun ContentResolver.importAudioFolder(tree: Uri): List<SongModel> =
    entries(tree).filter { it.type.startsWith("audio/") }.map {
        SongModel(
            id = "folder-${java.util.UUID.nameUUIDFromBytes(it.uri.toString().toByteArray())}", sourceId = "local", title = it.name.substringBeforeLast('.'),
            artistText = "本机音频", localUri = it.uri.toString(),
        )
    }

internal fun ContentResolver.localLyrics(rawUri: String): LyricPayload {
    val audio = Uri.parse(rawUri)
    val tree = if (DocumentsContract.isTreeUri(audio)) persistedUriPermissions.firstOrNull {
        it.isReadPermission && it.uri.authority == audio.authority && DocumentsContract.isTreeUri(it.uri) &&
            DocumentsContract.getTreeDocumentId(it.uri) == DocumentsContract.getTreeDocumentId(audio)
    }?.uri else null
    val files = tree?.let { runCatching { entries(it) }.getOrNull() }.orEmpty()
    val name = files.firstOrNull { it.uri == audio }?.name
    val siblings = files.associateBy { it.name.lowercase() }
    return resolveLocalLyrics(name, { filename ->
        siblings[filename.lowercase()]?.let { openInputStream(it.uri)?.use(::decodeSidecar) }
    }) {
        openInputStream(audio)?.use(::readEmbeddedLyrics)
    }
}

internal fun decodeSidecar(input: InputStream): String? {
    val out = ByteArrayOutputStream()
    val buffer = ByteArray(8192)
    while (true) {
        val n = input.read(buffer)
        if (n <= 0) break
        if (out.size() + n > MAX_LYRIC_BYTES) return null
        out.write(buffer, 0, n)
    }
    val bytes = out.toByteArray()
    if (bytes.size >= 2 && (bytes[0].toInt() == -1 && bytes[1].toInt() == -2 ||
            bytes[0].toInt() == -2 && bytes[1].toInt() == -1)) return String(bytes, Charsets.UTF_16)
    return runCatching { bytes.decodeToString(throwOnInvalidSequence = true) }
        .getOrElse { String(bytes, charset("GB18030")) }.removePrefix("\uFEFF")
}

internal fun resolveLocalLyrics(
    authorizedName: String?,
    read: (String) -> String?,
    embedded: () -> String?,
): LyricPayload {
    fun sidecar(extension: String): String? {
        val stem = authorizedName?.substringBeforeLast('.') ?: return null
        return runCatching { read("$stem.$extension")?.takeIf { LyricParser.parseAutoDetect(it).isNotEmpty() } }.getOrNull()
    }
    val primary = listOf("ttml", "yrc", "qrc", "krc", "lrcx", "lrc").firstNotNullOfOrNull(::sidecar)
        ?: embedded()?.trim()?.takeIf { it.isNotBlank() } ?: return LyricPayload()
    if (LyricParser.parseAutoDetect(primary).isEmpty()) {
        return if (primary.startsWith("<") || '\u0000' in primary) LyricPayload() else LyricPayload(plain = primary)
    }
    return LyricPayload(primary, sidecar("trans.lrc"), sidecar("roma.lrc"))
}
