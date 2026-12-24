package dev.rune

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.Build
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import android.provider.Settings
import java.io.File
import java.io.FileNotFoundException

// 安装器只获得指定 APK 的临时只读权限，不需要访问共享存储。
class UpdateProvider : ContentProvider() {
    companion object {
        private const val MIME = "application/vnd.android.package-archive"
        private lateinit var app: Context
        private val directory = Regex("""rplayer-update-download-\d+-\d+-\d+""")
        private val apk = Regex("""Rplayer-v[0-9A-Za-z.-]+-android-(arm64-v8a|x86_64)-test\.apk""")

        private fun resolve(dir: String, name: String): File? {
            if (!directory.matches(dir) || !apk.matches(name)) return null
            val file = File(File(app.cacheDir.canonicalFile, dir), name)
            return file.takeIf { it.isFile && it.canonicalFile == it }
        }

        @Suppress("DEPRECATION")
        private fun signers(info: PackageInfo) = if (Build.VERSION.SDK_INT >= 28) {
            info.signingInfo?.apkContentsSigners.orEmpty().toSet()
        } else {
            info.signatures.orEmpty().toSet()
        }

        @Suppress("DEPRECATION")
        private fun code(info: PackageInfo) =
            if (Build.VERSION.SDK_INT >= 28) info.longVersionCode else info.versionCode.toLong()

        @JvmStatic
        @Suppress("DEPRECATION")
        fun install(path: String, version: String): Int {
            val file = File(path)
            val dir = file.parentFile?.name ?: return 1
            if (resolve(dir, file.name) != file.canonicalFile) return 1
            val pm = app.packageManager
            val flags = if (Build.VERSION.SDK_INT >= 28) PackageManager.GET_SIGNING_CERTIFICATES
                else PackageManager.GET_SIGNATURES
            val update = pm.getPackageArchiveInfo(path, flags) ?: return 1
            if (update.packageName != app.packageName) return 1
            val current = pm.getPackageInfo(app.packageName, flags)
            val installed = signers(current)
            if (installed.isEmpty() || installed != signers(update)) return 2
            if (update.versionName != version || code(update) <= code(current)) return 3

            val intent = if (pm.canRequestPackageInstalls()) {
                val uri = Uri.Builder().scheme("content").authority(app.packageName + ".updates")
                    .appendPath(dir).appendPath(file.name).build()
                Intent(Intent.ACTION_VIEW).setDataAndType(uri, MIME)
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            } else {
                Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + app.packageName))
            }
            app.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            return 0
        }
    }

    override fun onCreate(): Boolean {
        app = context?.applicationContext ?: return false
        // 安装成功后旧进程会被终止，新进程只回收更新器遗留的文件。
        app.cacheDir.listFiles()?.filter { directory.matches(it.name) }?.forEach { dir ->
            if (dir.canonicalFile.parentFile == app.cacheDir.canonicalFile && dir.canonicalFile.name == dir.name) {
                dir.listFiles()?.filter { apk.matches(it.name) || it.name.endsWith(".SHA256SUMS.part") }
                    ?.forEach { it.delete() }
                dir.delete()
            }
        }
        return true
    }

    private fun file(uri: Uri): File? {
        val parts = uri.pathSegments
        if (uri.authority != app.packageName + ".updates" || parts.size != 2) return null
        return resolve(parts[0], parts[1])
    }

    override fun getType(uri: Uri) = if (file(uri) != null) MIME else null

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
        if (mode != "r") throw SecurityException("Read only")
        return ParcelFileDescriptor.open(file(uri) ?: throw FileNotFoundException(),
            ParcelFileDescriptor.MODE_READ_ONLY)
    }

    override fun query(uri: Uri, projection: Array<out String>?, selection: String?,
        selectionArgs: Array<out String>?, sortOrder: String?): Cursor? {
        val file = file(uri) ?: return null
        val columns = projection ?: arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
        return MatrixCursor(columns, 1).apply {
            addRow(columns.map {
                when (it) {
                    OpenableColumns.DISPLAY_NAME -> file.name
                    OpenableColumns.SIZE -> file.length()
                    else -> null
                }
            })
        }
    }

    override fun insert(uri: Uri, values: ContentValues?): Uri? = throw UnsupportedOperationException()
    override fun update(uri: Uri, values: ContentValues?, selection: String?,
        selectionArgs: Array<out String>?): Int = throw UnsupportedOperationException()
    override fun delete(uri: Uri, selection: String?,
        selectionArgs: Array<out String>?): Int = throw UnsupportedOperationException()
}
