package io.github.mohamadadithya.holypdf

/** The PDF tools listed on the home screen, with the roadmap phase that delivers each. */
enum class Tool(val title: String, val phase: Int) {
    Compress("Compress", 3),
    Merge("Merge", 4),
    Split("Split", 4),
    Pages("Pages", 4),
    ImagesToPdf("Images to PDF", 4),
    PdfToImages("PDF to images", 4),
    Protect("Protect", 4),
    Unlock("Unlock", 4),
}
