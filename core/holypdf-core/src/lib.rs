//! PDF processing core for HolyPDF, exposed to Kotlin through UniFFI.

use std::fs::File;
use std::os::fd::{FromRawFd, RawFd};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use pdfium_render::prelude::*;

uniffi::setup_scaffolding!();

mod compress;
mod detect;
mod edit;
mod fingers;
mod images;
mod scan;
mod security;
pub use compress::{CompressLevel, CompressResult, compress};
pub use edit::{PageEdit, merge, parse_page_ranges, rearrange};
pub use images::images_to_pdf;
pub use scan::{Corner, Corners, ScanLook, ScanPage, ScanPhoto, corners_make_a_page, scan_to_pdf};
pub use security::{decrypt, encrypt};

/// Most images worked on at once. A full-size photo takes tens of MiB while decoded.
// shortcut: a fixed worker cap, not a memory budget; size it from free memory if low-end phones run out.
const MAX_WORKERS: usize = 4;

/// Runs `work` on every item on up to `MAX_WORKERS` threads and returns the results in order.
/// Progress goes out as `done` of `total`, counting from `done = 0`. The calling thread alone
/// reports progress and checks for cancellation, so foreign callbacks stay on it.
pub(crate) fn parallel_map<T: Send, R: Send>(
    items: Vec<T>,
    total: u32,
    progress: &dyn Progress,
    work: impl Fn(T) -> R + Sync,
) -> Result<Vec<R>, PdfError> {
    parallel_map_on(MAX_WORKERS, items, total, progress, work)
}

/// `parallel_map` with its own thread limit, for work that needs more memory per item.
pub(crate) fn parallel_map_on<T: Send, R: Send>(
    max_workers: usize,
    items: Vec<T>,
    total: u32,
    progress: &dyn Progress,
    work: impl Fn(T) -> R + Sync,
) -> Result<Vec<R>, PdfError> {
    let count = items.len();
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .clamp(1, max_workers)
        .min(count.max(1));
    let queue = Mutex::new(items.into_iter().enumerate());
    let results = Mutex::new(Vec::with_capacity(count));
    let finished = AtomicUsize::new(0);
    let cancelled = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    while !cancelled.load(Ordering::Relaxed) {
                        let Some((index, item)) = queue.lock().unwrap().next() else {
                            break;
                        };
                        let result = work(item);
                        results.lock().unwrap().push((index, result));
                        finished.fetch_add(1, Ordering::Relaxed);
                    }
                })
            })
            .collect();
        let mut reported = None;
        // Ends when every worker has stopped, even one that panicked; the scope then re-raises it.
        while !handles.iter().all(|handle| handle.is_finished()) {
            let done = finished.load(Ordering::Relaxed);
            if reported != Some(done) {
                progress.on_progress(done as u32, total);
                reported = Some(done);
            }
            if progress.is_cancelled() {
                cancelled.store(true, Ordering::Relaxed);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let done = finished.load(Ordering::Relaxed);
        if reported != Some(done) {
            progress.on_progress(done as u32, total);
        }
    });
    if cancelled.into_inner() {
        return Err(PdfError::Cancelled);
    }
    let mut results = results.into_inner().unwrap();
    results.sort_unstable_by_key(|(index, _)| *index);
    Ok(results.into_iter().map(|(_, result)| result).collect())
}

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
    #[error("{reason}")]
    InvalidInput { reason: String },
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

/// Loads a PDF for editing with lopdf. Refuses password-protected files, including ones that open
/// without a password but restrict editing: writing them back would drop their protection.
fn load_editable(file: File) -> Result<lopdf::Document, PdfError> {
    let document = lopdf::Document::load_from(file).map_err(|error| match error {
        lopdf::Error::Decryption(_) | lopdf::Error::InvalidPassword => PdfError::PasswordRequired,
        lopdf::Error::IO(error) => error.into(),
        _ => PdfError::InvalidPdf,
    })?;
    if document.is_encrypted() || document.was_encrypted() {
        return Err(PdfError::PasswordRequired);
    }
    Ok(document)
}

/// Writes `document` with object streams to `output`. Returns the file size.
fn save_document(document: &mut lopdf::Document, output: File) -> Result<u64, PdfError> {
    let mut writer = std::io::BufWriter::new(output);
    document
        .save_modern(&mut writer)
        .map_err(|error| PdfError::Io {
            reason: error.to_string(),
        })?;
    let file = writer.into_inner().map_err(|error| error.into_error())?;
    Ok(file.metadata()?.len())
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

/// A rectangle in PDF points, with the origin at the bottom left of the page as it is shown.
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

/// One character of a page's text. `bounds` is missing for what PDFium adds, such as line ends.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TextChar {
    pub text: String,
    pub bounds: Option<Rect>,
}

/// PDFium marks a hyphen that splits a word across lines with one of these characters.
const LINE_END_HYPHENS: [char; 2] = ['\u{2}', '\u{fffe}'];

/// Turns PDFium's text coordinates, which ignore the page's rotation and crop box, into positions
/// on the page as it is shown.
struct ShownPage {
    bounds: PdfRect,
    rotation: PdfPageRenderRotation,
}

impl ShownPage {
    fn new(page: &PdfPage) -> Result<Self, PdfError> {
        Ok(Self {
            bounds: page.boundaries().bounding()?.bounds,
            rotation: page.rotation()?,
        })
    }

    fn rect(&self, rect: &PdfRect) -> Rect {
        let width = self.bounds.width().value;
        let height = self.bounds.height().value;
        let left = (rect.left() - self.bounds.left()).value;
        let right = (rect.right() - self.bounds.left()).value;
        let bottom = (rect.bottom() - self.bounds.bottom()).value;
        let top = (rect.top() - self.bounds.bottom()).value;
        let (left, top, right, bottom) = match self.rotation {
            PdfPageRenderRotation::None => (left, top, right, bottom),
            PdfPageRenderRotation::Degrees90 => (bottom, width - left, top, width - right),
            PdfPageRenderRotation::Degrees180 => {
                (width - right, height - bottom, width - left, height - top)
            }
            PdfPageRenderRotation::Degrees270 => (height - top, right, height - bottom, left),
        };
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }
}

/// A rendered page. `pixels` is RGBA, 4 bytes per pixel, rows packed without padding,
/// which is the memory layout of an Android `ARGB_8888` bitmap.
#[derive(uniffi::Record)]
pub struct RenderedPage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// File format for pages exported as images.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ExportFormat {
    Jpeg,
    Png,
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

    /// Renders page `index` at `dpi` dots per inch and encodes it as JPEG (quality 90) or PNG.
    pub fn export_page(
        &self,
        index: u32,
        dpi: u32,
        format: ExportFormat,
    ) -> Result<Vec<u8>, PdfError> {
        let width_points = {
            let document = self.lock();
            Self::page(&document, index)?.width().value
        };
        let width = (width_points * dpi as f32 / 72.0).round().max(1.0) as u32;
        let page = self.render_page(index, width)?;
        let (pixels, _) = page.pixels.as_chunks::<4>();
        let rgb: Vec<u8> = pixels.iter().flat_map(|&[r, g, b, _]| [r, g, b]).collect();
        let mut encoded = Vec::new();
        let result = match format {
            ExportFormat::Jpeg => {
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut encoded, 90).encode(
                    &rgb,
                    page.width,
                    page.height,
                    image::ExtendedColorType::Rgb8,
                )
            }
            ExportFormat::Png => image::ImageEncoder::write_image(
                image::codecs::png::PngEncoder::new(&mut encoded),
                &rgb,
                page.width,
                page.height,
                image::ExtendedColorType::Rgb8,
            ),
        };
        result.map_err(|error| PdfError::Io {
            reason: error.to_string(),
        })?;
        Ok(encoded)
    }

    /// Every character of page `index` in reading order, with its place on the page.
    pub fn page_chars(&self, index: u32) -> Result<Vec<TextChar>, PdfError> {
        let document = self.lock();
        let page = Self::page(&document, index)?;
        let shown = ShownPage::new(&page)?;
        let text = page.text()?;
        let mut chars = Vec::new();
        for char in text.chars().iter() {
            let Some(value) = char.unicode_char().filter(|c| !matches!(c, '\0' | '\r')) else {
                continue;
            };
            let bounds = char
                .loose_bounds()
                .ok()
                .filter(|bounds| bounds.width().value > 0.0 && bounds.height().value > 0.0)
                .map(|bounds| shown.rect(&bounds));
            let value = if LINE_END_HYPHENS.contains(&value) {
                '-'
            } else {
                value
            };
            chars.push(TextChar {
                text: value.to_string(),
                bounds,
            });
        }
        Ok(chars)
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
            let shown = ShownPage::new(&page)?;
            let text = page.text()?;
            let search = text.search(&query, &options)?;
            for segments in search.iter(PdfSearchDirection::SearchForward) {
                let rects = segments
                    .iter()
                    .map(|segment| shown.rect(&segment.bounds()))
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
