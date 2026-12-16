package io.github.mohamadadithya.holypdf

import android.app.Application
import android.graphics.Bitmap
import android.net.Uri
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import io.github.mohamadadithya.holypdf.core.Document
import io.github.mohamadadithya.holypdf.core.PageEdit
import io.github.mohamadadithya.holypdf.core.PdfException
import io.github.mohamadadithya.holypdf.core.rearrange
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.nio.ByteBuffer

private const val THUMBNAIL_WIDTH = 300

/** One page of the edited PDF: which original page it is and how far it is turned. */
data class PageItem(val index: Int, val rotation: Int)

class PagesViewModel(application: Application) : AndroidViewModel(application) {
    private val context get() = getApplication<Application>()
    private val pdfDispatcher = Dispatchers.IO.limitedParallelism(1)
    private val thumbnails = mutableMapOf<Int, Bitmap>()
    private var document: Document? = null
    val task = ToolTask(viewModelScope, application)

    var source by mutableStateOf<SourceFile?>(null)
        private set
    var openError by mutableStateOf<String?>(null)
        private set
    val pages = mutableStateListOf<PageItem>()

    /** Original indices of the selected pages. */
    val selected = mutableStateListOf<Int>()

    fun choose(uri: Uri) {
        source = context.sourceFile(uri)
        task.reset()
        closeDocument()
        pages.clear()
        selected.clear()
        openError = null
        viewModelScope.launch {
            try {
                val opened = withContext(pdfDispatcher) { Document.open(context.readFd(uri), null) }
                document = opened
                pages += (0 until opened.pageCount().toInt()).map { PageItem(it, 0) }
            } catch (error: PdfException.PasswordRequired) {
                openError = "This PDF is password protected. Remove its password with Unlock first."
            } catch (error: PdfException) {
                openError = "This file could not be opened as a PDF."
            }
        }
    }

    suspend fun thumbnail(index: Int): Bitmap? {
        thumbnails[index]?.let { return it }
        val document = document ?: return null
        return withContext(pdfDispatcher) {
            val page = document.renderPage(index.toUInt(), THUMBNAIL_WIDTH.toUInt())
            Bitmap.createBitmap(page.width.toInt(), page.height.toInt(), Bitmap.Config.ARGB_8888).apply {
                copyPixelsFromBuffer(ByteBuffer.wrap(page.pixels))
            }
        }.also { thumbnails[index] = it }
    }

    fun toggle(index: Int) {
        if (!selected.remove(index)) selected += index
    }

    fun rotate(degrees: Int) = edit {
        pages.replaceAll { if (it.index in selected) it.copy(rotation = (it.rotation + degrees).mod(360)) else it }
    }

    val canDelete get() = selected.isNotEmpty() && selected.size < pages.size

    fun delete() = edit {
        pages.removeAll { it.index in selected }
        selected.clear()
    }

    /** Moves the one selected page `by` places, -1 for earlier and 1 for later. */
    fun move(by: Int) = edit {
        val from = pages.indexOfFirst { it.index == selected.single() }
        val to = (from + by).coerceIn(0, pages.lastIndex)
        pages.add(to, pages.removeAt(from))
    }

    fun canMove(by: Int): Boolean {
        val only = selected.singleOrNull() ?: return false
        val position = pages.indexOfFirst { it.index == only }
        return position + by in pages.indices
    }

    fun resetEdits() = edit {
        val count = document?.pageCount()?.toInt() ?: return@edit
        pages.clear()
        pages += (0 until count).map { PageItem(it, 0) }
        selected.clear()
    }

    fun start() {
        val source = source ?: return
        val edits = pages.map { PageEdit(it.index.toUInt(), it.rotation) }
        val output = OutputFile(context, "${source.baseName}-edited.pdf")
        task.run(output) {
            rearrange(context.readFd(source.uri), output.writeFd(), edits)
            TaskState.Done(output, "Made a PDF with ${edits.size} pages.")
        }
    }

    private fun edit(change: () -> Unit) {
        change()
        task.reset()
    }

    private fun closeDocument() {
        document?.close()
        document = null
        thumbnails.clear()
    }

    override fun onCleared() {
        task.cancel()
        closeDocument()
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun PagesScreen(viewModel: PagesViewModel, onBack: () -> Unit, onOpenFile: (Uri) -> Unit) {
    val idle = viewModel.task.state !is TaskState.Running
    ToolScaffold("Pages", onBack, scrollable = false) {
        PdfPicker(viewModel.source, idle, viewModel::choose)
        viewModel.openError?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        if (viewModel.pages.isEmpty()) return@ToolScaffold

        Text(if (viewModel.selected.isEmpty()) "Tap pages to select them." else "${viewModel.selected.size} selected")
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            val anySelected = idle && viewModel.selected.isNotEmpty()
            OutlinedButton(onClick = { viewModel.rotate(-90) }, enabled = anySelected) { Text("Rotate left") }
            OutlinedButton(onClick = { viewModel.rotate(90) }, enabled = anySelected) { Text("Rotate right") }
            OutlinedButton(onClick = viewModel::delete, enabled = idle && viewModel.canDelete) { Text("Delete") }
            OutlinedButton(onClick = { viewModel.move(-1) }, enabled = idle && viewModel.canMove(-1)) { Text("Move earlier") }
            OutlinedButton(onClick = { viewModel.move(1) }, enabled = idle && viewModel.canMove(1)) { Text("Move later") }
            OutlinedButton(onClick = viewModel::resetEdits, enabled = idle) { Text("Reset") }
        }
        LazyVerticalGrid(
            columns = GridCells.Adaptive(minSize = 104.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
            modifier = Modifier.weight(1f),
        ) {
            itemsIndexed(viewModel.pages, key = { _, page -> page.index }) { position, page ->
                PageThumbnail(viewModel, page, position, selected = page.index in viewModel.selected, enabled = idle)
            }
        }
        TaskSection(viewModel.task, "Save as new PDF", canStart = true, cancellable = false, onStart = viewModel::start, onOpenFile = onOpenFile)
    }
}

@Composable
private fun PageThumbnail(viewModel: PagesViewModel, page: PageItem, position: Int, selected: Boolean, enabled: Boolean) {
    var bitmap by remember { mutableStateOf<Bitmap?>(null) }
    LaunchedEffect(page.index) { bitmap = viewModel.thumbnail(page.index) }
    val border = if (selected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        Box(
            contentAlignment = Alignment.Center,
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(1f)
                .border(if (selected) 3.dp else 1.dp, border, MaterialTheme.shapes.small)
                .clickable(enabled = enabled) { viewModel.toggle(page.index) }
                .padding(6.dp),
        ) {
            bitmap?.let {
                Image(
                    it.asImageBitmap(),
                    contentDescription = "Page ${page.index + 1}, turned ${page.rotation} degrees",
                    modifier = Modifier.fillMaxSize().rotate(page.rotation.toFloat()).background(Color.White),
                )
            }
        }
        Text("${position + 1} (page ${page.index + 1})", style = MaterialTheme.typography.bodySmall)
    }
}
