package io.github.mohamadadithya.holypdf

import android.app.Application
import android.net.Uri
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import io.github.mohamadadithya.holypdf.core.CompressLevel
import io.github.mohamadadithya.holypdf.core.CompressResult
import io.github.mohamadadithya.holypdf.core.PdfException
import io.github.mohamadadithya.holypdf.core.Progress
import io.github.mohamadadithya.holypdf.core.compress
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.FileNotFoundException
import java.util.concurrent.atomic.AtomicBoolean

data class SourceFile(val uri: Uri, val name: String, val bytes: Long?)

sealed interface CompressState {
    data object Idle : CompressState
    data class Running(val done: Int, val total: Int) : CompressState
    data class Done(val result: CompressResult, val output: OutputFile) : CompressState
    data class Failed(val message: String) : CompressState
}

class CompressViewModel(application: Application) : AndroidViewModel(application) {
    private val context get() = getApplication<Application>()
    private val cancelled = AtomicBoolean(false)

    var source by mutableStateOf<SourceFile?>(null)
        private set
    var level by mutableStateOf(CompressLevel.MEDIUM)
    var state by mutableStateOf<CompressState>(CompressState.Idle)
        private set
    var savedTo by mutableStateOf<Uri?>(null)
        private set

    fun choose(uri: Uri) {
        val (name, bytes) = context.documentInfo(uri)
        source = SourceFile(uri, name, bytes)
        reset()
    }

    fun start() {
        val source = source ?: return
        cancelled.set(false)
        savedTo = null
        state = CompressState.Running(0, 1)
        val output = OutputFile(context, source.name.removeSuffix(".pdf") + "-compressed.pdf")
        val progress = object : Progress {
            override fun onProgress(done: UInt, total: UInt) {
                state = CompressState.Running(done.toInt(), total.toInt())
            }

            override fun isCancelled() = cancelled.get()
        }
        viewModelScope.launch {
            state = withContext(Dispatchers.IO) {
                try {
                    val input = context.contentResolver.openFileDescriptor(source.uri, "r")
                        ?: return@withContext CompressState.Failed("The file could not be opened.")
                    CompressState.Done(compress(input.detachFd(), output.writeFd(), level, progress), output)
                } catch (error: PdfException.Cancelled) {
                    output.delete()
                    CompressState.Idle
                } catch (error: PdfException.PasswordRequired) {
                    output.delete()
                    CompressState.Failed("This PDF is password protected. Remove its password before compressing it.")
                } catch (error: PdfException) {
                    output.delete()
                    CompressState.Failed("Compression failed: ${error.message}")
                } catch (error: FileNotFoundException) {
                    output.delete()
                    CompressState.Failed("The file is gone or HolyPDF can no longer read it.")
                }
            }
        }
    }

    fun cancel() = cancelled.set(true)

    fun save(destination: Uri) {
        val done = state as? CompressState.Done ?: return
        viewModelScope.launch {
            withContext(Dispatchers.IO) { done.output.copyTo(destination) }
            savedTo = destination
        }
    }

    private fun reset() {
        (state as? CompressState.Done)?.output?.delete()
        state = CompressState.Idle
        savedTo = null
    }

    override fun onCleared() {
        cancel()
    }
}
