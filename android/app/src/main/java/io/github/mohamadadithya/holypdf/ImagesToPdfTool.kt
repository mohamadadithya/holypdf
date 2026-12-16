package io.github.mohamadadithya.holypdf

import android.app.Application
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import io.github.mohamadadithya.holypdf.core.imagesToPdf

class ImagesToPdfViewModel(application: Application) : FileListViewModel(application) {
    fun start() {
        val inputs = files.toList()
        val output = OutputFile(context, "images.pdf")
        task.run(output) {
            imagesToPdf(inputs.map { context.readFd(it.uri) }, output.writeFd(), task.progress)
            TaskState.Done(output, "Made a PDF with ${inputs.size} pages.")
        }
    }
}

@Composable
fun ImagesToPdfScreen(viewModel: ImagesToPdfViewModel, onBack: () -> Unit, onOpenFile: (Uri) -> Unit) {
    val idle = viewModel.task.state !is TaskState.Running
    val addImages = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris -> viewModel.add(uris) }
    ToolScaffold("Images to PDF", onBack) {
        FileList(viewModel.files, idle, viewModel::move, viewModel::remove)
        OutlinedButton(
            onClick = { addImages.launch(arrayOf("image/jpeg", "image/png", "image/webp")) },
            enabled = idle,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text(if (viewModel.files.isEmpty()) "Choose images" else "Add images")
        }
        TaskSection(viewModel.task, "Make PDF", canStart = viewModel.files.isNotEmpty(), cancellable = true, onStart = viewModel::start, onOpenFile = onOpenFile)
    }
}
