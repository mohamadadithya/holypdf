package io.github.mohamadadithya.holypdf

import android.app.Application
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.ui.unit.dp
import androidx.compose.ui.text.input.KeyboardType
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import io.github.mohamadadithya.holypdf.core.Document
import io.github.mohamadadithya.holypdf.core.PageEdit
import io.github.mohamadadithya.holypdf.core.PdfException
import io.github.mohamadadithya.holypdf.core.parsePageRanges
import io.github.mohamadadithya.holypdf.core.rearrange
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

class SplitViewModel(application: Application) : AndroidViewModel(application) {
    private val context get() = getApplication<Application>()
    val task = ToolTask(viewModelScope, application)

    var source by mutableStateOf<SourceFile?>(null)
        private set
    var pageCount by mutableStateOf<Int?>(null)
        private set
    var ranges by mutableStateOf("")

    fun choose(uri: Uri) {
        val picked = context.sourceFile(uri)
        source = picked
        pageCount = null
        task.reset()
        viewModelScope.launch {
            pageCount = withContext(Dispatchers.IO) {
                try {
                    Document.open(context.readFd(picked.uri), null).use { it.pageCount().toInt() }
                } catch (error: PdfException) {
                    null
                }
            }
        }
    }

    /** Writes one PDF per range into `folder`. */
    fun start(folder: Uri) {
        val source = source ?: return
        val pageCount = pageCount ?: return
        task.run(output = null) {
            val groups = parsePageRanges(ranges, pageCount.toUInt())
            groups.forEachIndexed { index, pages ->
                if (task.isCancelled) return@run TaskState.Done(null, "Stopped after $index of ${groups.size} files.")
                task.report(index, groups.size)
                val name = "${source.baseName}-pages-${label(pages)}.pdf"
                val target = context.createDocumentIn(folder, name, "application/pdf")
                rearrange(context.readFd(source.uri), context.writeFd(target), pages.map { PageEdit(it, 0) })
            }
            TaskState.Done(null, "Saved ${groups.size} PDFs to the folder you chose.")
        }
    }

    private fun label(pages: List<UInt>): String {
        val first = pages.first() + 1u
        val last = pages.last() + 1u
        return if (first == last) "$first" else "$first-$last"
    }

    override fun onCleared() = task.cancel()
}

/** What the typed ranges will make: a summary of the files, or why they cannot be read. */
private fun rangesPreview(text: String, pageCount: Int): Result<String> = runCatching {
    val groups = parsePageRanges(text, pageCount.toUInt())
    val labels = groups.joinToString(" · ") { pages ->
        val first = pages.first() + 1u
        val last = pages.last() + 1u
        if (first == last) "$first" else "$first–$last"
    }
    if (groups.size == 1) "Makes 1 PDF: pages $labels" else "Makes ${groups.size} PDFs: $labels"
}

@Composable
fun SplitScreen(viewModel: SplitViewModel, onBack: () -> Unit, onOpenFile: (Uri) -> Unit) {
    val task = viewModel.task
    val idle = task.state !is TaskState.Running
    val pageCount = viewModel.pageCount
    val preview = remember(viewModel.ranges, pageCount) { pageCount?.let { rangesPreview(viewModel.ranges, it) } }
    val chooseFolder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { folder ->
        folder?.let(viewModel::start)
    }
    ToolScaffold(
        "Split",
        onBack,
        bottomBar = {
            if (pageCount != null) {
                TaskBar(task, "Choose folder and split", canStart = preview?.isSuccess == true, cancellable = true, onStart = { chooseFolder.launch(null) })
            }
        },
    ) {
        PdfPicker(viewModel.source, idle, viewModel::choose)
        if (viewModel.source == null) return@ToolScaffold
        if (pageCount == null) {
            Hint("Reading the PDF… A password-protected PDF must be unlocked first.")
            return@ToolScaffold
        }
        Section("Pages to keep") {
            val error = preview?.exceptionOrNull()?.takeIf { viewModel.ranges.isNotBlank() }
            OutlinedTextField(
                value = viewModel.ranges,
                onValueChange = { viewModel.ranges = it },
                label = { Text("Page ranges") },
                placeholder = { Text("1-3, 5, 8-$pageCount") },
                supportingText = {
                    val message = when {
                        error is PdfException.InvalidInput -> error.reason.replaceFirstChar(Char::uppercase)
                        error != null -> "These ranges cannot be read."
                        viewModel.ranges.isBlank() -> "Each range becomes its own PDF. This one has $pageCount pages."
                        else -> preview?.getOrNull().orEmpty()
                    }
                    Text(message)
                },
                isError = error != null,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Ascii),
                enabled = idle,
                singleLine = true,
                modifier = Modifier.fillMaxWidth().padding(16.dp),
            )
        }
        TaskStatus(task, onOpenFile)
    }
}
