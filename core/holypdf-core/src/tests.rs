use super::*;
use lopdf::content::{Content, Operation};
use lopdf::encryption::{EncryptionState, EncryptionVersion, Permissions};
use lopdf::{Object, Stream, StringFormat, dictionary};
use std::os::fd::IntoRawFd;
use std::path::{Path, PathBuf};

const PASSWORD: &str = "secret";

fn init_pdfium() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../pdfium/lib");
    let library = Pdfium::pdfium_platform_library_name_at_path(&directory);
    init(library.to_string_lossy().into_owned()).expect("run scripts/fetch-pdfium.sh host first");
}

/// A PDF whose page `n` (from 1) is A4 portrait and shows the text "Page n of HolyPDF".
fn pdf_with_pages(count: usize, password: Option<&str>) -> Vec<u8> {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(
        dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" },
    );
    let resources_id = doc.add_object(dictionary! { "Font" => dictionary! { "F1" => font_id } });
    let kids: Vec<Object> = (1..=count)
        .map(|number| {
            let content = Content {
                operations: vec![
                    Operation::new("BT", vec![]),
                    Operation::new("Tf", vec!["F1".into(), 24.into()]),
                    Operation::new("Td", vec![72.into(), 720.into()]),
                    Operation::new(
                        "Tj",
                        vec![Object::String(
                            format!("Page {number} of HolyPDF").into_bytes(),
                            StringFormat::Literal,
                        )],
                    ),
                    Operation::new("ET", vec![]),
                ],
            };
            let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
            doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
                "Contents" => content_id,
                "Resources" => resources_id,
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
    let id = Object::String(b"holypdf-test-id".to_vec(), StringFormat::Literal);
    doc.trailer.set("ID", vec![id.clone(), id]);
    if let Some(password) = password {
        let state = EncryptionState::try_from(EncryptionVersion::V2 {
            document: &doc,
            owner_password: password,
            user_password: password,
            key_length: 128,
            permissions: Permissions::all(),
        })
        .unwrap();
        doc.encrypt(&state).unwrap();
    }
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

/// A temporary file that is deleted when dropped.
struct TempFile(PathBuf);

impl TempFile {
    fn new(name: &str, bytes: &[u8]) -> Self {
        let path = std::env::temp_dir().join(format!("holypdf-{}-{name}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        Self(path)
    }

    fn fd(&self) -> i32 {
        File::open(&self.0).unwrap().into_raw_fd()
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn open(name: &str, bytes: &[u8], password: Option<&str>) -> Result<Document, PdfError> {
    init_pdfium();
    let file = TempFile::new(name, bytes);
    Document::open(file.fd(), password.map(str::to_owned))
}

#[test]
fn reads_page_count_and_sizes() {
    let document = open("three.pdf", &pdf_with_pages(3, None), None).unwrap();
    assert_eq!(document.page_count(), 3);
    assert_eq!(
        document.page_sizes().unwrap(),
        vec![
            PageSize {
                width: 595.0,
                height: 842.0
            };
            3
        ]
    );
}

#[test]
fn renders_rgba_at_requested_width() {
    let document = open("render.pdf", &pdf_with_pages(1, None), None).unwrap();
    let page = document.render_page(0, 300).unwrap();
    assert_eq!(page.width, 300);
    assert_eq!(page.height, (300.0_f32 * 842.0 / 595.0).round() as u32);
    assert_eq!(page.pixels.len(), (page.width * page.height * 4) as usize);
    // The top left corner is blank paper: opaque white.
    assert_eq!(&page.pixels[..4], &[255, 255, 255, 255]);
    // The text makes some pixels dark.
    assert!(page.pixels.chunks(4).any(|pixel| pixel[0] < 128));
}

#[test]
fn rejects_page_out_of_range() {
    let document = open("range.pdf", &pdf_with_pages(1, None), None).unwrap();
    assert!(matches!(
        document.render_page(1, 100),
        Err(PdfError::PageOutOfRange { index: 1 })
    ));
}

#[test]
fn finds_text_on_the_right_pages() {
    let document = open("search.pdf", &pdf_with_pages(3, None), None).unwrap();
    let hits = document.search("page 2".into()).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].page, 1);
    let rect = hits[0].rects[0];
    assert!(
        rect.left >= 70.0
            && rect.bottom >= 700.0
            && rect.right > rect.left
            && rect.top > rect.bottom
    );
    assert_eq!(document.search("holypdf".into()).unwrap().len(), 3);
    assert!(document.search("  ".into()).unwrap().is_empty());
}

#[test]
fn opens_encrypted_pdf_only_with_the_password() {
    let bytes = pdf_with_pages(2, Some(PASSWORD));
    assert!(matches!(
        open("locked-none.pdf", &bytes, None),
        Err(PdfError::PasswordRequired)
    ));
    assert!(matches!(
        open("locked-wrong.pdf", &bytes, Some("nope")),
        Err(PdfError::WrongPassword)
    ));
    assert_eq!(
        open("locked-right.pdf", &bytes, Some(PASSWORD))
            .unwrap()
            .page_count(),
        2
    );
}

#[test]
fn rejects_non_pdf() {
    assert!(matches!(
        open("text.pdf", b"not a pdf", None),
        Err(PdfError::InvalidPdf)
    ));
}

#[test]
fn rejects_negative_fd() {
    assert!(matches!(Document::open(-1, None), Err(PdfError::Io { .. })));
}
