package io.github.mohamadadithya.holypdf

import android.app.Application
import android.net.Uri
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.ui.unit.dp
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.res.painterResource
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.material3.IconButton
import androidx.compose.material3.Icon
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import io.github.mohamadadithya.holypdf.core.decrypt
import io.github.mohamadadithya.holypdf.core.encrypt

/** Protect adds a password; Unlock removes it. */
class PasswordViewModel(application: Application, val protect: Boolean) : AndroidViewModel(application) {
    private val context get() = getApplication<Application>()
    val task = ToolTask(viewModelScope, application)

    var source by mutableStateOf<SourceFile?>(null)
        private set
    var password by mutableStateOf("")
    var confirmation by mutableStateOf("")

    val canStart get() = password.isNotEmpty() && (!protect || password == confirmation)

    fun choose(uri: Uri) {
        source = context.sourceFile(uri)
        task.reset()
    }

    fun start() {
        val source = source ?: return
        val password = password
        val output = OutputFile(context, "${source.baseName}-${if (protect) "protected" else "unlocked"}.pdf")
        task.run(output) {
            if (protect) {
                encrypt(context.readFd(source.uri), output.writeFd(), password)
                TaskState.Done(output, "The new PDF needs the password to open.")
            } else {
                decrypt(context.readFd(source.uri), output.writeFd(), password)
                TaskState.Done(output, "The new PDF opens without a password.")
            }
        }
    }

    override fun onCleared() = task.cancel()
}

@Composable
fun PasswordScreen(viewModel: PasswordViewModel, onBack: () -> Unit, onOpenFile: (Uri) -> Unit) {
    val task = viewModel.task
    val idle = task.state !is TaskState.Running
    val title = if (viewModel.protect) "Protect" else "Unlock"
    ToolScaffold(
        title,
        onBack,
        bottomBar = {
            if (viewModel.source != null) {
                TaskBar(task, if (viewModel.protect) "Add password" else "Remove password", viewModel.canStart, cancellable = false, onStart = viewModel::start)
            }
        },
    ) {
        PdfPicker(viewModel.source, idle, viewModel::choose)
        if (viewModel.source == null) return@ToolScaffold
        Section("Password") {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.padding(16.dp)) {
                PasswordField(if (viewModel.protect) "New password" else "Password of this PDF", viewModel.password, idle) {
                    viewModel.password = it
                }
                if (viewModel.protect) {
                    val mismatch = viewModel.confirmation.isNotEmpty() && viewModel.confirmation != viewModel.password
                    PasswordField("Repeat password", viewModel.confirmation, idle, error = if (mismatch) "The passwords differ." else null) {
                        viewModel.confirmation = it
                    }
                }
            }
        }
        if (viewModel.protect) {
            Hint("Encrypted with AES-256. Keep this password safe: nobody, including HolyPDF, can open the PDF without it.")
        }
        TaskStatus(task, onOpenFile)
    }
}

@Composable
private fun PasswordField(label: String, value: String, enabled: Boolean, error: String? = null, onChange: (String) -> Unit) {
    var visible by rememberSaveable { mutableStateOf(false) }
    OutlinedTextField(
        value = value,
        onValueChange = onChange,
        label = { Text(label) },
        isError = error != null,
        supportingText = error?.let { { Text(it) } },
        visualTransformation = if (visible) VisualTransformation.None else PasswordVisualTransformation(),
        trailingIcon = {
            IconButton(onClick = { visible = !visible }) {
                Icon(
                    painterResource(if (visible) R.drawable.ic_visibility_off else R.drawable.ic_visibility),
                    contentDescription = if (visible) "Hide password" else "Show password",
                )
            }
        },
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
        enabled = enabled,
        singleLine = true,
        modifier = Modifier.fillMaxWidth(),
    )
}
