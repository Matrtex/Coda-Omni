// 原生模块只接受已校验安装记录，工作区由宿主创建，脚本不能指定根目录或文件名。
package dev.codaomni.shared

import org.json.JSONObject
import java.io.File
import java.security.MessageDigest
import java.nio.file.Files
import java.nio.file.LinkOption
import java.nio.file.SimpleFileVisitor
import java.nio.file.FileVisitResult
import java.nio.file.Path
import java.nio.file.attribute.BasicFileAttributes

internal val streamName = Regex("[A-Za-z0-9_-]{1,96}")

internal fun File.checkedNode(directory: Boolean = false): File {
    val attrs = Files.readAttributes(toPath(), BasicFileAttributes::class.java, LinkOption.NOFOLLOW_LINKS)
    require(!attrs.isSymbolicLink && !attrs.isOther && canonicalFile == absoluteFile)
    require(if (directory) attrs.isDirectory else attrs.isRegularFile)
    return this
}

private fun File.checkedBytes(): ByteArray {
    require(checkedNode().length() in 1..PluginZipInstaller.MAX_SINGLE_FILE_BYTES)
    return Files.newInputStream(toPath(), LinkOption.NOFOLLOW_LINKS).use { it.readBytes() }
}

private fun File.digest(): String {
    require(checkedNode().length() in 1..PluginZipInstaller.MAX_SINGLE_FILE_BYTES)
    val digest = MessageDigest.getInstance("SHA-256")
    Files.newInputStream(toPath(), LinkOption.NOFOLLOW_LINKS).use { input ->
        val buffer = ByteArray(32768)
        while (true) {
            val count = input.read(buffer)
            if (count <= 0) break
            digest.update(buffer, 0, count)
        }
    }
    return digest.digest().joinToString("") { (it.toInt() and 255).toString(16).padStart(2, '0') }
}

internal fun removeNativeTree(dir: File) {
    // 不跟随子目录链接。若父目录已被换成链接，连删除也必须拒绝。
    dir.parentFile?.checkedNode(true) ?: return
    if (!Files.exists(dir.toPath(), LinkOption.NOFOLLOW_LINKS)) return
    Files.walkFileTree(dir.toPath(), object : SimpleFileVisitor<Path>() {
        override fun preVisitDirectory(dir: Path, attrs: BasicFileAttributes): FileVisitResult {
            dir.toFile().checkedNode(true)
            return FileVisitResult.CONTINUE
        }
        override fun visitFile(file: Path, attrs: BasicFileAttributes): FileVisitResult {
            Files.deleteIfExists(file)
            return FileVisitResult.CONTINUE
        }
        override fun postVisitDirectory(dir: Path, exc: java.io.IOException?): FileVisitResult {
            Files.deleteIfExists(dir)
            return FileVisitResult.CONTINUE
        }
    })
}

internal class NativeModule(val library: File, val sha: String, val work: File) {
    fun verify() {
        require(library.digest() == sha)
    }

    fun stream(id: String): File {
        require(streamName.matches(id))
        return File(work.checkedNode(true), id)
    }

    fun part(id: String, index: Int?, row: JSONObject): File {
        val name = if (index == null) "init.mp4" else "seg_$index.m4s"
        require(row.get(if (index == null) "initPath" else "path") == "$id/$name")
        val file = File(stream(id).checkedNode(true), name).checkedNode()
        require(file.length() in 1..64L * 1024 * 1024)
        if (row.has("bytes")) require(row.exactInteger("bytes") == file.length())
        return file
    }

    companion object {
        // 只有经预期摘要校验的包才能获得原生加载指纹。
        fun fingerprint(expected: String, manifest: JSONObject, bytes: ByteArray, entry: ByteArray): String =
            if (expected.isNotEmpty() && manifest.has("nativeAddons")) {
                DirectHttp.sha256Hex(bytes) + DirectHttp.sha256Hex(entry)
            } else ""

        fun resolve(plugin: InstalledLocalPlugin, parent: File, targets: List<String>): NativeModule {
            require(plugin.enabled && plugin.nativeFingerprint.length == 128)
            require(plugin.id.matches(Regex("[A-Za-z0-9_-][A-Za-z0-9._-]{0,63}")))
            val root = parent.canonicalFile.checkedNode(true)
            val dir = File(root, plugin.id).checkedNode(true)
            require(File(plugin.dirPath).canonicalFile == dir)
            fun resolvePath(relative: String): File {
                val parts = relative.split('/')
                require(parts.none { it.isBlank() || it == "." || it == ".." || ':' in it || '\\' in it })
                val folder = parts.dropLast(1).fold(dir) { base, part -> File(base, part).checkedNode(true) }
                return File(folder, parts.last()).checkedNode()
            }
            val bytes = resolvePath("plugin.json").checkedBytes()
            val entry = resolvePath(plugin.entry).digest()
            require(DirectHttp.sha256Hex(bytes) + entry == plugin.nativeFingerprint)
            val manifest = JSONObject(bytes.decodeToString(throwOnInvalidSequence = true))
            require(manifest.getString("id") == plugin.id)
            val permissions = manifest.getJSONArray("permissions")
            require((0 until permissions.length()).any { permissions.optString(it) == "native-addon" })
            val addons = manifest.getJSONObject("nativeAddons")
            val spec = targets.firstNotNullOf { addons.optJSONObject(it) }
            val library = resolvePath(spec.getString("path"))
            require(library.name.endsWith(".so"))
            val sha = spec.getString("sha256")
            require(sha.matches(Regex("[a-f0-9]{64}")) && library.digest() == sha)
            val work = NativeWorkspace.create(root)
            return NativeModule(library, sha, work)
        }
    }
}

internal interface NativeTransport : AutoCloseable {
    val targets: List<String>
    fun forStream(): NativeTransport = this
    suspend fun send(module: NativeModule, method: String, params: JSONObject): JSONObject
}
