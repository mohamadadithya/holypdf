package io.github.mohamadadithya.holypdf

import android.net.Uri
import androidx.compose.runtime.Composable
import io.github.mohamadadithya.holypdf.core.CompressLevel

private val levelTitles = mapOf(
    CompressLevel.LOW to "Low",
    CompressLevel.MEDIUM to "Medium (recommended)",
    CompressLevel.HIGH to "High",
)

private val levelDetails = mapOf(
    CompressLevel.LOW to "Best quality. Removes unused data only.",
    CompressLevel.MEDIUM to "Balanced. Shrinks large images.",
    CompressLevel.HIGH to "Smallest file. Images lose more detail.",
)

@Composable
fun CompressScreen(viewModel: CompressViewModel, onBack: () -> Unit, onOpenFile: (Uri) -> Unit) {
    val task = viewModel.task
    val idle = task.state !is TaskState.Running
    ToolScaffold(
        "Compress",
        onBack,
        bottomBar = {
            if (viewModel.source != null) TaskBar(task, "Compress", canStart = true, cancellable = true, onStart = viewModel::start)
        },
    ) {
        PdfPicker(viewModel.source, idle, viewModel::choose)
        if (viewModel.source == null) return@ToolScaffold
        Choice("Level", CompressLevel.entries, viewModel.level, idle, levelTitles::getValue, levelDetails::get) { viewModel.level = it }
        TaskStatus(task, onOpenFile)
    }
}
