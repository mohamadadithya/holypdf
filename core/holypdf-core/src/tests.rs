use super::*;
use lopdf::content::{Content, Operation};
use lopdf::encryption::{EncryptionState, EncryptionVersion, Permissions};
use lopdf::{Object, Stream, StringFormat, dictionary};
use std::os::fd::IntoRawFd;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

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

    fn write_fd(&self) -> i32 {
        File::create(&self.0).unwrap().into_raw_fd()
    }

    fn bytes(&self) -> Vec<u8> {
        std::fs::read(&self.0).unwrap()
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

/// A one-page PDF with the text "Holiday photo" over a 2400 by 1800 JPEG at quality 95.
fn pdf_with_photo() -> (Vec<u8>, Vec<u8>) {
    let (width, height) = (2400u32, 1800u32);
    // A smooth gradient with fine noise compresses like a real photo, not like a flat test pattern.
    let photo = image::RgbImage::from_fn(width, height, |x, y| {
        let noise = ((x.wrapping_mul(7919) ^ y.wrapping_mul(104729)) % 23) as u8;
        image::Rgb([
            (x * 255 / width) as u8 ^ noise,
            (y * 255 / height) as u8,
            noise.wrapping_mul(9),
        ])
    });
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 95)
        .encode_image(&photo)
        .unwrap();

    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(
        dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" },
    );
    let image_id = doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Image", "Width" => width as i64, "Height" => height as i64,
            "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8, "Filter" => "DCTDecode",
        },
        jpeg.clone(),
    ));
    let content = Content {
        operations: vec![
            Operation::new("q", vec![]),
            Operation::new(
                "cm",
                vec![
                    595.into(),
                    0.into(),
                    0.into(),
                    446.into(),
                    0.into(),
                    300.into(),
                ],
            ),
            Operation::new("Do", vec!["Im1".into()]),
            Operation::new("Q", vec![]),
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 24.into()]),
            Operation::new("Td", vec![72.into(), 200.into()]),
            Operation::new(
                "Tj",
                vec![Object::String(
                    b"Holiday photo".to_vec(),
                    StringFormat::Literal,
                )],
            ),
            Operation::new("ET", vec![]),
        ],
    };
    let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Contents" => content_id,
        "Resources" => dictionary! { "Font" => dictionary! { "F1" => font_id }, "XObject" => dictionary! { "Im1" => image_id } },
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(
            dictionary! { "Type" => "Pages", "Kids" => vec![page_id.into()], "Count" => 1 },
        ),
    );
    let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog_id);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    (bytes, jpeg)
}

/// Records progress calls and cancels once `cancel_at` calls have been seen.
struct Recorder {
    calls: Mutex<Vec<(u32, u32)>>,
    cancel_at: Option<usize>,
}

impl Recorder {
    fn new(cancel_at: Option<usize>) -> Arc<Self> {
        Arc::new(Self {
            calls: Mutex::new(Vec::new()),
            cancel_at,
        })
    }
}

impl Progress for Recorder {
    fn on_progress(&self, done: u32, total: u32) {
        self.calls.lock().unwrap().push((done, total));
    }

    fn is_cancelled(&self) -> bool {
        self.cancel_at
            .is_some_and(|at| self.calls.lock().unwrap().len() >= at)
    }
}

fn run_compress(
    name: &str,
    input: &[u8],
    level: CompressLevel,
    progress: Arc<Recorder>,
) -> (Result<CompressResult, PdfError>, TempFile) {
    let input = TempFile::new(&format!("{name}-in.pdf"), input);
    let output = TempFile::new(&format!("{name}-out.pdf"), b"");
    let result = compress(input.fd(), output.write_fd(), level, progress);
    (result, output)
}

fn only_image(bytes: &[u8]) -> Stream {
    let doc = lopdf::Document::load_mem(bytes).unwrap();
    let images: Vec<Stream> = doc
        .objects
        .values()
        .filter_map(|object| object.as_stream().ok())
        .filter(|stream| matches!(stream.dict.get(b"Subtype"), Ok(Object::Name(name)) if name == b"Image"))
        .cloned()
        .collect();
    assert_eq!(images.len(), 1);
    images.into_iter().next().unwrap()
}

#[test]
fn medium_shrinks_photo_and_keeps_text() {
    let (input, _) = pdf_with_photo();
    let progress = Recorder::new(None);
    let (result, output) = run_compress("medium", &input, CompressLevel::Medium, progress.clone());
    let result = result.unwrap();
    assert_eq!(result.original_bytes, input.len() as u64);
    assert_eq!(result.compressed_bytes, output.bytes().len() as u64);
    assert!(
        result.compressed_bytes < result.original_bytes / 2,
        "{result:?}"
    );

    let image = only_image(&output.bytes());
    assert_eq!(image.dict.get(b"Width").unwrap().as_i64().unwrap(), 2000);
    assert_eq!(image.dict.get(b"Height").unwrap().as_i64().unwrap(), 1500);

    let document = open("medium-check.pdf", &output.bytes(), None).unwrap();
    assert_eq!(document.page_count(), 1);
    assert_eq!(document.search("holiday photo".into()).unwrap().len(), 1);
    assert_eq!(progress.calls.lock().unwrap().last(), Some(&(2, 2)));
}

#[test]
fn high_is_smaller_than_medium() {
    let (input, _) = pdf_with_photo();
    let (medium, _medium_file) = run_compress(
        "level-medium",
        &input,
        CompressLevel::Medium,
        Recorder::new(None),
    );
    let (high, _high_file) = run_compress(
        "level-high",
        &input,
        CompressLevel::High,
        Recorder::new(None),
    );
    assert!(high.unwrap().compressed_bytes < medium.unwrap().compressed_bytes);
}

#[test]
fn low_leaves_images_untouched() {
    let (input, jpeg) = pdf_with_photo();
    let (result, output) = run_compress("low", &input, CompressLevel::Low, Recorder::new(None));
    result.unwrap();
    assert_eq!(only_image(&output.bytes()).content, jpeg);
}

#[test]
fn cancel_stops_compression() {
    let (input, _) = pdf_with_photo();
    let (result, _output) = run_compress(
        "cancel",
        &input,
        CompressLevel::Medium,
        Recorder::new(Some(1)),
    );
    assert!(matches!(result, Err(PdfError::Cancelled)));
}

#[test]
fn refuses_password_protected_pdf() {
    let (result, _output) = run_compress(
        "locked",
        &pdf_with_pages(1, Some(PASSWORD)),
        CompressLevel::Low,
        Recorder::new(None),
    );
    assert!(matches!(result, Err(PdfError::PasswordRequired)));
}
