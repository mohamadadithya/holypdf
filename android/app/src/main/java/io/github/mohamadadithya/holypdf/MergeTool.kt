package io.github.mohamadadithya.holypdf

import android.app.Application
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateListOf
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import io.github.mohamadadithya.holypdf.core.merge

/** Files picked for a tool that takes several inputs in an order the user sets. */
open class FileListViewModel(application: Application) : AndroidViewModel(application) {
    protected val context get() = getApplication<Application>()
    val task = ToolTask(viewModelScope, application)
    val files = mutableStateListOf<SourceFile>()

    fun add(uris: List<Uri>) {
        files += uris.map(context::sourceFile)
        task.reset()
    }

    fun move(from: Int, to: Int) {
        files.add(to, files.removeAt(from))
        task.reset()
    }

    fun remove(index: Int) {
        files.removeAt(index)
        task.reset()
    }

    override fun onCleared() = task.cancel()
}

class MergeViewModel(application: Application) : FileListViewModel(application) {
    fun start() {
        val inputs = files.toList()
        val output = OutputFile(context, "merged.pdf")
        task.run(output) {
            merge(inputs.map { context.readFd(it.uri) }, output.writeFd(), task.progress)
            TaskState.Done(output, "Merged ${inputs.size} PDFs.")
        }
    }
}

@Composable
fun MergeScreen(viewModel: MergeViewModel, onBack: () -> Unit, onOpenFile: (Uri) -> Unit) {
    val task = viewModel.task
    val idle = task.state !is TaskState.Running
    val addPdfs = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris -> viewModel.add(uris) }
    val pick = { addPdfs.launch(arrayOf("application/pdf")) }
    ToolScaffold(
        "Merge",
        onBack,
        bottomBar = {
            if (viewModel.files.isNotEmpty()) {
                TaskBar(task, "Merge ${viewModel.files.size} PDFs", canStart = viewModel.files.size >= 2, cancellable = true, onStart = viewModel::start)
            }
        },
    ) {
        if (viewModel.files.isEmpty()) {
            EmptyPicker(R.drawable.ic_call_merge, "Choose PDFs", "Pick two or more. You can reorder them next.", onClick = pick)
            return@ToolScaffold
        }
        FileList("Order", viewModel.files, idle, R.drawable.ic_picture_as_pdf, viewModel::move, viewModel::remove)
        AddFilesButton("Add PDFs", idle, onClick = pick)
        if (viewModel.files.size == 1) Hint("Add at least one more PDF to merge.")
        TaskStatus(task, onOpenFile)
    }
}
