package io.github.mohamadadithya.holypdf

import android.content.Context
import android.content.Intent
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.ListItemDefaults
import androidx.compose.ui.Alignment
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.colorResource
import androidx.compose.ui.text.font.FontWeight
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
                title = { Text("About", fontWeight = FontWeight.SemiBold) },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(painterResource(R.drawable.ic_arrow_back), contentDescription = "Back")
                    }
                },
            )
        },
    ) { padding ->
        LazyColumn(
            contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 32.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
            modifier = Modifier.padding(padding),
        ) {
            item {
                Column(
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                    modifier = Modifier.fillMaxWidth().padding(vertical = 16.dp),
                ) {
                    Image(
                        painterResource(R.drawable.ic_launcher_foreground),
                        contentDescription = null,
                        modifier = Modifier.size(88.dp).clip(MaterialTheme.shapes.large).background(colorResource(R.color.icon_background)),
                    )
                    Text("HolyPDF", style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(top = 8.dp))
                    Text("Version $version", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
            item {
                Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow)) {
                    ListItem(
                        leadingContent = { Icon(painterResource(R.drawable.ic_lock), contentDescription = null) },
                        headlineContent = { Text("Private by design") },
                        supportingContent = { Text("Works fully offline. Your files never leave this phone, and HolyPDF collects no data.") },
                        colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                    )
                    HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                    ListItem(
                        leadingContent = { Icon(painterResource(R.drawable.ic_open_in_new), contentDescription = null) },
                        headlineContent = { Text("Source code") },
                        supportingContent = { Text("Open source under the MIT License") },
                        colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                        modifier = Modifier.clickable { context.startActivity(Intent(Intent.ACTION_VIEW, SOURCE_URL.toUri())) },
                    )
                }
            }
            item {
                Text(
                    "Open source licenses · ${components.size}",
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.padding(start = 4.dp, top = 24.dp, bottom = 4.dp),
                )
            }
            items(components) { component ->
                ListItem(
                    headlineContent = { Text(component.name) },
                    supportingContent = { Text(component.license) },
                    trailingContent = { Icon(painterResource(R.drawable.ic_chevron_right), contentDescription = null) },
                    modifier = Modifier.clip(MaterialTheme.shapes.medium).clickable { shown = component },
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
