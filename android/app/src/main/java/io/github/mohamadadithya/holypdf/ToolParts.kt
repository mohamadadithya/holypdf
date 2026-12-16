package io.github.mohamadadithya.holypdf

import android.net.Uri
import android.text.format.Formatter
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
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

/**
 * A tool page: a back button, a title, and a column of content. The column scrolls unless
 * `scrollable` is false, for content that scrolls itself, such as a grid.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ToolScaffold(title: String, onBack: () -> Unit, scrollable: Boolean = true, content: @Composable ColumnScope.() -> Unit) {
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(title) },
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
            modifier = Modifier.padding(padding).padding(16.dp).then(if (scrollable) Modifier.verticalScroll(rememberScrollState()) else Modifier),
            content = content,
        )
    }
}

/** The chosen PDF with a button to change it, or a button to choose one. */
@Composable
fun PdfPicker(source: SourceFile?, enabled: Boolean, onPick: (Uri) -> Unit) {
    val context = LocalContext.current
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri -> uri?.let(onPick) }
    if (source == null) {
        Button(onClick = { launcher.launch(arrayOf("application/pdf")) }, modifier = Modifier.fillMaxWidth()) {
            Text("Choose PDF")
        }
        return
    }
    ListItem(
        headlineContent = { Text(source.name, maxLines = 1) },
        supportingContent = { source.bytes?.let { Text(Formatter.formatShortFileSize(context, it)) } },
        trailingContent = {
            TextButton(onClick = { launcher.launch(arrayOf("application/pdf")) }, enabled = enabled) { Text("Change") }
        },
    )
}

/** A list of files the user can reorder and remove from. */
@Composable
fun FileList(files: List<SourceFile>, enabled: Boolean, onMove: (from: Int, to: Int) -> Unit, onRemove: (Int) -> Unit) {
    files.forEachIndexed { index, file ->
        ListItem(
            headlineContent = { Text("${index + 1}. ${file.name}", maxLines = 1) },
            trailingContent = {
                Row {
                    IconButton(onClick = { onMove(index, index - 1) }, enabled = enabled && index > 0) {
                        Icon(painterResource(R.drawable.ic_expand_less), contentDescription = "Move ${file.name} up")
                    }
                    IconButton(onClick = { onMove(index, index + 1) }, enabled = enabled && index < files.lastIndex) {
                        Icon(painterResource(R.drawable.ic_expand_more), contentDescription = "Move ${file.name} down")
                    }
                    IconButton(onClick = { onRemove(index) }, enabled = enabled) {
                        Icon(painterResource(R.drawable.ic_close), contentDescription = "Remove ${file.name}")
                    }
                }
            },
        )
    }
}

/** A group of radio buttons, one per option. */
@Composable
fun <T> Choice(title: String, options: List<T>, selected: T, enabled: Boolean, label: (T) -> String, onSelect: (T) -> Unit) {
    Text(title, style = MaterialTheme.typography.titleMedium)
    Column(Modifier.selectableGroup()) {
        options.forEach { option ->
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier
                    .fillMaxWidth()
                    .selectable(selected = option == selected, enabled = enabled, role = Role.RadioButton, onClick = { onSelect(option) })
                    .padding(vertical = 8.dp),
            ) {
                RadioButton(selected = option == selected, onClick = null, enabled = enabled)
                Text(label(option), modifier = Modifier.padding(start = 12.dp))
            }
        }
    }
}

/**
 * The run button, then progress, then the result: a message and, when the tool made a file,
 * Save as, Share and Open.
 */
@Composable
fun TaskSection(task: ToolTask, startLabel: String, canStart: Boolean, cancellable: Boolean, onStart: () -> Unit, onOpenFile: (Uri) -> Unit) {
    val context = LocalContext.current
    val saveAs = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/pdf")) { uri ->
        uri?.let(task::save)
    }
    when (val state = task.state) {
        TaskState.Idle -> Button(onClick = onStart, enabled = canStart, modifier = Modifier.fillMaxWidth()) { Text(startLabel) }
        is TaskState.Running -> {
            if (state.total > 0) {
                Text("Working… ${state.done} of ${state.total}")
                LinearProgressIndicator(progress = { state.done.toFloat() / state.total }, modifier = Modifier.fillMaxWidth())
            } else {
                Text("Working…")
                LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
            }
            if (cancellable) {
                OutlinedButton(onClick = task::cancel, modifier = Modifier.fillMaxWidth()) { Text("Cancel") }
            }
        }
        is TaskState.Failed -> {
            Text(state.message, color = MaterialTheme.colorScheme.error)
            Button(onClick = onStart, enabled = canStart, modifier = Modifier.fillMaxWidth()) { Text("Try again") }
        }
        is TaskState.Done -> {
            Text(state.message, style = MaterialTheme.typography.titleMedium)
            state.output?.let { output ->
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(onClick = { saveAs.launch(output.file.name) }) { Text("Save as…") }
                    OutlinedButton(onClick = { context.startActivity(output.shareIntent()) }) { Text("Share") }
                    OutlinedButton(onClick = { onOpenFile(task.savedTo ?: output.uri()) }) { Text("Open") }
                }
                task.savedTo?.let { Text("Saved.") }
            }
            TextButton(onClick = task::reset) { Text("Start over") }
        }
    }
}
