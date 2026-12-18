package io.github.mohamadadithya.holypdf

import android.app.Application
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.core.content.FileProvider
import androidx.core.net.toUri
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.viewModelScope
import io.github.mohamadadithya.holypdf.core.Corner
import io.github.mohamadadithya.holypdf.core.Corners
import io.github.mohamadadithya.holypdf.core.PdfException
import io.github.mohamadadithya.holypdf.core.RenderedPage
import io.github.mohamadadithya.holypdf.core.ScanLook
import io.github.mohamadadithya.holypdf.core.ScanPage
import io.github.mohamadadithya.holypdf.core.ScanPhoto
import io.github.mohamadadithya.holypdf.core.cornersMakeAPage
import io.github.mohamadadithya.holypdf.core.scanToPdf
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException
import java.nio.ByteBuffer
import java.time.LocalDate
import java.util.UUID

private const val THUMBNAIL_SIDE = 480
private const val PREVIEW_QUALITY = 90
private const val SAVED_PAGES = "pages"
private const val SAVED_CAPTURE = "capture"
private const val SAVED_LOOK = "look"
private const val SAVED_WITHOUT_FINGERS = "withoutFingers"

private val WHOLE_PHOTO = Corners(Corner(0f, 0f), Corner(1f, 0f), Corner(1f, 1f), Corner(0f, 1f))

/** One page of a scan: its photo, where the paper is in it, and how far the result is turned. */
data class ScannedPage(val photo: File, val corners: Corners, val rotation: Int, val edgesFound: Boolean) {
    /** A reduced, upright copy of the photo, so the screen never has to decode the full one. */
    val preview: File get() = previewOf(photo)

    /** One line of text that `scannedPage` reads back. */
    fun encode(): String =
        (listOf(photo.path, rotation, edgesFound) + corners.toList().flatMap { listOf(it.x, it.y) }).joinToString("\n")
}

private fun scannedPage(encoded: String): ScannedPage {
    val parts = encoded.split("\n")
    val corners = parts.drop(3).map(String::toFloat).chunked(2) { (x, y) -> Corner(x, y) }
    return ScannedPage(File(parts[0]), corners.toCorners(), parts[1].toInt(), parts[2].toBoolean())
}

private fun previewOf(photo: File) = File("${photo.path}.preview")

/** Clockwise from the top left. */
private fun Corners.toList() = listOf(topLeft, topRight, bottomRight, bottomLeft)

private fun List<Corner>.toCorners() = Corners(this[0], this[1], this[2], this[3])

private fun RenderedPage.toBitmap(): Bitmap =
    Bitmap.createBitmap(width.toInt(), height.toInt(), Bitmap.Config.ARGB_8888).also { it.copyPixelsFromBuffer(ByteBuffer.wrap(pixels)) }

/**
 * Photos live in app storage until the screen closes. Their paths and edits go into the saved
 * state, because Android often ends the app while the camera is open.
 */
class ScanViewModel(application: Application, private val savedState: SavedStateHandle) : AndroidViewModel(application) {
    private val context get() = getApplication<Application>()
    private val folder = File(application.filesDir, "scan")
    private val imageDispatcher = Dispatchers.IO.limitedParallelism(2)
    val task = ToolTask(viewModelScope, application)

    val pages = mutableStateListOf<ScannedPage>()
    var look by mutableStateOf(savedState.get<String>(SAVED_LOOK)?.let(ScanLook::valueOf) ?: ScanLook.COLOR)
        private set

    /** Whether fingers at the edges are painted over. Off at first, because it can take print with it. */
    var withoutFingers by mutableStateOf(savedState.get<Boolean>(SAVED_WITHOUT_FINGERS) ?: false)
        private set

    /** The photo whose corners are being adjusted. */
    var adjusting by mutableStateOf<File?>(null)

    /** How many photos are still being read. */
    var loading by mutableIntStateOf(0)
        private set
    var error by mutableStateOf<String?>(null)
        private set

    /** Whether leaving would lose pages that are not in a saved PDF. */
    val hasUnsavedPages get() = (pages.isNotEmpty() || loading > 0) && task.savedTo == null

    init {
        pages += savedState.get<ArrayList<String>>(SAVED_PAGES).orEmpty().map(::scannedPage).filter { it.photo.exists() && it.preview.exists() }
        // Whatever else is here was left behind by an earlier scan.
        val keep = pages.flatMap { listOf(it.photo, it.preview) } + listOfNotNull(savedState.get<String>(SAVED_CAPTURE)?.let(::File))
        folder.listFiles()?.filterNot { it in keep }?.forEach(File::delete)
    }

    /** A content URI for the camera app to write the next photo to. */
    fun newCapture(): Uri {
        val photo = newPhoto()
        savedState[SAVED_CAPTURE] = photo.path
        return FileProvider.getUriForFile(context, "${context.packageName}.files", photo)
    }

    fun finishCapture(taken: Boolean) {
        val photo = savedState.remove<String>(SAVED_CAPTURE)?.let(::File) ?: return
        if (!taken) {
            photo.delete()
            return
        }
        load { read(photo) }
    }

    fun reportNoCamera() {
        savedState.remove<String>(SAVED_CAPTURE)
        error = "This phone has no camera app. Add photos instead."
    }

    fun add(uris: List<Uri>) {
        if (uris.isEmpty()) return
        load {
            for (uri in uris) {
                val photo = newPhoto()
                withContext(Dispatchers.IO) {
                    val input = context.contentResolver.openInputStream(uri) ?: throw FileNotFoundException(uri.toString())
                    input.use { source -> photo.outputStream().use { source.copyTo(it) } }
                }
                read(photo)
            }
        }
    }

    private fun newPhoto(): File {
        folder.mkdirs()
        return File(folder, "${UUID.randomUUID()}.jpg")
    }

    private fun load(work: suspend () -> Unit) {
        error = null
        loading++
        viewModelScope.launch {
            try {
                work()
            } catch (failure: PdfException) {
                error = "A photo could not be read. Scan reads JPEG, PNG and WebP."
            } catch (failure: IOException) {
                error = "A photo could not be copied: ${failure.message}"
            } catch (failure: SecurityException) {
                error = "HolyPDF can no longer read one of the photos."
            } finally {
                loading--
            }
        }
    }

    /** Finds the page in a photo and adds it at the end. */
    private suspend fun read(photo: File) {
        val corners = withContext(imageDispatcher) {
            try {
                ScanPhoto.open(context.readFd(photo.toUri())).use { opened ->
                    previewOf(photo).outputStream().use { opened.preview().toBitmap().compress(Bitmap.CompressFormat.JPEG, PREVIEW_QUALITY, it) }
                    opened.findPage()
                }
            } catch (failure: PdfException) {
                photo.delete()
                throw failure
            }
        }
        edit { pages += ScannedPage(photo, corners ?: WHOLE_PHOTO, rotation = 0, edgesFound = corners != null) }
    }

    suspend fun thumbnail(page: ScannedPage, look: ScanLook, withoutFingers: Boolean): Bitmap? = withContext(imageDispatcher) {
        try {
            ScanPhoto.open(context.readFd(page.preview.toUri())).use {
                it.render(page.corners, page.rotation, look, withoutFingers, THUMBNAIL_SIDE.toUInt()).toBitmap()
            }
        } catch (gone: FileNotFoundException) {
            null // The page was removed while this was waiting its turn.
        }
    }

    suspend fun preview(page: ScannedPage): Bitmap? = withContext(imageDispatcher) { BitmapFactory.decodeFile(page.preview.path) }

    fun move(from: Int, to: Int) = edit { pages.add(to, pages.removeAt(from)) }

    fun remove(index: Int) = edit {
        val page = pages.removeAt(index)
        page.photo.delete()
        page.preview.delete()
    }

    fun rotate(index: Int) = edit { pages[index] = pages[index].copy(rotation = (pages[index].rotation + 90) % 360) }

    fun setCorners(photo: File, corners: Corners) = edit {
        pages.replaceAll { if (it.photo == photo) it.copy(corners = corners, edgesFound = true) else it }
    }

    fun choose(look: ScanLook) = edit {
        this.look = look
        savedState[SAVED_LOOK] = look.name
    }

    fun removeFingers(remove: Boolean) = edit {
        withoutFingers = remove
        savedState[SAVED_WITHOUT_FINGERS] = remove
    }

    private fun edit(change: () -> Unit) {
        change()
        savedState[SAVED_PAGES] = ArrayList(pages.map(ScannedPage::encode))
        task.reset()
    }

    fun start() {
        val scanned = pages.toList()
        val look = look
        val withoutFingers = withoutFingers
        val output = OutputFile(context, "scan-${LocalDate.now()}.pdf")
        task.run(output) {
            val inputs = scanned.map { ScanPage(context.readFd(it.photo.toUri()), it.corners, it.rotation) }
            scanToPdf(inputs, look, withoutFingers, output.writeFd(), task.progress)
            TaskState.Done(output, "Made a PDF with ${scanned.size} pages.")
        }
    }

    override fun onCleared() {
        task.cancel()
        folder.deleteRecursively()
    }
}

/** Opens the camera app to take one photo, so HolyPDF itself needs no camera permission. */
private class TakePhoto : ActivityResultContracts.TakePicture() {
    // From Android 18 on, the system no longer gives the camera app access to the file by itself.
    override fun createIntent(context: Context, input: Uri): Intent = super.createIntent(context, input).apply {
        clipData = ClipData.newRawUri(null, input)
        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
    }
}

@Composable
fun ScanScreen(viewModel: ScanViewModel, onBack: () -> Unit, onOpenFile: (Uri) -> Unit) {
    val takePhoto = rememberLauncherForActivityResult(remember { TakePhoto() }) { taken -> viewModel.finishCapture(taken) }
    val addPhotos = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris -> viewModel.add(uris) }

    val takeNext = {
        try {
            takePhoto.launch(viewModel.newCapture())
        } catch (missing: ActivityNotFoundException) {
            viewModel.reportNoCamera()
        }
    }
    // Remembers how far the list was scrolled while the corners of one page are on screen.
    val screens = rememberSaveableStateHolder()
    val adjusting = viewModel.pages.find { it.photo == viewModel.adjusting }
    if (adjusting != null) {
        AdjustCorners(viewModel, adjusting, onClose = { viewModel.adjusting = null })
    } else {
        screens.SaveableStateProvider("pages") {
            ScannedPages(
                viewModel,
                onTakePhoto = takeNext,
                onAddPhotos = { addPhotos.launch(arrayOf("image/jpeg", "image/png", "image/webp")) },
                onBack = onBack,
                onOpenFile = onOpenFile,
            )
        }
    }
}

@Composable
private fun ScannedPages(viewModel: ScanViewModel, onTakePhoto: () -> Unit, onAddPhotos: () -> Unit, onBack: () -> Unit, onOpenFile: (Uri) -> Unit) {
    var confirmLeaving by remember { mutableStateOf(false) }
    val leave: () -> Unit = {
        if (viewModel.hasUnsavedPages) {
            confirmLeaving = true
        } else {
            onBack()
        }
    }
    BackHandler(enabled = viewModel.hasUnsavedPages, onBack = leave)

    val idle = viewModel.task.state !is TaskState.Running
    ToolScaffold(
        "Scan",
        leave,
        bottomBar = {
            if (viewModel.pages.isNotEmpty()) {
                TaskBar(viewModel.task, "Make PDF", canStart = viewModel.loading == 0, cancellable = true, onStart = viewModel::start)
            }
        },
    ) {
        viewModel.pages.forEachIndexed { index, page ->
            key(page.photo) { ScannedPageRow(viewModel, page, index, idle) }
        }
        if (viewModel.loading > 0) {
            Text("Finding the page…")
            LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
        }
        viewModel.error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        Button(onClick = onTakePhoto, enabled = idle, modifier = Modifier.fillMaxWidth()) {
            Text(if (viewModel.pages.isEmpty()) "Take photo" else "Take next photo")
        }
        OutlinedButton(onClick = onAddPhotos, enabled = idle, modifier = Modifier.fillMaxWidth()) { Text("Add photos") }
        if (viewModel.pages.isEmpty()) return@ToolScaffold

        Choice("Look", ScanLook.entries, viewModel.look, idle, ::label, ::detail, viewModel::choose)
        RemoveFingers(viewModel.withoutFingers, idle, viewModel::removeFingers)
        TaskStatus(viewModel.task, onOpenFile)
    }

    if (confirmLeaving) {
        AlertDialog(
            onDismissRequest = { confirmLeaving = false },
            title = { Text("Discard this scan?") },
            text = { Text("Photos you took here are deleted.") },
            confirmButton = { TextButton(onClick = onBack) { Text("Discard") } },
            dismissButton = { TextButton(onClick = { confirmLeaving = false }) { Text("Keep scanning") } },
        )
    }
}

private fun label(look: ScanLook) = when (look) {
    ScanLook.COLOR -> "Color"
    ScanLook.GRAY -> "Gray"
    ScanLook.BLACK_WHITE -> "Black and white"
    ScanLook.ORIGINAL -> "Original"
}

private fun detail(look: ScanLook) = when (look) {
    ScanLook.COLOR, ScanLook.GRAY -> "White paper, no shadows"
    ScanLook.BLACK_WHITE -> "For text, smallest files"
    ScanLook.ORIGINAL -> "As photographed"
}

@Composable
private fun RemoveFingers(checked: Boolean, enabled: Boolean, onChange: (Boolean) -> Unit) {
    Section("Clean up") {
        Row(
            horizontalArrangement = Arrangement.spacedBy(16.dp),
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier
                .fillMaxWidth()
                .toggleable(value = checked, enabled = enabled, role = Role.Switch, onValueChange = onChange)
                .padding(horizontal = 16.dp, vertical = 12.dp),
        ) {
            Column(Modifier.weight(1f)) {
                Text("Remove fingers", style = MaterialTheme.typography.bodyLarge)
                Text(
                    "Covers fingers at the edges with paper. Check the pages: skin-colored print there can go too.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Switch(checked = checked, onCheckedChange = null, enabled = enabled)
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ScannedPageRow(viewModel: ScanViewModel, page: ScannedPage, index: Int, enabled: Boolean) {
    val number = index + 1
    var bitmap by remember { mutableStateOf<Bitmap?>(null) }
    // The previous picture stays until the new one is ready.
    LaunchedEffect(page, viewModel.look, viewModel.withoutFingers) {
        viewModel.thumbnail(page, viewModel.look, viewModel.withoutFingers)?.let { bitmap = it }
    }
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(
            contentAlignment = Alignment.Center,
            modifier = Modifier
                .size(96.dp)
                .border(1.dp, MaterialTheme.colorScheme.outlineVariant, MaterialTheme.shapes.small)
                .clickable(enabled = enabled, onClickLabel = "Adjust corners") { viewModel.adjusting = page.photo }
                .padding(4.dp),
        ) {
            bitmap?.let { Image(it.asImageBitmap(), contentDescription = "Scanned page $number", modifier = Modifier.fillMaxSize()) }
        }
        Column(Modifier.weight(1f)) {
            Text("Page $number")
            if (!page.edgesFound) Text("No edges found. Set the corners yourself.", style = MaterialTheme.typography.bodySmall)
            OutlinedButton(
                onClick = { viewModel.adjusting = page.photo },
                enabled = enabled,
                modifier = Modifier.semantics { contentDescription = "Adjust corners of page $number" },
            ) {
                Icon(painterResource(R.drawable.ic_crop), contentDescription = null, modifier = Modifier.size(ButtonDefaults.IconSize))
                Text("Adjust corners", modifier = Modifier.padding(start = ButtonDefaults.IconSpacing))
            }
            FlowRow {
                IconButton(onClick = { viewModel.rotate(index) }, enabled = enabled) {
                    Icon(painterResource(R.drawable.ic_rotate_right), contentDescription = "Turn page $number right")
                }
                IconButton(onClick = { viewModel.move(index, index - 1) }, enabled = enabled && index > 0) {
                    Icon(painterResource(R.drawable.ic_arrow_upward), contentDescription = "Move page $number up")
                }
                IconButton(onClick = { viewModel.move(index, index + 1) }, enabled = enabled && index < viewModel.pages.lastIndex) {
                    Icon(painterResource(R.drawable.ic_arrow_downward), contentDescription = "Move page $number down")
                }
                IconButton(onClick = { viewModel.remove(index) }, enabled = enabled) {
                    Icon(painterResource(R.drawable.ic_close), contentDescription = "Remove page $number")
                }
            }
        }
    }
}

/** The whole photo with the page outlined. Dragging anywhere moves the nearest corner. */
@Composable
private fun AdjustCorners(viewModel: ScanViewModel, page: ScannedPage, onClose: () -> Unit) {
    var corners by remember { mutableStateOf(page.corners) }
    var bitmap by remember { mutableStateOf<Bitmap?>(null) }
    LaunchedEffect(page.photo) { bitmap = viewModel.preview(page) }
    val valid = cornersMakeAPage(corners)
    val outline = if (valid) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.error
    BackHandler(onBack = onClose)

    ToolScaffold("Adjust corners", onClose, scrollable = false) {
        Text(if (valid) "Drag the dots to the corners of the page. Bent sides are straightened for you." else "These corners do not form a page.")
        Box(contentAlignment = Alignment.Center, modifier = Modifier.weight(1f).fillMaxWidth()) {
            bitmap?.let { photo ->
                // Keeps the dots clear of the screen edge, where a drag would mean "go back".
                val margin = 24.dp
                Box(
                    Modifier
                        .pointerInput(Unit) {
                            fun width() = size.width - 2 * margin.toPx()
                            fun height() = size.height - 2 * margin.toPx()
                            var dragged = 0
                            detectDragGestures(
                                onDragStart = { start ->
                                    val touch = start - Offset(margin.toPx(), margin.toPx())
                                    dragged = corners.toList().indices.minBy { index ->
                                        val corner = corners.toList()[index]
                                        (Offset(corner.x * width(), corner.y * height()) - touch).getDistance()
                                    }
                                },
                                onDrag = { change, amount ->
                                    change.consume()
                                    corners = corners.toList().mapIndexed { index, corner ->
                                        if (index != dragged) return@mapIndexed corner
                                        Corner((corner.x + amount.x / width()).coerceIn(0f, 1f), (corner.y + amount.y / height()).coerceIn(0f, 1f))
                                    }.toCorners()
                                },
                            )
                        }
                        .padding(margin)
                        .aspectRatio(photo.width.toFloat() / photo.height),
                ) {
                    Image(photo.asImageBitmap(), contentDescription = "Photo", modifier = Modifier.fillMaxSize())
                    Canvas(Modifier.fillMaxSize()) {
                        val points = corners.toList().map { Offset(it.x * size.width, it.y * size.height) }
                        val shape = Path().apply {
                            moveTo(points[0].x, points[0].y)
                            points.drop(1).forEach { lineTo(it.x, it.y) }
                            close()
                        }
                        val outside = Path().apply {
                            fillType = PathFillType.EvenOdd
                            addRect(Rect(Offset.Zero, size))
                            addPath(shape)
                        }
                        drawPath(outside, Color.Black.copy(alpha = 0.5f))
                        drawPath(shape, outline, style = Stroke(2.dp.toPx()))
                        for (point in points) {
                            drawCircle(Color.White, radius = 10.dp.toPx(), center = point)
                            drawCircle(outline, radius = 8.dp.toPx(), center = point)
                        }
                    }
                }
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = { corners = WHOLE_PHOTO }, modifier = Modifier.weight(1f)) { Text("Whole photo") }
            Button(
                onClick = {
                    viewModel.setCorners(page.photo, corners)
                    onClose()
                },
                enabled = valid,
                modifier = Modifier.weight(1f),
            ) {
                Text("Done")
            }
        }
    }
}
