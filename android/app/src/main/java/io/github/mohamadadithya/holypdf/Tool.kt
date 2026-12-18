package io.github.mohamadadithya.holypdf

import androidx.annotation.DrawableRes

/** The PDF tools listed on the home screen, in the order shown. */
enum class Tool(val title: String, val description: String, @param:DrawableRes val icon: Int) {
    Scan("Scan", "Turn paper into a PDF", R.drawable.ic_description),
    Compress("Compress", "Make a PDF smaller", R.drawable.ic_compress),
    Merge("Merge", "Combine PDFs into one", R.drawable.ic_call_merge),
    Split("Split", "Pull out page ranges", R.drawable.ic_call_split),
    Pages("Pages", "Rotate, delete, reorder", R.drawable.ic_view_module),
    ImagesToPdf("Images to PDF", "Turn photos into a PDF", R.drawable.ic_image),
    PdfToImages("PDF to images", "Save pages as pictures", R.drawable.ic_photo_library),
    Protect("Protect", "Add a password", R.drawable.ic_lock),
    Unlock("Unlock", "Remove a password", R.drawable.ic_lock_open),
}
