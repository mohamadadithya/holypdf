//! PDF processing core for HolyPDF, exposed to Kotlin through UniFFI.

use std::fs::File;
use std::os::fd::{FromRawFd, RawFd};
use std::sync::{Mutex, OnceLock};

use pdfium_render::prelude::*;

uniffi::setup_scaffolding!();

mod compress;
pub use compress::{CompressLevel, CompressResult, compress};

static PDFIUM: OnceLock<Pdfium> = OnceLock::new();
static PDFIUM_INIT: Mutex<()> = Mutex::new(());

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum PdfError {
    #[error("the file is not a valid PDF")]
    InvalidPdf,
    #[error("the PDF needs a password")]
    PasswordRequired,
    #[error("the password is wrong")]
    WrongPassword,
    #[error("page {index} does not exist")]
    PageOutOfRange { index: u32 },
    #[error("PDFium is not loaded; call init first")]
    NotInitialized,
    #[error("I/O error: {reason}")]
    Io { reason: String },
    #[error("PDFium error: {reason}")]
    Pdfium { reason: String },
    #[error("the operation was cancelled")]
    Cancelled,
}

impl From<std::io::Error> for PdfError {
    fn from(error: std::io::Error) -> Self {
        PdfError::Io {
            reason: error.to_string(),
        }
    }
}

/// Reports progress of a long operation and asks whether to stop. Kotlin implements it.
#[uniffi::export(with_foreign)]
pub trait Progress: Send + Sync {
    fn on_progress(&self, done: u32, total: u32);
    fn is_cancelled(&self) -> bool;
}

/// Takes ownership of an open file descriptor handed over from Kotlin.
fn file_from_fd(fd: i32) -> Result<File, PdfError> {
    if fd < 0 {
        return Err(PdfError::Io {
            reason: format!("invalid file descriptor {fd}"),
        });
    }
    // SAFETY: the caller hands over an open descriptor it no longer uses.
    Ok(unsafe { File::from_raw_fd(fd as RawFd) })
}

impl From<PdfiumError> for PdfError {
    fn from(error: PdfiumError) -> Self {
        PdfError::Pdfium {
            reason: error.to_string(),
        }
    }
}

/// Size of a page in PDF points (1/72 inch).
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct PageSize {
    pub width: f32,
    pub height: f32,
}

/// A rectangle in PDF points, with the origin at the page's bottom left.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// One match of a text search: the page it is on and the boxes around its text.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SearchHit {
    pub page: u32,
    pub rects: Vec<Rect>,
}

/// A rendered page. `pixels` is RGBA, 4 bytes per pixel, rows packed without padding,
/// which is the memory layout of an Android `ARGB_8888` bitmap.
#[derive(uniffi::Record)]
pub struct RenderedPage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Loads the PDFium library. Call once before opening documents; later calls do nothing.
///
/// On Android pass `"libpdfium.so"` after `System.loadLibrary("pdfium")`, so the bundled copy is found.
#[uniffi::export]
pub fn init(library_path: String) -> Result<(), PdfError> {
    let _guard = PDFIUM_INIT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if PDFIUM.get().is_some() {
        return Ok(());
    }
    let bindings = Pdfium::bind_to_library(&library_path).map_err(|error| PdfError::Io {
        reason: format!("cannot load {library_path}: {error}"),
    })?;
    let _ = PDFIUM.set(Pdfium::new(bindings));
    Ok(())
}

#[derive(uniffi::Object)]
pub struct Document {
    // PDFium is not thread-safe; one lock per document keeps a page's calls together.
    inner: Mutex<PdfDocument<'static>>,
}

#[uniffi::export]
impl Document {
    /// Opens the PDF behind `fd`. Takes ownership of `fd`: Kotlin passes
    /// `ParcelFileDescriptor.detachFd()`, and the document closes it when it is dropped.
    #[uniffi::constructor]
    pub fn open(fd: i32, password: Option<String>) -> Result<Self, PdfError> {
        let file = file_from_fd(fd)?;
        let pdfium = PDFIUM.get().ok_or(PdfError::NotInitialized)?;
        let document = pdfium
            .load_pdf_from_reader(file, password.as_deref())
            .map_err(|error| match error {
                PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
                    if password.is_some() {
                        PdfError::WrongPassword
                    } else {
                        PdfError::PasswordRequired
                    }
                }
                PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::FormatError) => {
                    PdfError::InvalidPdf
                }
                other => other.into(),
            })?;
        Ok(Self {
            inner: Mutex::new(document),
        })
    }

    pub fn page_count(&self) -> u32 {
        self.lock().pages().len() as u32
    }

    /// Sizes of every page, in points, without loading the pages.
    pub fn page_sizes(&self) -> Result<Vec<PageSize>, PdfError> {
        let document = self.lock();
        let sizes = document.pages().page_sizes()?;
        Ok(sizes
            .iter()
            .map(|size| PageSize {
                width: size.width().value,
                height: size.height().value,
            })
            .collect())
    }

    /// Renders page `index` at `width` pixels wide; the height follows the page's aspect ratio.
    pub fn render_page(&self, index: u32, width: u32) -> Result<RenderedPage, PdfError> {
        let document = self.lock();
        let page = Self::page(&document, index)?;
        let config = PdfRenderConfig::new()
            .set_target_width(width as Pixels)
            .set_reverse_byte_order(true)
            .render_form_data(true);
        let bitmap = page.render_with_config(&config)?;
        Ok(RenderedPage {
            width: bitmap.width() as u32,
            height: bitmap.height() as u32,
            pixels: bitmap.as_raw_bytes(),
        })
    }

    /// Finds `query` in every page, ignoring case. Returns matches in reading order.
    // shortcut: searches the whole document in one call; add progress and cancel if large files feel slow.
    pub fn search(&self, query: String) -> Result<Vec<SearchHit>, PdfError> {
        if query.trim().is_empty() {
            return Ok(Vec::new());
        }
        let document = self.lock();
        let options = PdfSearchOptions::new();
        let mut hits = Vec::new();
        for (index, page) in document.pages().iter().enumerate() {
            let text = page.text()?;
            let search = text.search(&query, &options)?;
            for segments in search.iter(PdfSearchDirection::SearchForward) {
                let rects = segments
                    .iter()
                    .map(|segment| {
                        let bounds = segment.bounds();
                        Rect {
                            left: bounds.left().value,
                            top: bounds.top().value,
                            right: bounds.right().value,
                            bottom: bounds.bottom().value,
                        }
                    })
                    .collect();
                hits.push(SearchHit {
                    page: index as u32,
                    rects,
                });
            }
        }
        Ok(hits)
    }
}

impl Document {
    fn lock(&self) -> std::sync::MutexGuard<'_, PdfDocument<'static>> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn page<'a>(document: &'a PdfDocument<'static>, index: u32) -> Result<PdfPage<'a>, PdfError> {
        if index >= document.pages().len() as u32 {
            return Err(PdfError::PageOutOfRange { index });
        }
        Ok(document.pages().get(index as PdfPageIndex)?)
    }
}

#[cfg(test)]
mod tests;
