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
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.foundation.layout.fillMaxWidth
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

@Composable
fun SplitScreen(viewModel: SplitViewModel, onBack: () -> Unit, onOpenFile: (Uri) -> Unit) {
    val idle = viewModel.task.state !is TaskState.Running
    val chooseFolder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { folder ->
        folder?.let(viewModel::start)
    }
    ToolScaffold("Split", onBack) {
        PdfPicker(viewModel.source, idle, viewModel::choose)
        val pageCount = viewModel.pageCount
        if (viewModel.source == null) return@ToolScaffold
        if (pageCount == null) {
            Text("Reading the PDF… A password-protected PDF must be unlocked first.")
            return@ToolScaffold
        }
        OutlinedTextField(
            value = viewModel.ranges,
            onValueChange = { viewModel.ranges = it },
            label = { Text("Pages, e.g. 1-3, 5, 8-$pageCount") },
            supportingText = { Text("Each range becomes its own PDF. This PDF has $pageCount pages.") },
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Ascii),
            enabled = idle,
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
        )
        TaskSection(
            viewModel.task,
            "Choose folder and split",
            canStart = viewModel.ranges.isNotBlank(),
            cancellable = true,
            onStart = { chooseFolder.launch(null) },
            onOpenFile = onOpenFile,
        )
    }
}
