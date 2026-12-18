package io.github.mohamadadithya.holypdf

import android.content.ClipData
import android.graphics.Bitmap
import android.os.Build
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitLongPressOrCancellation
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.drag
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.PaddingValues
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
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.Rect as ScreenRect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.platform.ClipEntry
import androidx.compose.ui.platform.LocalClipboard
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalTextToolbar
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import io.github.mohamadadithya.holypdf.core.PageSize
import io.github.mohamadadithya.holypdf.core.Rect
import io.github.mohamadadithya.holypdf.core.SearchHit
import io.github.mohamadadithya.holypdf.core.TextChar
import kotlinx.coroutines.launch

private const val MAX_ZOOM = 4f
private const val MAX_RENDER_WIDTH = 4096
private val HANDLE_RADIUS = 10.dp
private val TOUCH_REACH = 24.dp

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ViewerScreen(viewModel: ViewerViewModel, onBack: () -> Unit) {
    val listState = rememberLazyListState()
    var searching by remember { mutableStateOf(false) }
    var query by remember { mutableStateOf("") }
    var hitIndex by remember { mutableIntStateOf(0) }
    var selection by remember { mutableStateOf<TextSelection?>(null) }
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

    BackHandler(enabled = selection != null) { selection = null }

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
                        Text(viewModel.name, maxLines = 1, overflow = TextOverflow.Ellipsis, fontWeight = FontWeight.SemiBold)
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
                is ViewerState.Ready -> Pages(viewModel, state.pageSizes, listState, hits, hits?.getOrNull(hitIndex), selection, onSelect = { selection = it })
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
    selection: TextSelection?,
    onSelect: (TextSelection?) -> Unit,
) {
    var zoom by remember { mutableFloatStateOf(1f) }
    var panX by remember { mutableFloatStateOf(0f) }
    var touching by remember { mutableStateOf(false) }
    var showGoToPage by remember { mutableStateOf(false) }
    val currentPage by remember {
        derivedStateOf {
            // Pages shorter than the screen never let the last one reach the top, so the end of the list counts as the last page.
            val atEnd = listState.canScrollBackward && !listState.canScrollForward
            if (atEnd) pageSizes.size else listState.firstVisibleItemIndex + 1
        }
    }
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

        // Zooming grows the list from its top edge and pushes its lower part off screen; this much extra scroll brings it back.
        val hiddenHeight = maxHeight * (1f - 1f / zoom)

        LazyColumn(
            state = listState,
            contentPadding = PaddingValues(top = 8.dp, bottom = 8.dp + hiddenHeight),
            verticalArrangement = Arrangement.spacedBy(8.dp),
            modifier = Modifier
                .fillMaxSize()
                .pointerInput(Unit) {
                    // Two fingers zoom; one finger pans sideways when zoomed. Vertical drags stay with the list.
                    awaitEachGesture {
                        awaitFirstDown(requireUnconsumed = false)
                        touching = true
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
                        touching = false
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
                    zoom = { zoom },
                    selection = selection?.takeIf { it.page == index },
                    moving = touching || listState.isScrollInProgress,
                    onSelect = onSelect,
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
    zoom: () -> Float,
    selection: TextSelection?,
    moving: Boolean,
    onSelect: (TextSelection?) -> Unit,
) {
    var bitmap by remember { mutableStateOf<Bitmap?>(null) }
    var chars by remember { mutableStateOf<List<TextChar>>(emptyList()) }
    val currentSelection by rememberUpdatedState(selection)
    var coordinates by remember { mutableStateOf<LayoutCoordinates?>(null) }
    val pageText = remember(chars) { chars.joinToString("") { it.text }.trim() }
    val copyText = rememberCopyText()
    val haptics = LocalHapticFeedback.current
    LaunchedEffect(index, renderWidth) {
        // The previous bitmap stays on screen until the sharper one is ready.
        viewModel.render(index, renderWidth)?.let { bitmap = it }
    }
    LaunchedEffect(index) { chars = viewModel.pageChars(index) }
    val highlight = MaterialTheme.colorScheme.tertiary
    Box(
        Modifier
            .fillMaxWidth()
            .aspectRatio(size.width / size.height)
            .background(Color.White)
            .onPlaced { coordinates = it }
            .semantics {
                // The page is an image and selecting takes gestures, so screen readers get its text and a copy action here.
                contentDescription = "Page ${index + 1}\n$pageText".trim()
                if (pageText.isNotEmpty()) {
                    customActions = listOf(
                        CustomAccessibilityAction("Copy page text") {
                            copyText(pageText)
                            true
                        },
                    )
                }
            }
            .pointerInput(chars) {
                detectTextSelection(
                    page = index,
                    pageSize = size,
                    chars = chars,
                    zoom = zoom,
                    selection = { currentSelection },
                    onLongPress = { haptics.performHapticFeedback(HapticFeedbackType.LongPress) },
                    onSelect = onSelect,
                )
            },
    ) {
        bitmap?.let { Image(it.asImageBitmap(), contentDescription = null, modifier = Modifier.fillMaxSize()) }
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
        if (selection != null) {
            Canvas(Modifier.fillMaxSize()) {
                val scale = this.size.width / size.width
                for (box in selection.lineBoxes()) {
                    drawRect(
                        color = BrandRed.copy(alpha = 0.3f),
                        topLeft = Offset(box.left * scale, (size.height - box.top) * scale),
                        size = Size((box.right - box.left) * scale, (box.top - box.bottom) * scale),
                    )
                }
                // Handles keep their size on screen while the page is zoomed.
                val radius = HANDLE_RADIUS.toPx() / zoom()
                for (handle in selection.handles(size, scale, radius)) {
                    drawCircle(BrandRed, radius, handle.center)
                }
            }
        }
    }
    val placed = coordinates
    // The toolbar stays out of the way until the finger is up and the list is still.
    if (selection != null && placed != null && !moving) {
        SelectionToolbar(selection, size, placed, zoom, copyText, onSelect)
    }
}

@Composable
private fun rememberCopyText(): (String) -> Unit {
    val clipboard = LocalClipboard.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    return { text ->
        scope.launch {
            clipboard.setClipEntry(ClipEntry(ClipData.newPlainText("PDF text", text)))
            // Newer versions of Android confirm a copy themselves.
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
                Toast.makeText(context, "Copied", Toast.LENGTH_SHORT).show()
            }
        }
    }
}

/** Android's floating text toolbar, next to the part of the selection that is on screen. */
@Composable
private fun SelectionToolbar(
    selection: TextSelection,
    pageSize: PageSize,
    page: LayoutCoordinates,
    zoom: () -> Float,
    onCopy: (String) -> Unit,
    onSelect: (TextSelection?) -> Unit,
) {
    val toolbar = LocalTextToolbar.current
    val handleHeight = with(LocalDensity.current) { HANDLE_RADIUS.toPx() * 2 }

    DisposableEffect(selection, page) {
        val scale = page.size.width / pageSize.width
        val boxes = selection.lineBoxes()
        val topLeft = Offset(boxes.minOf { it.left } * scale, (pageSize.height - boxes.maxOf { it.top }) * scale)
        val bottomRight = Offset(
            boxes.maxOf { it.right } * scale,
            (pageSize.height - boxes.minOf { it.bottom }) * scale + handleHeight / zoom(),
        )
        val onScreen = ScreenRect(page.localToRoot(topLeft), page.localToRoot(bottomRight)).intersect(page.boundsInRoot())
        if (!onScreen.isEmpty) {
            val wholePage = selection.chars.visibleRange()
            val selectAll = { onSelect(selection.copy(range = wholePage)) }
            toolbar.showMenu(
                rect = onScreen,
                onCopyRequested = {
                    onCopy(selection.text)
                    onSelect(null)
                },
                onSelectAllRequested = selectAll.takeIf { selection.range != wholePage },
            )
        }
        onDispose { toolbar.hide() }
    }
}

/** A round grip under one end of the selection. Dragging it moves that end; the character at `fixedIndex` stays selected. */
private class SelectionHandle(val center: Offset, val charCenter: Offset, val fixedIndex: Int)

private fun TextSelection.handles(pageSize: PageSize, scale: Float, radius: Float): List<SelectionHandle> {
    fun handle(index: Int, fixedIndex: Int, edge: (Rect) -> Float): SelectionHandle? {
        val bounds = chars[index].bounds ?: return null
        return SelectionHandle(
            center = Offset(edge(bounds) * scale, (pageSize.height - bounds.bottom) * scale + radius),
            charCenter = Offset((bounds.left + bounds.right) / 2 * scale, (pageSize.height - (bounds.top + bounds.bottom) / 2) * scale),
            fixedIndex = fixedIndex,
        )
    }
    return listOfNotNull(handle(range.first, range.last) { it.left }, handle(range.last, range.first) { it.right })
}

/** Long press selects a word and dragging on extends it; the handles adjust it and a tap clears it. */
private suspend fun PointerInputScope.detectTextSelection(
    page: Int,
    pageSize: PageSize,
    chars: List<TextChar>,
    zoom: () -> Float,
    selection: () -> TextSelection?,
    onLongPress: () -> Unit,
    onSelect: (TextSelection?) -> Unit,
) = awaitEachGesture {
    val scale = size.width / pageSize.width
    val reach = TOUCH_REACH.toPx() / zoom()
    fun charAt(position: Offset, reach: Float = Float.MAX_VALUE) =
        chars.nearestTo(position.x / scale, pageSize.height - position.y / scale, reach)

    val down = awaitFirstDown(requireUnconsumed = false)
    val handle = selection()?.handles(pageSize, scale, HANDLE_RADIUS.toPx() / zoom()).orEmpty()
        .minByOrNull { (it.center - down.position).getDistance() }
        ?.takeIf { (it.center - down.position).getDistance() <= reach }
    if (handle != null) {
        down.consume()
        // The finger holds the handle below the text, so aim at the character above it.
        val aim = handle.charCenter - down.position
        drag(down.id) { change ->
            change.consume()
            val index = charAt(change.position + aim) ?: return@drag
            onSelect(TextSelection(page, chars, minOf(index, handle.fixedIndex)..maxOf(index, handle.fixedIndex)))
        }
        return@awaitEachGesture
    }

    val longPress = awaitLongPressOrCancellation(down.id)
    if (longPress == null) {
        val tapped = currentEvent.changes.all { !it.pressed && !it.isConsumed }
        if (tapped) onSelect(null)
        return@awaitEachGesture
    }
    val word = charAt(longPress.position, reach / scale)?.let(chars::wordAt) ?: return@awaitEachGesture
    onLongPress()
    onSelect(TextSelection(page, chars, word))
    drag(longPress.id) { change ->
        change.consume()
        val index = charAt(change.position) ?: return@drag
        onSelect(TextSelection(page, chars, minOf(index, word.first)..maxOf(index, word.last)))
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
