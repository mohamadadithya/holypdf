package io.github.mohamadadithya.holypdf

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import androidx.core.content.FileProvider
import java.io.File

/**
 * A tool's result, kept in app storage until the user decides where it goes.
 * Starting a new one deletes the previous result. It lives in filesDir, not cacheDir,
 * because Android purges cacheDir when storage runs low, even mid-write.
 */
class OutputFile(private val context: Context, name: String) {
    val file: File = File(context.filesDir, "output").run {
        deleteRecursively()
        mkdirs()
        File(this, name)
    }

    /** A write-only descriptor for the Rust core, which takes ownership of it. */
    fun writeFd(): Int =
        ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_WRITE_ONLY or ParcelFileDescriptor.MODE_CREATE or ParcelFileDescriptor.MODE_TRUNCATE).detachFd()

    /** A content URI other apps and the viewer can read. */
    fun uri(): Uri = FileProvider.getUriForFile(context, "${context.packageName}.files", file)

    fun copyTo(destination: Uri) {
        val output = context.contentResolver.openOutputStream(destination, "wt") ?: error("Cannot write to $destination")
        output.use { target -> file.inputStream().use { it.copyTo(target) } }
    }

    fun shareIntent(): Intent = Intent.createChooser(
        Intent(Intent.ACTION_SEND)
            .setType("application/pdf")
            .putExtra(Intent.EXTRA_STREAM, uri())
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION),
        null,
    )

    fun delete() {
        file.delete()
    }
}

/** Display name and size in bytes of a document, as its provider reports them. */
fun Context.documentInfo(uri: Uri): Pair<String, Long?> {
    val columns = arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
    val info = try {
        contentResolver.query(uri, columns, null, null, null)?.use { cursor ->
            if (!cursor.moveToFirst()) return@use null
            val size = if (cursor.isNull(1)) null else cursor.getLong(1)
            cursor.getString(0) to size
        }
    } catch (error: SecurityException) {
        null
    }
    return info ?: ((uri.lastPathSegment ?: "PDF") to null)
}
