package io.github.mohamadadithya.holypdf

import android.app.Application
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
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
    val task = viewModel.task
    val idle = task.state !is TaskState.Running
    val addImages = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris -> viewModel.add(uris) }
    val pick = { addImages.launch(arrayOf("image/jpeg", "image/png", "image/webp")) }
    ToolScaffold(
        "Images to PDF",
        onBack,
        bottomBar = {
            if (viewModel.files.isNotEmpty()) {
                TaskBar(task, "Make PDF", canStart = true, cancellable = true, onStart = viewModel::start)
            }
        },
    ) {
        if (viewModel.files.isEmpty()) {
            EmptyPicker(R.drawable.ic_image, "Choose images", "JPEG, PNG or WebP. Each image becomes one page.", onClick = pick)
            return@ToolScaffold
        }
        FileList("Pages", viewModel.files, idle, R.drawable.ic_image, viewModel::move, viewModel::remove)
        AddFilesButton("Add images", idle, onClick = pick)
        TaskStatus(task, onOpenFile)
    }
}
