package io.github.mohamadadithya.holypdf

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import androidx.core.content.FileProvider
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException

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

/** A document the user picked: where it is, its name, and its size in bytes when known. */
data class SourceFile(val uri: Uri, val name: String, val bytes: Long?)

fun Context.sourceFile(uri: Uri): SourceFile {
    val (name, bytes) = documentInfo(uri)
    return SourceFile(uri, name, bytes)
}

/** A read-only descriptor for the Rust core, which takes ownership of it. */
fun Context.readFd(uri: Uri): Int =
    contentResolver.openFileDescriptor(uri, "r")?.detachFd() ?: throw FileNotFoundException(uri.toString())

/** A write descriptor for the Rust core, which takes ownership of it. */
fun Context.writeFd(uri: Uri): Int =
    contentResolver.openFileDescriptor(uri, "wt")?.detachFd() ?: throw FileNotFoundException(uri.toString())

/** Creates a new file in a folder the user picked. The provider renames it if the name is taken. */
fun Context.createDocumentIn(tree: Uri, name: String, mimeType: String): Uri {
    val folder = DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
    return DocumentsContract.createDocument(contentResolver, folder, mimeType, name) ?: throw IOException("Cannot create $name")
}

/** The name without a trailing ".pdf", for naming derived files. */
val SourceFile.baseName: String get() = name.removeSuffix(".pdf").removeSuffix(".PDF")
