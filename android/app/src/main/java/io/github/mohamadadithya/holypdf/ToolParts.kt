package io.github.mohamadadithya.holypdf

import android.net.Uri
import android.text.format.Formatter
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedCard
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** An icon on a rounded tile, the app's mark for tools and files. */
@Composable
fun IconTile(@DrawableRes icon: Int, container: Color, content: Color, size: Dp = 48.dp) {
    Box(
        contentAlignment = Alignment.Center,
        modifier = Modifier.size(size).clip(MaterialTheme.shapes.medium).background(container),
    ) {
        Icon(painterResource(icon), contentDescription = null, tint = content, modifier = Modifier.size(size / 2))
    }
}

/** The tile that stands for a PDF file in lists. */
@Composable
fun FileBadge(@DrawableRes icon: Int = R.drawable.ic_picture_as_pdf) {
    IconTile(icon, MaterialTheme.colorScheme.primaryContainer, MaterialTheme.colorScheme.onPrimaryContainer, size = 40.dp)
}

/**
 * A tool page: a back button and title, a column of content, and a bar pinned to the bottom
 * for the main action. The column scrolls unless `scrollable` is false, for content that
 * scrolls itself, such as a grid.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ToolScaffold(
    title: String,
    onBack: () -> Unit,
    bottomBar: @Composable () -> Unit = {},
    scrollable: Boolean = true,
    actions: @Composable RowScope.() -> Unit = {},
    content: @Composable ColumnScope.() -> Unit,
) {
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(title, fontWeight = FontWeight.SemiBold) },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(painterResource(R.drawable.ic_arrow_back), contentDescription = "Back")
                    }
                },
                actions = actions,
            )
        },
        bottomBar = bottomBar,
    ) { padding ->
        Column(
            verticalArrangement = Arrangement.spacedBy(20.dp),
            modifier = Modifier
                .padding(padding)
                .then(if (scrollable) Modifier.verticalScroll(rememberScrollState()) else Modifier)
                .padding(horizontal = 16.dp, vertical = 8.dp),
            content = content,
        )
    }
}

/** A titled group of controls on a card. */
@Composable
fun Section(title: String, content: @Composable ColumnScope.() -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            title,
            style = MaterialTheme.typography.labelLarge,
            color = MaterialTheme.colorScheme.primary,
            modifier = Modifier.padding(start = 4.dp),
        )
        Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow), content = content)
    }
}

/** The chosen PDF with a button to change it, or a large target to choose one. */
@Composable
fun PdfPicker(source: SourceFile?, enabled: Boolean, onPick: (Uri) -> Unit) {
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri -> uri?.let(onPick) }
    val pick = { launcher.launch(arrayOf("application/pdf")) }
    if (source == null) {
        EmptyPicker(R.drawable.ic_folder_open, "Choose a PDF", "Your original file is never changed.", onClick = pick)
        return
    }
    Section("File") {
        FileRow(source, trailing = { TextButton(onClick = pick, enabled = enabled) { Text("Change") } })
    }
}

/** A large, dashed-looking target that opens a picker. */
@Composable
fun EmptyPicker(@DrawableRes icon: Int, title: String, hint: String, onClick: () -> Unit) {
    OutlinedCard(onClick = onClick, shape = MaterialTheme.shapes.large, modifier = Modifier.fillMaxWidth()) {
        Column(
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(8.dp),
            modifier = Modifier.fillMaxWidth().padding(vertical = 40.dp, horizontal = 24.dp),
        ) {
            IconTile(icon, MaterialTheme.colorScheme.primaryContainer, MaterialTheme.colorScheme.onPrimaryContainer, size = 64.dp)
            Text(title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
            Text(hint, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

/** One file: its tile, name and size, and whatever controls go after them. */
@Composable
fun FileRow(file: SourceFile, @DrawableRes icon: Int = R.drawable.ic_picture_as_pdf, trailing: @Composable () -> Unit) {
    val context = LocalContext.current
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        modifier = Modifier.fillMaxWidth().padding(start = 16.dp, end = 8.dp, top = 12.dp, bottom = 12.dp),
    ) {
        FileBadge(icon)
        Column(Modifier.weight(1f)) {
            Text(file.name, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
            file.bytes?.let {
                Text(
                    Formatter.formatShortFileSize(context, it),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        trailing()
    }
}

/** Files the user can reorder and remove, in a card. */
@Composable
fun FileList(
    title: String,
    files: List<SourceFile>,
    enabled: Boolean,
    @DrawableRes icon: Int,
    onMove: (from: Int, to: Int) -> Unit,
    onRemove: (Int) -> Unit,
) {
    Section("$title · ${files.size}") {
        files.forEachIndexed { index, file ->
            if (index > 0) HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
            FileRow(file, icon) {
                IconButton(onClick = { onMove(index, index - 1) }, enabled = enabled && index > 0) {
                    Icon(painterResource(R.drawable.ic_arrow_upward), contentDescription = "Move ${file.name} up")
                }
                IconButton(onClick = { onMove(index, index + 1) }, enabled = enabled && index < files.lastIndex) {
                    Icon(painterResource(R.drawable.ic_arrow_downward), contentDescription = "Move ${file.name} down")
                }
                IconButton(onClick = { onRemove(index) }, enabled = enabled) {
                    Icon(painterResource(R.drawable.ic_close), contentDescription = "Remove ${file.name}")
                }
            }
        }
    }
}

/** A button that adds more files to a list. */
@Composable
fun AddFilesButton(label: String, enabled: Boolean, onClick: () -> Unit) {
    OutlinedButton(onClick = onClick, enabled = enabled, modifier = Modifier.fillMaxWidth()) {
        Icon(painterResource(R.drawable.ic_add), contentDescription = null, modifier = Modifier.size(ButtonDefaults.IconSize))
        Text(label, modifier = Modifier.padding(start = ButtonDefaults.IconSpacing))
    }
}

/** A group of radio options, each with a title and an optional line of detail. */
@Composable
fun <T> Choice(
    title: String,
    options: List<T>,
    selected: T,
    enabled: Boolean,
    label: (T) -> String,
    detail: (T) -> String? = { null },
    onSelect: (T) -> Unit,
) {
    Section(title) {
        Column(Modifier.selectableGroup().padding(vertical = 4.dp)) {
            options.forEach { option ->
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier
                        .fillMaxWidth()
                        .selectable(selected = option == selected, enabled = enabled, role = Role.RadioButton, onClick = { onSelect(option) })
                        .padding(horizontal = 16.dp, vertical = 10.dp),
                ) {
                    RadioButton(selected = option == selected, onClick = null, enabled = enabled)
                    Column(Modifier.padding(start = 16.dp)) {
                        Text(label(option), style = MaterialTheme.typography.bodyLarge)
                        detail(option)?.let {
                            Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                }
            }
        }
    }
}

/**
 * The bar at the bottom of a tool: its main button, or Cancel while it runs.
 * It stays above the keyboard. It is empty once the tool is done; the result card takes over.
 */
@Composable
fun TaskBar(task: ToolTask, startLabel: String, canStart: Boolean, cancellable: Boolean, onStart: () -> Unit) {
    val state = task.state
    if (state is TaskState.Done) return
    Surface(color = MaterialTheme.colorScheme.surfaceContainer) {
        Box(
            Modifier
                .windowInsetsPadding(WindowInsets.navigationBars.union(WindowInsets.ime))
                .padding(horizontal = 16.dp, vertical = 12.dp),
        ) {
            val modifier = Modifier.fillMaxWidth()
            when {
                state is TaskState.Running && cancellable -> OutlinedButton(onClick = task::cancel, modifier = modifier) { Text("Cancel") }
                state is TaskState.Running -> Button(onClick = {}, enabled = false, modifier = modifier) { Text("Working…") }
                state is TaskState.Failed -> Button(onClick = onStart, enabled = canStart, modifier = modifier) { Text("Try again") }
                else -> Button(onClick = onStart, enabled = canStart, modifier = modifier) { Text(startLabel) }
            }
        }
    }
}

/** Progress while the tool runs, the error if it failed, or the result with what to do next. */
@Composable
fun TaskStatus(task: ToolTask, onOpenFile: (Uri) -> Unit) {
    when (val state = task.state) {
        TaskState.Idle -> Unit
        is TaskState.Running -> ProgressCard(state)
        is TaskState.Failed -> StatusCard(
            R.drawable.ic_error,
            MaterialTheme.colorScheme.errorContainer,
            MaterialTheme.colorScheme.onErrorContainer,
            title = "Something went wrong",
            message = state.message,
        )
        is TaskState.Done -> ResultCard(task, state, onOpenFile)
    }
}

@Composable
private fun ProgressCard(state: TaskState.Running) {
    Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow)) {
        Column(verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.fillMaxWidth().padding(20.dp)) {
            if (state.total > 0) {
                Row {
                    Text("Working…", style = MaterialTheme.typography.titleSmall, modifier = Modifier.weight(1f))
                    Text("${state.done} of ${state.total}", style = MaterialTheme.typography.bodyMedium)
                }
                LinearProgressIndicator(progress = { state.done.toFloat() / state.total }, modifier = Modifier.fillMaxWidth())
            } else {
                Text("Working…", style = MaterialTheme.typography.titleSmall)
                LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
            }
        }
    }
}

@Composable
private fun StatusCard(
    @DrawableRes icon: Int,
    container: Color,
    content: Color,
    title: String,
    message: String,
    actions: @Composable ColumnScope.() -> Unit = {},
) {
    Card(colors = CardDefaults.cardColors(containerColor = container, contentColor = content)) {
        Column(verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.fillMaxWidth().padding(20.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Icon(painterResource(icon), contentDescription = null)
                Text(title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
            }
            Text(message, style = MaterialTheme.typography.bodyMedium)
            actions()
        }
    }
}

@Composable
private fun ResultCard(task: ToolTask, state: TaskState.Done, onOpenFile: (Uri) -> Unit) {
    val context = LocalContext.current
    val saveAs = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/pdf")) { uri ->
        uri?.let(task::save)
    }
    StatusCard(
        R.drawable.ic_check_circle,
        MaterialTheme.colorScheme.secondaryContainer,
        MaterialTheme.colorScheme.onSecondaryContainer,
        title = if (task.savedTo != null) "Saved" else "Done",
        message = state.message,
    ) {
        state.output?.let { output ->
            Button(onClick = { saveAs.launch(output.file.name) }, modifier = Modifier.fillMaxWidth()) {
                Icon(painterResource(R.drawable.ic_download), contentDescription = null, modifier = Modifier.size(ButtonDefaults.IconSize))
                Text(if (task.savedTo != null) "Save another copy" else "Save as…", modifier = Modifier.padding(start = ButtonDefaults.IconSpacing))
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilledTonalButton(onClick = { context.startActivity(output.shareIntent()) }, modifier = Modifier.weight(1f)) {
                    Icon(painterResource(R.drawable.ic_share), contentDescription = null, modifier = Modifier.size(ButtonDefaults.IconSize))
                    Text("Share", modifier = Modifier.padding(start = ButtonDefaults.IconSpacing))
                }
                FilledTonalButton(onClick = { onOpenFile(task.savedTo ?: output.uri()) }, modifier = Modifier.weight(1f)) {
                    Icon(painterResource(R.drawable.ic_open_in_new), contentDescription = null, modifier = Modifier.size(ButtonDefaults.IconSize))
                    Text("Open", modifier = Modifier.padding(start = ButtonDefaults.IconSpacing))
                }
            }
        }
        TextButton(onClick = task::reset, modifier = Modifier.align(Alignment.End)) { Text("Start over") }
    }
}

/** A quiet line of guidance under a control. */
@Composable
fun Hint(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(horizontal = 4.dp),
    )
}
