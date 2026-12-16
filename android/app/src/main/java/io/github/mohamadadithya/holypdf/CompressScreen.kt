package io.github.mohamadadithya.holypdf

import android.net.Uri
import androidx.compose.runtime.Composable
import io.github.mohamadadithya.holypdf.core.CompressLevel

private val levelLabels = mapOf(
    CompressLevel.LOW to "Low: best quality, removes unused data only",
    CompressLevel.MEDIUM to "Medium: balanced, shrinks large images",
    CompressLevel.HIGH to "High: smallest file, images lose more detail",
)

@Composable
fun CompressScreen(viewModel: CompressViewModel, onBack: () -> Unit, onOpenFile: (Uri) -> Unit) {
    val idle = viewModel.task.state !is TaskState.Running
    ToolScaffold("Compress", onBack) {
        PdfPicker(viewModel.source, idle, viewModel::choose)
        if (viewModel.source == null) return@ToolScaffold
        Choice("Level", CompressLevel.entries, viewModel.level, idle, levelLabels::getValue) { viewModel.level = it }
        TaskSection(viewModel.task, "Compress", canStart = true, cancellable = true, onStart = viewModel::start, onOpenFile = onOpenFile)
    }
}
