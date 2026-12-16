package io.github.mohamadadithya.holypdf

import android.net.Uri
import android.text.format.Formatter
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import io.github.mohamadadithya.holypdf.core.CompressLevel

private val levelDescriptions = mapOf(
    CompressLevel.LOW to "Best quality. Removes unused data only.",
    CompressLevel.MEDIUM to "Balanced. Shrinks large images.",
    CompressLevel.HIGH to "Smallest file. Images lose more detail.",
)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun CompressScreen(viewModel: CompressViewModel, onBack: () -> Unit, onOpenFile: (Uri) -> Unit) {
    val context = LocalContext.current
    val choosePdf = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        uri?.let(viewModel::choose)
    }
    val saveAs = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/pdf")) { uri ->
        uri?.let(viewModel::save)
    }
    val state = viewModel.state
    val running = state is CompressState.Running
    fun size(bytes: Long) = Formatter.formatShortFileSize(context, bytes)

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Compress") },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(painterResource(R.drawable.ic_arrow_back), contentDescription = "Back")
                    }
                },
            )
        },
    ) { padding ->
        Column(
            verticalArrangement = Arrangement.spacedBy(16.dp),
            modifier = Modifier.padding(padding).padding(16.dp).verticalScroll(rememberScrollState()),
        ) {
            val source = viewModel.source
            if (source == null) {
                Button(onClick = { choosePdf.launch(arrayOf("application/pdf")) }, modifier = Modifier.fillMaxWidth()) {
                    Text("Choose PDF")
                }
                return@Column
            }

            ListItem(
                headlineContent = { Text(source.name, maxLines = 1) },
                supportingContent = { source.bytes?.let { Text(size(it)) } },
                trailingContent = {
                    TextButton(onClick = { choosePdf.launch(arrayOf("application/pdf")) }, enabled = !running) { Text("Change") }
                },
            )

            Text("Level", style = MaterialTheme.typography.titleMedium)
            Column(Modifier.selectableGroup()) {
                CompressLevel.entries.forEach { level ->
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .fillMaxWidth()
                            .selectable(
                                selected = viewModel.level == level,
                                enabled = !running,
                                role = Role.RadioButton,
                                onClick = { viewModel.level = level },
                            )
                            .padding(vertical = 4.dp),
                    ) {
                        RadioButton(selected = viewModel.level == level, onClick = null, enabled = !running)
                        Column(Modifier.padding(start = 12.dp)) {
                            Text(level.name.lowercase().replaceFirstChar(Char::uppercase))
                            Text(levelDescriptions.getValue(level), style = MaterialTheme.typography.bodySmall)
                        }
                    }
                }
            }

            when (state) {
                CompressState.Idle -> Button(onClick = viewModel::start, modifier = Modifier.fillMaxWidth()) { Text("Compress") }
                is CompressState.Running -> {
                    Text(if (state.total > 1) "Compressing image ${state.done} of ${state.total - 1}..." else "Compressing...")
                    LinearProgressIndicator(progress = { state.done.toFloat() / state.total }, modifier = Modifier.fillMaxWidth())
                    OutlinedButton(onClick = viewModel::cancel, modifier = Modifier.fillMaxWidth()) { Text("Cancel") }
                }
                is CompressState.Failed -> {
                    Text(state.message, color = MaterialTheme.colorScheme.error)
                    Button(onClick = viewModel::start, modifier = Modifier.fillMaxWidth()) { Text("Try again") }
                }
                is CompressState.Done -> {
                    val result = state.result
                    val original = result.originalBytes.toLong()
                    val compressed = result.compressedBytes.toLong()
                    if (compressed < original) {
                        val saved = 100 - compressed * 100 / original
                        Text("${size(original)} → ${size(compressed)} ($saved% smaller)", style = MaterialTheme.typography.titleMedium)
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Button(onClick = { saveAs.launch(state.output.file.name) }) { Text("Save as…") }
                            OutlinedButton(onClick = { context.startActivity(state.output.shareIntent()) }) { Text("Share") }
                            OutlinedButton(onClick = { onOpenFile(viewModel.savedTo ?: state.output.uri()) }) { Text("Open") }
                        }
                        viewModel.savedTo?.let { Text("Saved.") }
                    } else {
                        Text("This level cannot make this PDF smaller. Try a higher level.")
                    }
                    TextButton(onClick = viewModel::start) { Text("Compress again") }
                }
            }
        }
    }
}
