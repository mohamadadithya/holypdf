package io.github.mohamadadithya.holypdf

import android.app.Application
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import io.github.mohamadadithya.holypdf.core.Document
import io.github.mohamadadithya.holypdf.core.ExportFormat
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import java.io.IOException
import java.util.concurrent.atomic.AtomicInteger

private const val EXPORT_WORKERS = 3

class PdfToImagesViewModel(application: Application) : AndroidViewModel(application) {
    private val context get() = getApplication<Application>()
    val task = ToolTask(viewModelScope, application)

    var source by mutableStateOf<SourceFile?>(null)
        private set
    var format by mutableStateOf(ExportFormat.JPEG)
    var dpi by mutableIntStateOf(150)

    fun choose(uri: Uri) {
        source = context.sourceFile(uri)
        task.reset()
    }

    /** Saves every page as an image into `folder`. */
    fun start(folder: Uri) {
        val source = source ?: return
        val (extension, mimeType) = if (format == ExportFormat.JPEG) "jpg" to "image/jpeg" else "png" to "image/png"
        task.run(output = null) {
            Document.open(context.readFd(source.uri), null).use { document ->
                val count = document.pageCount().toInt()
                val next = AtomicInteger(0)
                val saved = AtomicInteger(0)
                // The core renders one page at a time but encodes outside its lock, so a few
                // workers keep rendering busy while others encode and write.
                coroutineScope {
                    repeat(EXPORT_WORKERS) {
                        launch {
                            while (!task.isCancelled) {
                                val index = next.getAndIncrement()
                                if (index >= count) break
                                val bytes = document.exportPage(index.toUInt(), dpi.toUInt(), format)
                                val name = "${source.baseName}-page-${(index + 1).toString().padStart(count.toString().length, '0')}.$extension"
                                val target = context.createDocumentIn(folder, name, mimeType)
                                val stream = context.contentResolver.openOutputStream(target) ?: throw IOException("Cannot write $name")
                                stream.use { it.write(bytes) }
                                synchronized(saved) { task.report(saved.incrementAndGet(), count) }
                            }
                        }
                    }
                }
                if (task.isCancelled) return@run TaskState.Done(null, "Stopped after ${saved.get()} of $count images.")
                TaskState.Done(null, "Saved $count images to the folder you chose.")
            }
        }
    }

    override fun onCleared() = task.cancel()
}

@Composable
fun PdfToImagesScreen(viewModel: PdfToImagesViewModel, onBack: () -> Unit, onOpenFile: (Uri) -> Unit) {
    val task = viewModel.task
    val idle = task.state !is TaskState.Running
    val chooseFolder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { folder ->
        folder?.let(viewModel::start)
    }
    ToolScaffold(
        "PDF to images",
        onBack,
        bottomBar = {
            if (viewModel.source != null) {
                TaskBar(task, "Choose folder and export", canStart = true, cancellable = true, onStart = { chooseFolder.launch(null) })
            }
        },
    ) {
        PdfPicker(viewModel.source, idle, viewModel::choose)
        if (viewModel.source == null) return@ToolScaffold
        Choice(
            "Format",
            ExportFormat.entries,
            viewModel.format,
            idle,
            label = { if (it == ExportFormat.JPEG) "JPEG" else "PNG" },
            detail = { if (it == ExportFormat.JPEG) "Smaller files, best for photos." else "Sharp text and lines, larger files." },
        ) { viewModel.format = it }
        Choice(
            "Resolution",
            listOf(72, 150, 300),
            viewModel.dpi,
            idle,
            label = { "$it DPI" },
            detail = { dpiDetails[it] },
        ) { viewModel.dpi = it }
        TaskStatus(task, onOpenFile)
    }
}

private val dpiDetails = mapOf(
    72 to "For quick previews on screen.",
    150 to "Good for sharing and most screens.",
    300 to "For printing. Large files.",
)
