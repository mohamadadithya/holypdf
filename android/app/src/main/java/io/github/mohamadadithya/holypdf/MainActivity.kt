package io.github.mohamadadithya.holypdf

import android.app.Application
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.platform.LocalContext
import androidx.core.util.Consumer
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import androidx.navigation.navArgument

private const val TRANSITION_MILLIS = 250
private const val VIEWER_ROUTE = "viewer/{uri}"

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val sharedPdf = pdfToView(intent)
        setContent {
            HolyPdfTheme {
                val navController = rememberNavController()
                fun openViewer(uri: Uri) = navController.navigate("viewer/${Uri.encode(uri.toString())}")
                DisposableEffect(navController) {
                    val listener = Consumer<Intent> { newIntent -> pdfToView(newIntent)?.let(::openViewer) }
                    addOnNewIntentListener(listener)
                    onDispose { removeOnNewIntentListener(listener) }
                }
                NavHost(
                    navController,
                    // A PDF opened from another app starts in the viewer, so going back returns to that app.
                    startDestination = if (sharedPdf == null) "home" else VIEWER_ROUTE,
                    enterTransition = { fadeIn(tween(TRANSITION_MILLIS)) + slideInHorizontally(tween(TRANSITION_MILLIS)) { it / 10 } },
                    exitTransition = { fadeOut(tween(TRANSITION_MILLIS)) },
                    popEnterTransition = { fadeIn(tween(TRANSITION_MILLIS)) },
                    popExitTransition = { fadeOut(tween(TRANSITION_MILLIS)) + slideOutHorizontally(tween(TRANSITION_MILLIS)) { it / 10 } },
                ) {
                    composable("home") {
                        HomeScreen(
                            onOpenFile = ::openViewer,
                            onToolClick = { tool -> navController.navigate("tool/${tool.name}") },
                            onAbout = { navController.navigate("about") },
                        )
                    }
                    composable("about") { AboutScreen(onBack = { navController.popBackStack() }) }
                    composable(VIEWER_ROUTE, listOf(navArgument("uri") { defaultValue = sharedPdf?.toString().orEmpty() })) { entry ->
                        val uri = Uri.parse(entry.arguments?.getString("uri").orEmpty())
                        val application = LocalContext.current.applicationContext as Application
                        ViewerScreen(viewModel { ViewerViewModel(application, uri) }, onBack = onBackPressedDispatcher::onBackPressed)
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

    /** The PDF another app asked HolyPDF to show, if that is why it was started. */
    private fun pdfToView(intent: Intent): Uri? = intent.data.takeIf { intent.action == Intent.ACTION_VIEW }
}
