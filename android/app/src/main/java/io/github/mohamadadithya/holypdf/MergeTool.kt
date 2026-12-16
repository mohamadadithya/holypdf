package io.github.mohamadadithya.holypdf

import android.app.Application
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.ui.Modifier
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
    val idle = viewModel.task.state !is TaskState.Running
    val addPdfs = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris -> viewModel.add(uris) }
    ToolScaffold("Merge", onBack) {
        FileList(viewModel.files, idle, viewModel::move, viewModel::remove)
        OutlinedButton(onClick = { addPdfs.launch(arrayOf("application/pdf")) }, enabled = idle, modifier = Modifier.fillMaxWidth()) {
            Text(if (viewModel.files.isEmpty()) "Choose PDFs" else "Add PDFs")
        }
        if (viewModel.files.size == 1) Text("Add at least one more PDF.")
        TaskSection(viewModel.task, "Merge", canStart = viewModel.files.size >= 2, cancellable = true, onStart = viewModel::start, onOpenFile = onOpenFile)
    }
}
