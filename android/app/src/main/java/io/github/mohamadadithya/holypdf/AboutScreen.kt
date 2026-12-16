package io.github.mohamadadithya.holypdf

import android.content.Context
import android.content.Intent
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.net.toUri
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject

private const val SOURCE_URL = "https://github.com/mohamadadithya/holypdf"

/** A library HolyPDF ships, with the texts of its licenses. */
private data class Component(val name: String, val license: String, val texts: List<String>)

/** Reads the file that scripts/third-party-notices.py writes at build time. */
private fun Context.thirdPartyComponents(): List<Component> {
    val json = JSONObject(assets.open("third_party_licenses.json").bufferedReader().use { it.readText() })
    val texts = json.getJSONArray("texts")
    val components = json.getJSONArray("components")
    return (0 until components.length()).map { index ->
        val component = components.getJSONObject(index)
        val ids = component.getJSONArray("texts")
        Component(
            name = component.getString("name"),
            license = component.getString("license"),
            texts = (0 until ids.length()).map { texts.getString(ids.getInt(it)) },
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AboutScreen(onBack: () -> Unit) {
    val context = LocalContext.current
    val version = remember { context.packageManager.getPackageInfo(context.packageName, 0).versionName }
    val components by produceState(emptyList<Component>()) {
        value = withContext(Dispatchers.IO) { context.thirdPartyComponents() }
    }
    var shown by remember { mutableStateOf<Component?>(null) }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("About") },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(painterResource(R.drawable.ic_arrow_back), contentDescription = "Back")
                    }
                },
            )
        },
    ) { padding ->
        LazyColumn(contentPadding = PaddingValues(vertical = 8.dp), modifier = Modifier.padding(padding)) {
            item {
                ListItem(
                    headlineContent = { Text("HolyPDF $version", style = MaterialTheme.typography.titleLarge) },
                    supportingContent = {
                        Text("Works fully offline. Your files never leave this phone, and HolyPDF collects no data.")
                    },
                )
                ListItem(
                    headlineContent = { Text("Source code") },
                    supportingContent = { Text("Open source under the MIT License. $SOURCE_URL") },
                    modifier = Modifier.clickable { context.startActivity(Intent(Intent.ACTION_VIEW, SOURCE_URL.toUri())) },
                )
                Text(
                    "Open source licenses",
                    style = MaterialTheme.typography.titleMedium,
                    modifier = Modifier.padding(start = 16.dp, top = 16.dp, bottom = 8.dp),
                )
            }
            items(components) { component ->
                ListItem(
                    headlineContent = { Text(component.name) },
                    supportingContent = { Text(component.license) },
                    modifier = Modifier.clickable { shown = component },
                )
            }
        }
    }

    shown?.let { component ->
        AlertDialog(
            onDismissRequest = { shown = null },
            title = { Text(component.name) },
            text = {
                Text(
                    component.texts.joinToString("\n\n"),
                    fontFamily = FontFamily.Monospace,
                    fontSize = 11.sp,
                    modifier = Modifier.fillMaxWidth().heightIn(max = 480.dp).verticalScroll(rememberScrollState()),
                )
            },
            confirmButton = { TextButton(onClick = { shown = null }) { Text("Close") } },
        )
    }
}
