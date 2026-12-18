package io.github.mohamadadithya.holypdf

import android.app.Application
import android.net.Uri
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            HolyPdfTheme {
                val navController = rememberNavController()
                fun openViewer(uri: Uri) = navController.navigate("viewer/${Uri.encode(uri.toString())}")
                NavHost(navController, startDestination = "home") {
                    composable("home") {
                        HomeScreen(
                            onOpenFile = ::openViewer,
                            onToolClick = { tool -> navController.navigate("tool/${tool.name}") },
                            onAbout = { navController.navigate("about") },
                        )
                    }
                    composable("about") { AboutScreen(onBack = { navController.popBackStack() }) }
                    composable("viewer/{uri}") { entry ->
                        val uri = Uri.parse(entry.arguments?.getString("uri").orEmpty())
                        val application = LocalContext.current.applicationContext as Application
                        ViewerScreen(viewModel { ViewerViewModel(application, uri) }, onBack = { navController.popBackStack() })
                    }
                    composable("tool/{name}") { entry ->
                        val tool = Tool.valueOf(entry.arguments?.getString("name").orEmpty())
                        val onBack: () -> Unit = { navController.popBackStack() }
                        val application = LocalContext.current.applicationContext as Application
                        when (tool) {
                            Tool.Scan -> ScanScreen(viewModel(), onBack, ::openViewer)
                            Tool.Compress -> CompressScreen(viewModel(), onBack, ::openViewer)
                            Tool.Merge -> MergeScreen(viewModel(), onBack, ::openViewer)
                            Tool.Split -> SplitScreen(viewModel(), onBack, ::openViewer)
                            Tool.Pages -> PagesScreen(viewModel(), onBack, ::openViewer)
                            Tool.ImagesToPdf -> ImagesToPdfScreen(viewModel(), onBack, ::openViewer)
                            Tool.PdfToImages -> PdfToImagesScreen(viewModel(), onBack, ::openViewer)
                            Tool.Protect -> PasswordScreen(viewModel { PasswordViewModel(application, protect = true) }, onBack, ::openViewer)
                            Tool.Unlock -> PasswordScreen(viewModel { PasswordViewModel(application, protect = false) }, onBack, ::openViewer)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun HolyPdfTheme(content: @Composable () -> Unit) {
    val dark = isSystemInDarkTheme()
    val context = LocalContext.current
    val colorScheme = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
        if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
    } else {
        if (dark) darkColorScheme() else lightColorScheme()
    }
    MaterialTheme(colorScheme = colorScheme, content = content)
}
