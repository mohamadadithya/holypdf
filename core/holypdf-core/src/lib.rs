//! PDF processing core for HolyPDF, exposed to Kotlin through UniFFI.

use std::fs::File;
use std::os::fd::{FromRawFd, RawFd};

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum PdfError {
    #[error("the file is not a valid PDF")]
    InvalidPdf,
    #[error("I/O error: {reason}")]
    Io { reason: String },
}

/// Returns the number of pages in the PDF behind `fd`.
///
/// Takes ownership of `fd` and closes it before returning. Kotlin passes
/// `ParcelFileDescriptor.detachFd()`.
#[uniffi::export]
pub fn page_count(fd: i32) -> Result<u32, PdfError> {
    if fd < 0 {
        return Err(PdfError::Io {
            reason: format!("invalid file descriptor {fd}"),
        });
    }
    // SAFETY: the caller hands over an open descriptor it no longer uses.
    let file = unsafe { File::from_raw_fd(fd as RawFd) };
    let document = lopdf::Document::load_from(file).map_err(|_| PdfError::InvalidPdf)?;
    Ok(document.get_pages().len() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{Document, Object, dictionary};
    use std::os::fd::IntoRawFd;
    use std::path::PathBuf;

    fn write_temp(name: &str, bytes: &[u8]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("holypdf-{}-{name}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn pdf_with_pages(count: usize) -> Vec<u8> {
        let mut doc = Document::with_version("1.7");
        let pages_id = doc.new_object_id();
        let kids: Vec<Object> = (0..count)
            .map(|_| {
                doc.add_object(dictionary! {
                    "Type" => "Page",
                    "Parent" => pages_id,
                    "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
                })
                .into()
            })
            .collect();
        doc.objects.insert(
            pages_id,
            Object::Dictionary(
                dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count as i64 },
            ),
        );
        let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog_id);
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        bytes
    }

    fn open_fd(path: &PathBuf) -> i32 {
        File::open(path).unwrap().into_raw_fd()
    }

    #[test]
    fn counts_pages() {
        let path = write_temp("three.pdf", &pdf_with_pages(3));
        assert_eq!(page_count(open_fd(&path)).unwrap(), 3);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn rejects_non_pdf() {
        let path = write_temp("text.pdf", b"not a pdf");
        assert!(matches!(
            page_count(open_fd(&path)),
            Err(PdfError::InvalidPdf)
        ));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn rejects_negative_fd() {
        assert!(matches!(page_count(-1), Err(PdfError::Io { .. })));
    }
}
