package io.github.mohamadadithya.holypdf

import android.content.Context
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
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
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import io.github.mohamadadithya.holypdf.core.PdfException
import io.github.mohamadadithya.holypdf.core.pageCount
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HomeScreen(onToolClick: (Tool) -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var status by remember { mutableStateOf<String?>(null) }
    val openPdf = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch { status = withContext(Dispatchers.IO) { describePdf(context, uri) } }
    }

    Scaffold(topBar = { TopAppBar(title = { Text("HolyPDF") }) }) { padding ->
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
            status?.let { message ->
                item(span = { GridItemSpan(maxLineSpan) }) { Text(message) }
            }
            item(span = { GridItemSpan(maxLineSpan) }) {
                Text("Tools", style = MaterialTheme.typography.titleMedium)
            }
            items(Tool.entries) { tool ->
                Card(onClick = { onToolClick(tool) }) {
                    Text(tool.title, modifier = Modifier.padding(16.dp))
                }
            }
        }
    }
}

/** Reads the page count through the Rust core, which takes ownership of the file descriptor. */
private fun describePdf(context: Context, uri: Uri): String {
    val descriptor = context.contentResolver.openFileDescriptor(uri, "r") ?: return "Could not open the file."
    return try {
        "This PDF has ${pageCount(descriptor.detachFd())} pages."
    } catch (error: PdfException) {
        "Could not read the PDF: ${error.message}"
    }
}
