package io.github.mohamadadithya.holypdf

import android.app.Application
import android.net.Uri
import android.text.format.Formatter
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import io.github.mohamadadithya.holypdf.core.CompressLevel
import io.github.mohamadadithya.holypdf.core.compress

class CompressViewModel(application: Application) : AndroidViewModel(application) {
    private val context get() = getApplication<Application>()
    val task = ToolTask(viewModelScope, application)

    var source by mutableStateOf<SourceFile?>(null)
        private set
    var level by mutableStateOf(CompressLevel.MEDIUM)

    fun choose(uri: Uri) {
        source = context.sourceFile(uri)
        task.reset()
    }

    fun start() {
        val source = source ?: return
        val output = OutputFile(context, "${source.baseName}-compressed.pdf")
        task.run(output) {
            val result = compress(context.readFd(source.uri), output.writeFd(), level, task.progress)
            val original = result.originalBytes.toLong()
            val compressed = result.compressedBytes.toLong()
            if (compressed >= original) {
                output.delete()
                return@run TaskState.Done(null, "This level cannot make this PDF smaller. Try a higher level.")
            }
            val size = { bytes: Long -> Formatter.formatShortFileSize(context, bytes) }
            TaskState.Done(output, "${size(original)} → ${size(compressed)} (${100 - compressed * 100 / original}% smaller)")
        }
    }

    override fun onCleared() = task.cancel()
}
