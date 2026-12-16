package io.github.mohamadadithya.holypdf

import android.app.Application
import io.github.mohamadadithya.holypdf.core.init

class HolyPdfApp : Application() {
    override fun onCreate() {
        super.onCreate()
        // Load the bundled PDFium into the app's linker namespace, so the Rust core finds it by name.
        System.loadLibrary("pdfium")
        init("libpdfium.so")
    }
}
