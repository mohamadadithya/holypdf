package io.github.mohamadadithya.holypdf

import android.graphics.Bitmap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import io.github.mohamadadithya.holypdf.core.PageSize
import io.github.mohamadadithya.holypdf.core.SearchHit
import kotlinx.coroutines.launch

private const val MAX_ZOOM = 4f
private const val MAX_RENDER_WIDTH = 4096

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ViewerScreen(viewModel: ViewerViewModel, onBack: () -> Unit) {
    val listState = rememberLazyListState()
    var searching by remember { mutableStateOf(false) }
    var query by remember { mutableStateOf("") }
    var hitIndex by remember { mutableIntStateOf(0) }
    val hits = viewModel.searchHits
    val scope = rememberCoroutineScope()

    fun showHit(index: Int) {
        val current = hits ?: return
        if (current.isEmpty()) return
        hitIndex = index.mod(current.size)
        scope.launch { listState.animateScrollToItem(current[hitIndex].page.toInt()) }
    }

    LaunchedEffect(hits) {
        hitIndex = 0
        if (!hits.isNullOrEmpty()) listState.animateScrollToItem(hits[0].page.toInt())
    }

    Scaffold(
        topBar = {
            TopAppBar(
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(painterResource(R.drawable.ic_arrow_back), contentDescription = "Back")
                    }
                },
                title = {
                    if (searching) {
                        TextField(
                            value = query,
                            onValueChange = { query = it },
                            placeholder = { Text("Search") },
                            singleLine = true,
                            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                            keyboardActions = KeyboardActions(onSearch = { viewModel.search(query) }),
                            colors = TextFieldDefaults.colors(
                                focusedContainerColor = Color.Transparent,
                                unfocusedContainerColor = Color.Transparent,
                            ),
                        )
                    } else {
                        Text(viewModel.name, maxLines = 1)
                    }
                },
                actions = {
                    if (!searching) {
                        if (viewModel.state is ViewerState.Ready) {
                            IconButton(onClick = { searching = true }) {
                                Icon(painterResource(R.drawable.ic_search), contentDescription = "Search")
                            }
                        }
                        return@TopAppBar
                    }
                    if (hits != null) {
                        Text(if (hits.isEmpty()) "0/0" else "${hitIndex + 1}/${hits.size}")
                        IconButton(onClick = { showHit(hitIndex - 1) }, enabled = hits.isNotEmpty()) {
                            Icon(painterResource(R.drawable.ic_expand_less), contentDescription = "Previous match")
                        }
                        IconButton(onClick = { showHit(hitIndex + 1) }, enabled = hits.isNotEmpty()) {
                            Icon(painterResource(R.drawable.ic_expand_more), contentDescription = "Next match")
                        }
                    }
                    IconButton(onClick = {
                        searching = false
                        query = ""
                        viewModel.clearSearch()
                    }) {
                        Icon(painterResource(R.drawable.ic_close), contentDescription = "Close search")
                    }
                },
            )
        },
    ) { padding ->
        Box(Modifier.padding(padding).fillMaxSize(), contentAlignment = Alignment.Center) {
            when (val state = viewModel.state) {
                ViewerState.Loading -> CircularProgressIndicator()
                is ViewerState.Failed -> Text(state.message, modifier = Modifier.padding(24.dp))
                is ViewerState.NeedsPassword -> PasswordDialog(state.wrongPassword, onSubmit = viewModel::open, onCancel = onBack)
                is ViewerState.Ready -> Pages(viewModel, state.pageSizes, listState, hits, hits?.getOrNull(hitIndex))
            }
        }
    }
}

@Composable
private fun Pages(
    viewModel: ViewerViewModel,
    pageSizes: List<PageSize>,
    listState: LazyListState,
    hits: List<SearchHit>?,
    currentHit: SearchHit?,
) {
    var zoom by remember { mutableFloatStateOf(1f) }
    var panX by remember { mutableFloatStateOf(0f) }
    var showGoToPage by remember { mutableStateOf(false) }
    val currentPage by remember { derivedStateOf { listState.firstVisibleItemIndex + 1 } }
    val scope = rememberCoroutineScope()

    BoxWithConstraints(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.surfaceVariant)) {
        val widthPx = constraints.maxWidth
        // Render sharper once zoomed in; steps keep re-renders rare while pinching.
        val renderScale = when {
            zoom > 2.5f -> 3
            zoom > 1.25f -> 2
            else -> 1
        }
        val renderWidth = (widthPx * renderScale).coerceAtMost(MAX_RENDER_WIDTH)

        LazyColumn(
            state = listState,
            contentPadding = PaddingValues(vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
            modifier = Modifier
                .fillMaxSize()
                .pointerInput(Unit) {
                    // Two fingers zoom; one finger pans sideways when zoomed. Vertical drags stay with the list.
                    awaitEachGesture {
                        awaitFirstDown(requireUnconsumed = false)
                        do {
                            val event = awaitPointerEvent()
                            val pressed = event.changes.filter { it.pressed }
                            if (pressed.size >= 2) {
                                zoom = (zoom * event.calculateZoom()).coerceIn(1f, MAX_ZOOM)
                                event.changes.forEach { it.consume() }
                            } else if (pressed.size == 1 && zoom > 1f) {
                                panX += pressed[0].positionChange().x * zoom
                            }
                            val maxPan = (zoom - 1f) * widthPx / 2f
                            panX = panX.coerceIn(-maxPan, maxPan)
                        } while (event.changes.any { it.pressed })
                    }
                }
                .graphicsLayer {
                    scaleX = zoom
                    scaleY = zoom
                    translationX = panX
                    transformOrigin = TransformOrigin(0.5f, 0f)
                },
        ) {
            itemsIndexed(pageSizes) { index, size ->
                Page(
                    viewModel = viewModel,
                    index = index,
                    size = size,
                    renderWidth = renderWidth,
                    hits = hits?.filter { it.page.toInt() == index }.orEmpty(),
                    currentHit = currentHit?.takeIf { it.page.toInt() == index },
                )
            }
        }

        Surface(
            onClick = { showGoToPage = true },
            shape = MaterialTheme.shapes.small,
            color = MaterialTheme.colorScheme.inverseSurface,
            modifier = Modifier.align(Alignment.BottomCenter).padding(16.dp),
        ) {
            Text(
                "$currentPage / ${pageSizes.size}",
                color = MaterialTheme.colorScheme.inverseOnSurface,
                modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
            )
        }
    }

    if (showGoToPage) {
        GoToPageDialog(
            pageCount = pageSizes.size,
            onGo = { page ->
                showGoToPage = false
                scope.launch { listState.scrollToItem(page - 1) }
            },
            onDismiss = { showGoToPage = false },
        )
    }
}

@Composable
private fun Page(
    viewModel: ViewerViewModel,
    index: Int,
    size: PageSize,
    renderWidth: Int,
    hits: List<SearchHit>,
    currentHit: SearchHit?,
) {
    var bitmap by remember { mutableStateOf<Bitmap?>(null) }
    LaunchedEffect(index, renderWidth) {
        // The previous bitmap stays on screen until the sharper one is ready.
        viewModel.render(index, renderWidth)?.let { bitmap = it }
    }
    val highlight = MaterialTheme.colorScheme.tertiary
    Box(
        Modifier
            .fillMaxWidth()
            .aspectRatio(size.width / size.height)
            .background(Color.White),
    ) {
        bitmap?.let { Image(it.asImageBitmap(), contentDescription = "Page ${index + 1}", modifier = Modifier.fillMaxSize()) }
        if (hits.isNotEmpty()) {
            Canvas(Modifier.fillMaxSize()) {
                val scale = this.size.width / size.width
                for (hit in hits) {
                    val alpha = if (hit == currentHit) 0.55f else 0.25f
                    for (rect in hit.rects) {
                        // PDF y grows upward from the bottom; screen y grows downward from the top.
                        drawRect(
                            color = highlight.copy(alpha = alpha),
                            topLeft = Offset(rect.left * scale, (size.height - rect.top) * scale),
                            size = Size((rect.right - rect.left) * scale, (rect.top - rect.bottom) * scale),
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun PasswordDialog(wrongPassword: Boolean, onSubmit: (String) -> Unit, onCancel: () -> Unit) {
    var password by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onCancel,
        title = { Text("Password required") },
        text = {
            OutlinedTextField(
                value = password,
                onValueChange = { password = it },
                label = { Text("Password") },
                isError = wrongPassword,
                supportingText = { if (wrongPassword) Text("Wrong password. Try again.") },
                singleLine = true,
                visualTransformation = PasswordVisualTransformation(),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Done),
                keyboardActions = KeyboardActions(onDone = { onSubmit(password) }),
            )
        },
        confirmButton = { TextButton(onClick = { onSubmit(password) }, enabled = password.isNotEmpty()) { Text("Open") } },
        dismissButton = { TextButton(onClick = onCancel) { Text("Cancel") } },
    )
}

@Composable
private fun GoToPageDialog(pageCount: Int, onGo: (Int) -> Unit, onDismiss: () -> Unit) {
    var text by remember { mutableStateOf("") }
    val page = text.toIntOrNull()?.takeIf { it in 1..pageCount }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Go to page") },
        text = {
            OutlinedTextField(
                value = text,
                onValueChange = { text = it.filter(Char::isDigit) },
                label = { Text("Page (1-$pageCount)") },
                isError = text.isNotEmpty() && page == null,
                singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number, imeAction = ImeAction.Go),
                keyboardActions = KeyboardActions(onGo = { page?.let(onGo) }),
            )
        },
        confirmButton = { TextButton(onClick = { page?.let(onGo) }, enabled = page != null) { Text("Go") } },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Cancel") } },
    )
}
