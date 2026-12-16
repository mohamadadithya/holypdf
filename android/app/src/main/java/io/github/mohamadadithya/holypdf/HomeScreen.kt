package io.github.mohamadadithya.holypdf

import android.net.Uri
import android.text.format.DateUtils
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HomeScreen(onOpenFile: (Uri) -> Unit, onToolClick: (Tool) -> Unit, onAbout: () -> Unit) {
    val context = LocalContext.current
    // Read on every visit to home, so a file opened in the viewer shows up when coming back.
    val recentFiles = remember { RecentFiles(context).list() }
    val openPdf = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        uri?.let(onOpenFile)
    }

    Scaffold(
        topBar = {
            TopAppBar(title = { Text("HolyPDF") }, actions = { TextButton(onClick = onAbout) { Text("About") } })
        },
    ) { padding ->
        LazyVerticalGrid(
            columns = GridCells.Adaptive(minSize = 104.dp),
            contentPadding = PaddingValues(16.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
            modifier = Modifier.padding(padding),
        ) {
            item(span = { GridItemSpan(maxLineSpan) }) {
                Button(onClick = { openPdf.launch(arrayOf("application/pdf")) }, modifier = Modifier.fillMaxWidth()) {
                    Text("Open PDF")
                }
            }
            item(span = { GridItemSpan(maxLineSpan) }) {
                Text("Tools", style = MaterialTheme.typography.titleMedium)
            }
            items(Tool.entries) { tool ->
                Card(onClick = { onToolClick(tool) }) {
                    Text(tool.title, modifier = Modifier.padding(16.dp))
                }
            }
            if (recentFiles.isNotEmpty()) {
                item(span = { GridItemSpan(maxLineSpan) }) {
                    Text("Recent", style = MaterialTheme.typography.titleMedium)
                }
                items(recentFiles, span = { GridItemSpan(maxLineSpan) }) { file ->
                    ListItem(
                        headlineContent = { Text(file.name, maxLines = 1) },
                        supportingContent = { Text(DateUtils.getRelativeTimeSpanString(file.openedAt).toString()) },
                        modifier = Modifier.clickable { onOpenFile(file.uri) },
                    )
                }
            }
        }
    }
}
