package io.github.mohamadadithya.holypdf

import android.content.Context
import android.net.Uri
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.mohamadadithya.holypdf.core.PdfException
import io.github.mohamadadithya.holypdf.core.Progress
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.FileNotFoundException
import java.io.IOException
import java.util.concurrent.atomic.AtomicBoolean

sealed interface TaskState {
    data object Idle : TaskState

    /** `total` is 0 while the amount of work is unknown. */
    data class Running(val done: Int, val total: Int) : TaskState

    /** `output` is null when the work saved its files itself, or produced nothing worth saving. */
    data class Done(val output: OutputFile?, val message: String) : TaskState
    data class Failed(val message: String) : TaskState
}

/** Runs one tool's work in the background and tracks its progress, result and errors. */
class ToolTask(private val scope: CoroutineScope, private val context: Context) {
    private val cancelled = AtomicBoolean(false)

    var state by mutableStateOf<TaskState>(TaskState.Idle)
        private set
    var savedTo by mutableStateOf<Uri?>(null)
        private set

    val progress = object : Progress {
        override fun onProgress(done: UInt, total: UInt) = report(done.toInt(), total.toInt())
        override fun isCancelled() = cancelled.get()
    }

    val isCancelled get() = cancelled.get()

    /** Runs `work` on a background thread. If it fails or is cancelled, `output` is deleted. */
    fun run(output: OutputFile?, work: suspend () -> TaskState.Done) {
        cancelled.set(false)
        savedTo = null
        state = TaskState.Running(0, 0)
        scope.launch {
            state = withContext(Dispatchers.IO) {
                try {
                    work()
                } catch (error: Exception) {
                    output?.delete()
                    failure(error)
                }
            }
        }
    }

    fun report(done: Int, total: Int) {
        state = TaskState.Running(done, total)
    }

    fun cancel() = cancelled.set(true)

    fun reset() {
        cancel()
        state = TaskState.Idle
        savedTo = null
    }

    fun save(destination: Uri) {
        val output = (state as? TaskState.Done)?.output ?: return
        scope.launch {
            try {
                withContext(Dispatchers.IO) { output.copyTo(destination) }
                savedTo = destination
            } catch (error: IOException) {
                state = TaskState.Failed("Could not save the file: ${error.message}")
            }
        }
    }

    private fun failure(error: Exception): TaskState = when (error) {
        is PdfException.Cancelled -> TaskState.Idle
        is PdfException.PasswordRequired -> TaskState.Failed("A PDF is password protected. Remove its password with Unlock first.")
        is PdfException.WrongPassword -> TaskState.Failed("The password is wrong.")
        is PdfException.InvalidInput -> TaskState.Failed(error.reason.replaceFirstChar(Char::uppercase) + ".")
        is PdfException.InvalidPdf -> TaskState.Failed("A file is not a valid PDF.")
        is PdfException -> TaskState.Failed("Something went wrong: ${error.message}")
        is FileNotFoundException, is SecurityException -> TaskState.Failed("A file is gone or HolyPDF can no longer read it.")
        is IOException -> TaskState.Failed("Could not write the file: ${error.message}")
        else -> throw error
    }
}
