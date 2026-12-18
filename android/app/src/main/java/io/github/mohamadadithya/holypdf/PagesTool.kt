package io.github.mohamadadithya.holypdf

import android.app.Application
import android.graphics.Bitmap
import android.net.Uri
import androidx.annotation.DrawableRes
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Surface
import androidx.compose.material3.TextButton
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.material3.MaterialTheme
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

@Composable
fun PagesScreen(viewModel: PagesViewModel, onBack: () -> Unit, onOpenFile: (Uri) -> Unit) {
    val task = viewModel.task
    val idle = task.state !is TaskState.Running
    val loaded = viewModel.pages.isNotEmpty()
    ToolScaffold(
        "Pages",
        onBack,
        scrollable = false,
        actions = {
            if (loaded) TextButton(onClick = viewModel::resetEdits, enabled = idle) { Text("Reset") }
        },
        bottomBar = {
            if (loaded) {
                Column {
                    if (task.state !is TaskState.Done) EditBar(viewModel, idle)
                    TaskBar(task, "Save as new PDF", canStart = true, cancellable = false, onStart = viewModel::start)
                }
            }
        },
    ) {
        PdfPicker(viewModel.source, idle, viewModel::choose)
        viewModel.openError?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        if (!loaded) return@ToolScaffold
        TaskStatus(task, onOpenFile)
        Hint(
            if (viewModel.selected.isEmpty()) {
                "Tap pages to select them, then rotate, delete or move them."
            } else {
                "${viewModel.selected.size} of ${viewModel.pages.size} pages selected"
            },
        )
        LazyVerticalGrid(
            columns = GridCells.Adaptive(minSize = 104.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
            contentPadding = PaddingValues(bottom = 16.dp),
            modifier = Modifier.weight(1f),
        ) {
            itemsIndexed(viewModel.pages, key = { _, page -> page.index }) { position, page ->
                PageThumbnail(viewModel, page, position, selected = page.index in viewModel.selected, enabled = idle)
            }
        }
    }
}

/** Rotate, delete and move the selected pages. */
@Composable
private fun EditBar(viewModel: PagesViewModel, idle: Boolean) {
    val anySelected = idle && viewModel.selected.isNotEmpty()
    Surface(color = MaterialTheme.colorScheme.surfaceContainer) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp)) {
            EditAction(R.drawable.ic_rotate_left, "Left", anySelected) { viewModel.rotate(-90) }
            EditAction(R.drawable.ic_rotate_right, "Right", anySelected) { viewModel.rotate(90) }
            EditAction(R.drawable.ic_delete, "Delete", idle && viewModel.canDelete, onClick = viewModel::delete)
            EditAction(R.drawable.ic_arrow_upward, "Earlier", idle && viewModel.canMove(-1)) { viewModel.move(-1) }
            EditAction(R.drawable.ic_arrow_downward, "Later", idle && viewModel.canMove(1)) { viewModel.move(1) }
        }
    }
}

@Composable
private fun RowScope.EditAction(@DrawableRes icon: Int, label: String, enabled: Boolean, onClick: () -> Unit) {
    val color = if (enabled) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.onSurface.copy(alpha = 0.38f)
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        modifier = Modifier
            .weight(1f)
            .clip(MaterialTheme.shapes.medium)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(vertical = 8.dp),
    ) {
        Icon(painterResource(icon), contentDescription = null, tint = color)
        Text(label, style = MaterialTheme.typography.labelSmall, color = color)
    }
}

@Composable
private fun PageThumbnail(viewModel: PagesViewModel, page: PageItem, position: Int, selected: Boolean, enabled: Boolean) {
    var bitmap by remember { mutableStateOf<Bitmap?>(null) }
    LaunchedEffect(page.index) { bitmap = viewModel.thumbnail(page.index) }
    val colors = MaterialTheme.colorScheme
    Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(0.8f)
                .clip(MaterialTheme.shapes.medium)
                .background(colors.surfaceContainerHigh)
                .border(if (selected) 3.dp else 1.dp, if (selected) colors.primary else colors.outlineVariant, MaterialTheme.shapes.medium)
                .selectable(selected = selected, enabled = enabled, role = Role.Checkbox) { viewModel.toggle(page.index) }
                .padding(10.dp),
        ) {
            bitmap?.let {
                Image(
                    it.asImageBitmap(),
                    contentDescription = "Page ${page.index + 1}, turned ${page.rotation} degrees",
                    modifier = Modifier.fillMaxSize().rotate(page.rotation.toFloat()),
                )
            }
            if (selected) {
                Box(
                    contentAlignment = Alignment.Center,
                    modifier = Modifier.align(Alignment.TopEnd).size(24.dp).clip(CircleShape).background(colors.primary),
                ) {
                    Icon(painterResource(R.drawable.ic_check), contentDescription = null, tint = colors.onPrimary, modifier = Modifier.size(16.dp))
                }
            }
        }
        val moved = position != page.index
        Text(
            if (moved) "${position + 1} · was ${page.index + 1}" else "${position + 1}",
            style = MaterialTheme.typography.labelMedium,
            color = if (moved) colors.primary else colors.onSurfaceVariant,
        )
    }
}
