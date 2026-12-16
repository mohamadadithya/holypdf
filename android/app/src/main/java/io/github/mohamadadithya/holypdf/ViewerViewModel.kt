package io.github.mohamadadithya.holypdf

import android.app.Application
import android.content.Intent
import android.graphics.Bitmap
import android.net.Uri
import android.provider.OpenableColumns
import android.util.LruCache
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import io.github.mohamadadithya.holypdf.core.Document
import io.github.mohamadadithya.holypdf.core.PageSize
import io.github.mohamadadithya.holypdf.core.PdfException
import io.github.mohamadadithya.holypdf.core.SearchHit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.FileNotFoundException
import java.nio.ByteBuffer

sealed interface ViewerState {
    data object Loading : ViewerState
    data class NeedsPassword(val wrongPassword: Boolean) : ViewerState
    data class Failed(val message: String) : ViewerState
    data class Ready(val pageSizes: List<PageSize>) : ViewerState
}

class ViewerViewModel(application: Application, private val uri: Uri) : AndroidViewModel(application) {
    private val context get() = getApplication<Application>()
    private val recentFiles = RecentFiles(application)

    // PDFium runs one call at a time anyway; one thread keeps queued renders from piling up threads.
    private val pdfDispatcher = Dispatchers.IO.limitedParallelism(1)
    private val bitmapCache = object : LruCache<Pair<Int, Int>, Bitmap>((Runtime.getRuntime().maxMemory() / 4).toInt()) {
        override fun sizeOf(key: Pair<Int, Int>, value: Bitmap) = value.byteCount
    }
    private var document: Document? = null

    val name: String = displayName(uri)
    var state by mutableStateOf<ViewerState>(ViewerState.Loading)
        private set
    var searchHits by mutableStateOf<List<SearchHit>?>(null)
        private set

    init {
        open(password = null)
    }

    fun open(password: String?) {
        state = ViewerState.Loading
        viewModelScope.launch {
            state = withContext(pdfDispatcher) { load(password) }
        }
    }

    /** Renders page `index` at `width` pixels, from the cache when it is there. */
    suspend fun render(index: Int, width: Int): Bitmap? {
        val key = index to width
        bitmapCache.get(key)?.let { return it }
        val document = document ?: return null
        return withContext(pdfDispatcher) {
            val page = document.renderPage(index.toUInt(), width.toUInt())
            Bitmap.createBitmap(page.width.toInt(), page.height.toInt(), Bitmap.Config.ARGB_8888).apply {
                copyPixelsFromBuffer(ByteBuffer.wrap(page.pixels))
                bitmapCache.put(key, this)
            }
        }
    }

    fun search(query: String) {
        val document = document ?: return
        viewModelScope.launch {
            searchHits = withContext(pdfDispatcher) { document.search(query) }
        }
    }

    fun clearSearch() {
        searchHits = null
    }

    override fun onCleared() {
        document?.close()
        bitmapCache.evictAll()
    }

    private fun load(password: String?): ViewerState {
        val descriptor = try {
            context.contentResolver.openFileDescriptor(uri, "r")
        } catch (error: FileNotFoundException) {
            null
        } catch (error: SecurityException) {
            null
        }
        if (descriptor == null) {
            recentFiles.remove(uri)
            return ViewerState.Failed("The file is gone or HolyPDF can no longer read it.")
        }
        return try {
            val opened = Document.open(descriptor.detachFd(), password)
            document = opened
            rememberFile()
            ViewerState.Ready(opened.pageSizes())
        } catch (error: PdfException.PasswordRequired) {
            ViewerState.NeedsPassword(wrongPassword = false)
        } catch (error: PdfException.WrongPassword) {
            ViewerState.NeedsPassword(wrongPassword = true)
        } catch (error: PdfException) {
            ViewerState.Failed("This file could not be opened: ${error.message}")
        }
    }

    private fun rememberFile() {
        try {
            context.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
        } catch (error: SecurityException) {
            // The provider does not offer lasting access; the file stays openable for this session only.
            return
        }
        recentFiles.add(uri, name)
    }

    private fun displayName(uri: Uri): String {
        val name = try {
            context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
                if (cursor.moveToFirst()) cursor.getString(0) else null
            }
        } catch (error: SecurityException) {
            null
        }
        return name ?: uri.lastPathSegment ?: "PDF"
    }
}
