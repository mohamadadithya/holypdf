use super::*;
use lopdf::content::{Content, Operation};
use lopdf::encryption::{EncryptionState, EncryptionVersion, Permissions};
use lopdf::{Object, Stream, StringFormat, dictionary};
use std::io::Cursor;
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
fn reads_the_text_of_one_page() {
    let mut pdf = lopdf::Document::load_mem(&pdf_with_pages(3, None)).unwrap();
    let pages = pdf.get_pages();
    let lines = b"BT /F1 24 Tf 72 720 Td (An exam-) Tj 0 -30 Td (ple here) Tj ET";
    pdf.change_page_content(pages[&2], lines.to_vec()).unwrap();
    pdf.change_page_content(pages[&3], Vec::new()).unwrap();
    let mut bytes = Vec::new();
    pdf.save_to(&mut bytes).unwrap();

    let document = open("text.pdf", &bytes, None).unwrap();
    let page_text = |index| -> String {
        let chars = document.page_chars(index).unwrap();
        chars.into_iter().map(|char| char.text).collect()
    };
    assert_eq!(page_text(0), "Page 1 of HolyPDF");
    let text = page_text(1);
    assert!(text.starts_with("An exam-"), "{text:?}");
    assert!(text.ends_with("ple here"), "{text:?}");
    assert!(
        !text.contains(|c: char| c.is_control() && c != '\n'),
        "{text:?}"
    );
    assert_eq!(page_text(2), "");
    assert!(matches!(
        document.page_chars(3),
        Err(PdfError::PageOutOfRange { index: 3 })
    ));
}

#[test]
fn text_positions_match_the_rendered_page() {
    for rotation in [0, 90, 180, 270] {
        let mut pdf = lopdf::Document::load_mem(&pdf_with_pages(1, None)).unwrap();
        let page_id = pdf.get_pages()[&1];
        let page = pdf.get_object_mut(page_id).unwrap().as_dict_mut().unwrap();
        page.set("Rotate", rotation);
        page.set(
            "CropBox",
            vec![50.into(), 600.into(), 450.into(), 800.into()],
        );
        let mut bytes = Vec::new();
        pdf.save_to(&mut bytes).unwrap();

        let name = format!("positions-{rotation}.pdf");
        let document = open(&name, &bytes, None).unwrap();
        let chars = document.page_chars(0).unwrap();
        let text: String = chars.iter().map(|char| char.text.as_str()).collect();
        assert_eq!(text, "Page 1 of HolyPDF");
        let char_boxes: Vec<Rect> = chars.iter().filter_map(|char| char.bounds).collect();
        let hit_boxes = document.search(text).unwrap().remove(0).rects;

        let size = document.page_sizes().unwrap()[0];
        let image = document.render_page(0, size.width as u32 * 2).unwrap();
        let scale = image.width as f32 / size.width;
        let (pixels, _) = image.pixels.as_chunks::<4>();
        let ink: Vec<(f32, f32)> = (0..)
            .zip(pixels)
            .filter(|(_, pixel)| pixel[0] < 128)
            .map(|(position, _): (u32, _)| {
                let x = (position % image.width) as f32 / scale;
                let y = size.height - (position / image.width) as f32 / scale;
                (x, y)
            })
            .collect();
        assert!(!ink.is_empty());
        for boxes in [char_boxes, hit_boxes] {
            let inside = |rect: &Rect, x: f32, y: f32| {
                x >= rect.left - 1.5
                    && x <= rect.right + 1.5
                    && y >= rect.bottom - 1.5
                    && y <= rect.top + 1.5
            };
            for &(x, y) in &ink {
                assert!(
                    boxes.iter().any(|rect| inside(rect, x, y)),
                    "ink at {x}, {y} is outside the text at rotation {rotation}: {boxes:?}"
                );
            }
        }
    }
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

// ---- Page tools, merge, images and passwords ----

/// Moves every page's MediaBox and Resources up to the page tree root, so pages inherit them.
fn with_inherited_attributes(bytes: &[u8]) -> Vec<u8> {
    let mut doc = lopdf::Document::load_mem(bytes).unwrap();
    let page_ids: Vec<_> = doc.get_pages().into_values().collect();
    let first = doc.get_dictionary(page_ids[0]).unwrap().clone();
    let root = first.get(b"Parent").unwrap().as_reference().unwrap();
    for id in &page_ids {
        let page = doc.get_dictionary_mut(*id).unwrap();
        page.remove(b"MediaBox");
        page.remove(b"Resources");
    }
    let tree = doc.get_dictionary_mut(root).unwrap();
    tree.set("MediaBox", first.get(b"MediaBox").unwrap().clone());
    tree.set("Resources", first.get(b"Resources").unwrap().clone());
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

/// Runs a tool that reads `inputs` and writes one output file; returns its result and the output.
fn run_tool<T>(
    name: &str,
    inputs: &[&[u8]],
    tool: impl FnOnce(Vec<i32>, i32) -> Result<T, PdfError>,
) -> (Result<T, PdfError>, TempFile) {
    let files: Vec<TempFile> = inputs
        .iter()
        .enumerate()
        .map(|(i, bytes)| TempFile::new(&format!("{name}-in{i}"), bytes))
        .collect();
    let output = TempFile::new(&format!("{name}-out.pdf"), b"");
    let result = tool(files.iter().map(TempFile::fd).collect(), output.write_fd());
    (result, output)
}

/// Pages on which `text` appears, from 0.
fn pages_with(document: &Document, text: &str) -> Vec<u32> {
    document
        .search(text.into())
        .unwrap()
        .iter()
        .map(|hit| hit.page)
        .collect()
}

fn all_stream_text(bytes: &[u8]) -> String {
    let mut doc = lopdf::Document::load_mem(bytes).unwrap();
    doc.decompress();
    doc.objects
        .values()
        .filter_map(|object| object.as_stream().ok())
        .map(|stream| String::from_utf8_lossy(&stream.content).into_owned())
        .collect()
}

#[test]
fn rearrange_picks_orders_and_rotates_pages() {
    let input = with_inherited_attributes(&pdf_with_pages(3, None));
    let edits = vec![
        PageEdit {
            index: 2,
            rotation: 90,
        },
        PageEdit {
            index: 0,
            rotation: 0,
        },
    ];
    let (result, output) = run_tool("rearrange", &[&input], |fds, out| {
        rearrange(fds[0], out, edits)
    });
    result.unwrap();
    let document = open("rearrange-check.pdf", &output.bytes(), None).unwrap();
    assert_eq!(document.page_count(), 2);
    assert_eq!(pages_with(&document, "Page 3 of"), vec![0]);
    assert_eq!(pages_with(&document, "Page 1 of"), vec![1]);
    let sizes = document.page_sizes().unwrap();
    assert_eq!(
        sizes[0],
        PageSize {
            width: 842.0,
            height: 595.0
        },
        "the turned page lies on its side"
    );
    assert_eq!(
        sizes[1],
        PageSize {
            width: 595.0,
            height: 842.0
        }
    );
    // A removed page leaves nothing behind in the file.
    assert!(!all_stream_text(&output.bytes()).contains("Page 2 of"));
}

#[test]
fn rearrange_rejects_bad_selections() {
    let input = pdf_with_pages(2, None);
    let cases = [
        vec![],
        vec![PageEdit {
            index: 2,
            rotation: 0,
        }],
        vec![PageEdit {
            index: 0,
            rotation: 45,
        }],
        vec![
            PageEdit {
                index: 1,
                rotation: 0,
            },
            PageEdit {
                index: 1,
                rotation: 0,
            },
        ],
    ];
    for (case, edits) in cases.into_iter().enumerate() {
        let (result, _output) = run_tool(&format!("bad-{case}"), &[&input], |fds, out| {
            rearrange(fds[0], out, edits)
        });
        assert!(
            matches!(
                result,
                Err(PdfError::InvalidInput { .. } | PdfError::PageOutOfRange { .. })
            ),
            "case {case}"
        );
    }
}

#[test]
fn merge_keeps_every_page_in_order() {
    let first = pdf_with_pages(3, None);
    let second = with_inherited_attributes(&pdf_with_pages(2, None));
    let (result, output) = run_tool("merge", &[&first, &second], |fds, out| {
        merge(fds, out, Recorder::new(None))
    });
    result.unwrap();
    let document = open("merge-check.pdf", &output.bytes(), None).unwrap();
    assert_eq!(document.page_count(), 5);
    assert_eq!(pages_with(&document, "Page 1 of"), vec![0, 3]);
    assert_eq!(pages_with(&document, "Page 3 of"), vec![2]);
    assert_eq!(
        document.page_sizes().unwrap(),
        vec![
            PageSize {
                width: 595.0,
                height: 842.0
            };
            5
        ]
    );
}

#[test]
fn merge_needs_two_files_and_refuses_locked_ones() {
    let plain = pdf_with_pages(1, None);
    let (one, _a) = run_tool("merge-one", &[&plain], |fds, out| {
        merge(fds, out, Recorder::new(None))
    });
    assert!(matches!(one, Err(PdfError::InvalidInput { .. })));
    let locked = pdf_with_pages(1, Some(PASSWORD));
    let (with_locked, _b) = run_tool("merge-locked", &[&plain, &locked], |fds, out| {
        merge(fds, out, Recorder::new(None))
    });
    assert!(matches!(with_locked, Err(PdfError::PasswordRequired)));
}

#[test]
fn encrypt_then_decrypt_round_trips() {
    let input = pdf_with_pages(2, None);
    let (result, locked) = run_tool("encrypt", &[&input], |fds, out| {
        encrypt(fds[0], out, PASSWORD.into())
    });
    result.unwrap();
    let locked = locked.bytes();
    let encrypt_dict = lopdf::Document::load_mem_with_options(
        &locked,
        lopdf::LoadOptions::with_password(PASSWORD),
    )
    .map(|doc| doc.was_encrypted())
    .unwrap();
    assert!(encrypt_dict);
    assert!(
        String::from_utf8_lossy(&locked).contains("/V 5"),
        "AES-256 (V 5) encryption"
    );
    assert!(matches!(
        open("enc-none.pdf", &locked, None),
        Err(PdfError::PasswordRequired)
    ));
    assert_eq!(
        open("enc-right.pdf", &locked, Some(PASSWORD))
            .unwrap()
            .page_count(),
        2
    );

    let (wrong, _w) = run_tool("decrypt-wrong", &[&locked], |fds, out| {
        decrypt(fds[0], out, "nope".into())
    });
    assert!(matches!(wrong, Err(PdfError::WrongPassword)));
    let (result, unlocked) = run_tool("decrypt", &[&locked], |fds, out| {
        decrypt(fds[0], out, PASSWORD.into())
    });
    result.unwrap();
    let document = open("dec-check.pdf", &unlocked.bytes(), None).unwrap();
    assert_eq!(pages_with(&document, "Page 2 of"), vec![1]);
}

#[test]
fn decrypt_handles_older_rc4_files_and_refuses_plain_ones() {
    let (result, unlocked) = run_tool(
        "decrypt-rc4",
        &[&pdf_with_pages(1, Some(PASSWORD))],
        |fds, out| decrypt(fds[0], out, PASSWORD.into()),
    );
    result.unwrap();
    assert_eq!(
        open("rc4-check.pdf", &unlocked.bytes(), None)
            .unwrap()
            .page_count(),
        1
    );
    let (plain, _p) = run_tool("decrypt-plain", &[&pdf_with_pages(1, None)], |fds, out| {
        decrypt(fds[0], out, PASSWORD.into())
    });
    assert!(matches!(plain, Err(PdfError::InvalidInput { .. })));
    let (again, _a) = run_tool(
        "encrypt-locked",
        &[&pdf_with_pages(1, Some(PASSWORD))],
        |fds, out| encrypt(fds[0], out, "x".into()),
    );
    assert!(matches!(again, Err(PdfError::PasswordRequired)));
}

fn jpeg(width: u32, height: u32) -> Vec<u8> {
    let image = image::RgbImage::from_fn(width, height, |x, y| {
        image::Rgb([(x % 256) as u8, (y % 256) as u8, 128])
    });
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 90)
        .encode_image(&image)
        .unwrap();
    bytes
}

/// Inserts an EXIF block after the JPEG start marker that says "rotate 90 degrees clockwise to view".
fn with_exif_rotation(jpeg: &[u8]) -> Vec<u8> {
    let mut tiff = vec![0x49, 0x49, 0x2A, 0x00, 0x08, 0x00, 0x00, 0x00, 0x01, 0x00];
    tiff.extend([
        0x12, 0x01, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00, 0x06, 0x00, 0x00, 0x00,
    ]);
    tiff.extend([0x00, 0x00, 0x00, 0x00]);
    let mut payload = b"Exif\0\0".to_vec();
    payload.extend(tiff);
    let length = (payload.len() + 2) as u16;
    let mut out = jpeg[..2].to_vec();
    out.extend([0xFF, 0xE1]);
    out.extend(length.to_be_bytes());
    out.extend(payload);
    out.extend(&jpeg[2..]);
    out
}

fn png_with_transparency() -> Vec<u8> {
    let image = image::RgbaImage::from_fn(100, 50, |x, _| {
        image::Rgba([0, 0, 255, if x < 50 { 0 } else { 255 }])
    });
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgba8(image)
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .unwrap();
    bytes
}

#[test]
fn images_become_one_page_each() {
    let photo = jpeg(300, 200);
    let rotated = with_exif_rotation(&jpeg(300, 200));
    let png = png_with_transparency();
    let (result, output) = run_tool("images", &[&photo, &rotated, &png], |fds, out| {
        images_to_pdf(fds, out, Recorder::new(None))
    });
    result.unwrap();
    let document = open("images-check.pdf", &output.bytes(), None).unwrap();
    let sizes = document.page_sizes().unwrap();
    assert_eq!(
        sizes[0],
        PageSize {
            width: 842.0,
            height: 842.0 * 200.0 / 300.0
        }
    );
    assert_eq!(
        sizes[1],
        PageSize {
            width: 842.0 * 200.0 / 300.0,
            height: 842.0
        },
        "EXIF rotation stands the photo upright"
    );
    assert_eq!(
        sizes[2],
        PageSize {
            width: 842.0,
            height: 421.0
        }
    );
    // The plain JPEG is embedded byte for byte, without re-encoding.
    let doc = lopdf::Document::load_mem(&output.bytes()).unwrap();
    assert!(
        doc.objects
            .values()
            .filter_map(|o| o.as_stream().ok())
            .any(|s| s.content == photo)
    );
    // Transparent PNG pixels land on white paper.
    let page = document.render_page(2, 200).unwrap();
    assert_eq!(&page.pixels[..4], &[255, 255, 255, 255]);
}

#[test]
fn images_to_pdf_rejects_non_images() {
    let (result, _output) = run_tool("not-image", &[b"plain text"], |fds, out| {
        images_to_pdf(fds, out, Recorder::new(None))
    });
    assert!(matches!(result, Err(PdfError::InvalidInput { .. })));
}

#[test]
fn exports_pages_as_images() {
    let document = open("export.pdf", &pdf_with_pages(1, None), None).unwrap();
    for format in [ExportFormat::Jpeg, ExportFormat::Png] {
        let bytes = document.export_page(0, 144, format).unwrap();
        let image = image::load_from_memory(&bytes).unwrap();
        assert_eq!(
            (image.width(), image.height()),
            (1190, 1684),
            "{format:?} at 144 dpi is twice the point size"
        );
    }
}

#[test]
fn parses_page_ranges() {
    assert_eq!(
        parse_page_ranges("1-3, 5,8 - 10".into(), 10).unwrap(),
        vec![vec![0, 1, 2], vec![4], vec![7, 8, 9]]
    );
    assert_eq!(
        parse_page_ranges("3-1".into(), 3).unwrap(),
        vec![vec![2, 1, 0]]
    );
    assert_eq!(parse_page_ranges(" 2 ,".into(), 3).unwrap(), vec![vec![1]]);
    for bad in ["", " , ", "0", "4", "1-4", "a", "1-", "2-x"] {
        assert!(
            matches!(
                parse_page_ranges(bad.into(), 3),
                Err(PdfError::InvalidInput { .. })
            ),
            "{bad:?}"
        );
    }
}

#[test]
fn parallel_work_keeps_order_and_reports_every_step() {
    let recorder = Recorder::new(None);
    let squares =
        crate::parallel_map((0..100u64).collect(), 100, recorder.as_ref(), |n| n * n).unwrap();
    assert_eq!(squares, (0..100u64).map(|n| n * n).collect::<Vec<_>>());
    let calls = recorder.calls.lock().unwrap();
    assert_eq!(
        calls.last(),
        Some(&(100, 100)),
        "the final count is always reported"
    );
    assert!(
        calls.windows(2).all(|pair| pair[0].0 < pair[1].0),
        "progress only moves forward"
    );
}

fn png(image: image::DynamicImage) -> Vec<u8> {
    let mut bytes = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .unwrap();
    bytes
}

#[test]
fn opaque_pngs_are_embedded_without_decoding() {
    let rgb = png(image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(
        120,
        80,
        |x, _| {
            if x < 60 {
                image::Rgb([200, 30, 30])
            } else {
                image::Rgb([30, 30, 200])
            }
        },
    )));
    let gray = png(image::DynamicImage::ImageLuma8(
        image::GrayImage::from_pixel(50, 100, image::Luma([90])),
    ));
    let (result, output) = run_tool("png-as-is", &[&rgb, &gray], |fds, out| {
        images_to_pdf(fds, out, Recorder::new(None))
    });
    result.unwrap();
    let doc = lopdf::Document::load_mem(&output.bytes()).unwrap();
    let predicted = doc
        .objects
        .values()
        .filter_map(|o| o.as_stream().ok())
        .filter(|s| s.dict.get(b"DecodeParms").is_ok())
        .count();
    assert_eq!(predicted, 2, "both PNGs keep their own compressed data");
    let document = open("png-as-is-check.pdf", &output.bytes(), None).unwrap();
    let page = document.render_page(0, 120).unwrap();
    let pixel = |x: usize, y: usize| page.pixels[(y * page.width as usize + x) * 4..][..3].to_vec();
    assert_eq!(pixel(10, 40), vec![200, 30, 30]);
    assert_eq!(pixel(110, 40), vec![30, 30, 200]);
    let page = document.render_page(1, 50).unwrap();
    assert_eq!(&page.pixels[..3], &[90, 90, 90]);
}

/// The photo PDF with its image given an ICC-profiled color space of `components` channels.
fn pdf_with_icc_photo(components: i64) -> Vec<u8> {
    let (input, _) = pdf_with_photo();
    let mut doc = lopdf::Document::load_mem(&input).unwrap();
    // A placeholder profile: the compressor reads only /N.
    let profile = doc.add_object(Stream::new(dictionary! { "N" => components }, vec![0; 16]));
    let image_id = *doc
        .objects
        .iter()
        .find(|(_, object)| {
            object.as_stream().is_ok_and(|s| {
                s.dict
                    .get(b"Subtype")
                    .is_ok_and(|v| v.as_name().is_ok_and(|n| n == b"Image"))
            })
        })
        .unwrap()
        .0;
    let image = doc
        .get_object_mut(image_id)
        .unwrap()
        .as_stream_mut()
        .unwrap();
    image
        .dict
        .set("ColorSpace", vec![Object::from("ICCBased"), profile.into()]);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

#[test]
fn compresses_icc_profiled_rgb_images_and_keeps_their_profile() {
    let input = pdf_with_icc_photo(3);
    let (result, output) = run_compress(
        "icc-rgb",
        &input,
        CompressLevel::Medium,
        Recorder::new(None),
    );
    let result = result.unwrap();
    assert!(
        result.compressed_bytes * 4 < result.original_bytes,
        "{result:?}"
    );
    let image = only_image(&output.bytes());
    assert_eq!(image.dict.get(b"Width").unwrap().as_i64().unwrap(), 2000);
    let color_space = image.dict.get(b"ColorSpace").unwrap().as_array().unwrap();
    assert_eq!(color_space[0].as_name().unwrap(), b"ICCBased");
}

#[test]
fn leaves_icc_profiled_cmyk_images_alone() {
    let input = pdf_with_icc_photo(4);
    let (_, jpeg) = pdf_with_photo();
    let (result, output) = run_compress(
        "icc-cmyk",
        &input,
        CompressLevel::Medium,
        Recorder::new(None),
    );
    result.unwrap();
    assert_eq!(only_image(&output.bytes()).content, jpeg);
}

/// Corners from (x, y) pairs, clockwise from the top left.
fn corners(points: [(f32, f32); 4]) -> Corners {
    let [top_left, top_right, bottom_right, bottom_left] = points.map(|(x, y)| Corner { x, y });
    Corners {
        top_left,
        top_right,
        bottom_right,
        bottom_left,
    }
}

const WHOLE_PHOTO: [(f32, f32); 4] = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];

/// A 1200x1600 photo of a sheet with its corners at `sheet`, as fractions of the photo.
/// `paper` and `desk` give the color at a pixel.
fn photo_of_sheet(
    sheet: [(f32, f32); 4],
    paper: impl Fn(u32, u32) -> [u8; 3],
    desk: impl Fn(u32, u32) -> [u8; 3],
) -> image::RgbImage {
    let quad = sheet.map(|(x, y)| (x * 1200.0, y * 1600.0));
    image::RgbImage::from_fn(1200, 1600, |x, y| {
        let inside = (0..4).all(|side| {
            let ((ax, ay), (bx, by)) = (quad[side], quad[(side + 1) % 4]);
            (bx - ax) * (y as f32 + 0.5 - ay) - (by - ay) * (x as f32 + 0.5 - ax) >= 0.0
        });
        image::Rgb(if inside { paper(x, y) } else { desk(x, y) })
    })
}

fn open_photo(name: &str, image: image::RgbImage) -> ScanPhoto {
    let file = TempFile::new(name, &png(image.into()));
    ScanPhoto::open(file.fd()).unwrap()
}

/// The color at a point of a rendered page, given as fractions of its width and height.
fn color_at(page: &RenderedPage, x: f32, y: f32) -> [u8; 3] {
    let column = (x * page.width as f32) as usize;
    let row = (y * page.height as f32) as usize;
    let start = (row * page.width as usize + column) * 4;
    page.pixels[start..start + 3].try_into().unwrap()
}

#[test]
fn finds_the_sheet_in_a_photo() {
    let sheet = [(0.15, 0.12), (0.83, 0.16), (0.9, 0.88), (0.1, 0.85)];
    // Lines of "text", a bordered box inside the sheet, and a desk only a little darker than the paper.
    let paper = |x: u32, y: u32| {
        let text = y % 40 < 8 && x % 50 < 36 && (300..900).contains(&x);
        let border = (600..1000).contains(&y) && (x.abs_diff(300) < 3 || x.abs_diff(900) < 3);
        if text || border { [30; 3] } else { [235; 3] }
    };
    for desk in [[70, 60, 50], [215, 212, 208]] {
        let photo = open_photo("sheet.png", photo_of_sheet(sheet, paper, |_, _| desk));
        let found = photo.find_page().expect("the sheet stands out");
        let found = [
            found.top_left,
            found.top_right,
            found.bottom_right,
            found.bottom_left,
        ];
        for (corner, (x, y)) in found.iter().zip(sheet) {
            assert!(
                (corner.x - x).abs() < 0.006 && (corner.y - y).abs() < 0.006,
                "{corner:?} is not at {x}, {y} on {desk:?}"
            );
        }
    }
}

#[test]
fn finds_no_sheet_where_there_is_none() {
    let plain = image::RgbImage::from_pixel(1200, 1600, image::Rgb([200; 3]));
    assert_eq!(open_photo("plain.png", plain).find_page(), None);
    // A form that fills the photo: ruled lines, with the same paper on both sides.
    let form = image::RgbImage::from_fn(1200, 1600, |x, y| {
        image::Rgb([if x % 300 < 4 || y % 200 < 4 { 20 } else { 250 }; 3])
    });
    assert_eq!(open_photo("form.png", form).find_page(), None);
}

#[test]
fn scan_cuts_out_and_turns_the_page() {
    let sheet = [(0.2, 0.1), (0.8, 0.2), (0.9, 0.9), (0.1, 0.8)];
    // The sheet's halves, left and right of the line through the middles of its short sides.
    let paper = |x: u32, _| if x < 600 { [200, 0, 0] } else { [0, 0, 200] };
    let photo = open_photo(
        "halves.png",
        photo_of_sheet(sheet, paper, |_, _| [0, 255, 0]),
    );
    let render = |rotation| {
        photo
            .render(corners(sheet), rotation, ScanLook::Original, false, 400)
            .unwrap()
    };
    let upright = render(0);
    assert!(upright.height > upright.width && upright.height <= 400);
    for (x, y) in [(0.02, 0.02), (0.98, 0.02), (0.98, 0.98), (0.02, 0.98)] {
        let [r, g, b] = color_at(&upright, x, y);
        assert!(g < 20 && (r > 180) == (x < 0.5) && (b > 180) == (x > 0.5));
    }
    // Turned clockwise, the left half ends up on top; turned the other way, at the bottom.
    let clockwise = render(90);
    assert_eq!(
        (clockwise.width, clockwise.height),
        (upright.height, upright.width)
    );
    assert!(color_at(&clockwise, 0.5, 0.1)[0] > 180);
    assert!(color_at(&render(-90), 0.5, 0.9)[0] > 180);
    assert!(color_at(&render(180), 0.9, 0.5)[0] > 180);
}

#[test]
fn scan_undoes_the_camera_angle() {
    // Photographs an A4 sheet with a camera tilted around both axes. Focal length 0.75 of the
    // long side, like a phone's main camera.
    for (tilt, turn) in [(0.0f32, 0.0f32), (0.5, 0.0), (0.35, 0.3), (-0.4, 0.6)] {
        let sheet = [
            (-105.0, -148.5),
            (105.0, -148.5),
            (105.0, 148.5),
            (-105.0, 148.5),
        ]
        .map(|(x, y): (f32, f32)| {
            let (x, z) = (x * turn.cos(), x * turn.sin());
            let (y, z) = (
                y * tilt.cos() - z * tilt.sin(),
                y * tilt.sin() + z * tilt.cos(),
            );
            let depth = z + 450.0;
            (
                0.5 + 1200.0 * x / depth / 1200.0,
                0.5 + 1200.0 * y / depth / 1600.0,
            )
        });
        let photo = open_photo(
            "tilted.png",
            photo_of_sheet(sheet, |_, _| [250; 3], |_, _| [40; 3]),
        );
        let page = photo
            .render(corners(sheet), 0, ScanLook::Original, false, 1000)
            .unwrap();
        let ratio = page.height as f32 / page.width as f32;
        assert!(
            (ratio - 297.0 / 210.0).abs() < 0.02,
            "ratio {ratio} at tilt {tilt}, turn {turn}"
        );
    }
}

#[test]
fn scan_flattens_bent_paper() {
    // Held in a hand: the left and right sides swing 50 pixels to the right halfway down, and so
    // does a line printed down the middle. A thumb covers part of the left side.
    let swing = |y: u32| 50.0 * (std::f32::consts::PI * (y as f32 - 200.0) / 1200.0).sin();
    let image = image::RgbImage::from_fn(1200, 1600, |x, y| {
        let flat = x as f32 - swing(y);
        let on_page = (200..1400).contains(&y) && (200.0..1000.0).contains(&flat);
        let thumb = (x as f32 - 180.0).hypot(y as f32 - 900.0) < 100.0;
        image::Rgb(match () {
            () if thumb => [190, 130, 110],
            () if !on_page => [60, 50, 40],
            () if (flat - 600.0).abs() < 8.0 => [20; 3],
            () => [235; 3],
        })
    });
    let photo = open_photo("bent.png", image);
    let found = photo.find_page().expect("the sheet stands out");
    let sheet = [
        (200.0, 200.0),
        (1000.0, 200.0),
        (1000.0, 1400.0),
        (200.0, 1400.0),
    ];
    let found_corners = [
        found.top_left,
        found.top_right,
        found.bottom_right,
        found.bottom_left,
    ];
    for (corner, (x, y)) in found_corners.iter().zip(sheet) {
        assert!(
            (corner.x - x / 1200.0).abs() < 0.015 && (corner.y - y / 1600.0).abs() < 0.015,
            "{corner:?} is not at {x}, {y}"
        );
    }
    let page = photo
        .render(found, 0, ScanLook::Original, false, 1200)
        .unwrap();
    for y in [0.1, 0.3, 0.5, 0.7, 0.9] {
        assert!(color_at(&page, 0.5, y)[0] < 100, "the line is bent at {y}");
        assert!(color_at(&page, 0.985, y)[0] > 200, "the desk shows at {y}");
    }
    assert!(color_at(&page, 0.015, 0.3)[0] > 200);
}

#[test]
fn scan_does_not_bend_pages_towards_their_text() {
    // Paper on a desk of the same color: only its text shows, close to the corners the user set.
    let sheet = [(0.1, 0.1), (0.9, 0.1), (0.9, 0.9), (0.1, 0.9)];
    let text = |x: u32, y: u32| {
        let ink = y % 40 < 20 && x % 24 < 12 && (192..1000).contains(&x);
        if ink { [30; 3] } else { [235; 3] }
    };
    let photo = open_photo("pale.png", photo_of_sheet(sheet, text, |_, _| [235; 3]));
    let page = photo
        .render(corners(sheet), 0, ScanLook::Original, false, 1600)
        .unwrap();
    // The margin is 72 of the sheet's 960 pixels wide.
    for row in 0..page.height {
        let y = (row as f32 + 0.5) / page.height as f32;
        assert!(
            color_at(&page, 0.06, y)[0] > 200,
            "the margin is gone at {y}"
        );
    }
}

#[test]
fn scan_does_not_bend_pages_towards_their_header() {
    // The photo shows nothing but the page, so its header is the only edge near the top.
    let image = image::RgbImage::from_fn(1200, 1600, |_, y| {
        image::Rgb(if y < 100 { [60, 90, 160] } else { [235; 3] })
    });
    let page = open_photo("header.png", image)
        .render(corners(WHOLE_PHOTO), 0, ScanLook::Original, false, 1600)
        .unwrap();
    for x in [0.02, 0.25, 0.5, 0.75, 0.98] {
        assert_eq!(color_at(&page, x, 0.03), [60, 90, 160]);
        assert_eq!(color_at(&page, x, 0.09), [235; 3], "the header sags at {x}");
    }
}

/// A 600x800 page with lines of text and a thumb on each long side, of the given skin color.
/// Coordinates are twice that size. The left thumb has a nail as pale as paper. `light` is the color of the lamp.
fn page_with_thumbs(skin: [f32; 3], light: [f32; 3]) -> image::RgbImage {
    image::RgbImage::from_fn(600, 800, |x, y| {
        let (x, y) = (2 * x, 2 * y);
        let (fx, fy) = (x as f32, y as f32);
        // How far a point is from the line down the middle of a thumb that ends at `tip`.
        let left = (fx - fx.min(60.0)).hypot(fy - 700.0);
        let right = (fx - fx.max(1150.0)).hypot(fy - 1100.0);
        let nail = (fx - 70.0).hypot(fy - 700.0) < 22.0;
        let text = y % 40 < 10 && x % 30 < 18 && (180..1020).contains(&x);
        let distance = left.min(right);
        let color = if nail {
            [225.0, 205.0, 200.0]
        } else if distance < 60.0 {
            // Round, so darker towards its outline.
            skin.map(|level| level * (1.0 - 0.4 * (distance / 60.0).powi(4)))
        } else if text {
            [35.0; 3]
        } else {
            [228.0, 226.0, 220.0]
        };
        image::Rgb(std::array::from_fn(|i| (color[i] * light[i]) as u8))
    })
}

#[test]
fn scan_paints_paper_over_fingers() {
    let skins = [
        [236.0, 200.0, 180.0],
        [190.0, 138.0, 105.0],
        [141.0, 95.0, 68.0],
        [62.0, 44.0, 35.0],
    ];
    for skin in skins {
        for light in [[1.0, 1.0, 1.0], [0.9, 0.75, 0.5]] {
            let photo = open_photo("thumbs.png", page_with_thumbs(skin, light));
            let render = |look, without_fingers| {
                photo
                    .render(corners(WHOLE_PHOTO), 0, look, without_fingers, 1600)
                    .unwrap()
            };
            let before = render(ScanLook::Original, false);
            let after = render(ScanLook::Original, true);
            let paper = color_at(&before, 0.5, 35.0 / 1600.0);
            for (x, y) in [(5, 700), (70, 700), (100, 730), (1195, 1100), (1110, 1100)] {
                let color = color_at(&after, x as f32 / 1200.0, y as f32 / 1600.0);
                assert!(
                    color.iter().zip(paper).all(|(a, b)| a.abs_diff(b) < 12),
                    "{color:?} instead of {paper:?} at {x}, {y} for {skin:?} in {light:?}"
                );
            }
            // Nothing else changes, least of all the text.
            for y in 0..before.height {
                for x in before.width * 4 / 25..before.width * 22 / 25 {
                    let at = ((y * before.width + x) * 4) as usize;
                    assert_eq!(before.pixels[at..at + 4], after.pixels[at..at + 4]);
                }
            }
            let clean = render(ScanLook::BlackWhite, true);
            for y in 600..1200 {
                assert_eq!(color_at(&clean, 0.02, y as f32 / 1600.0), [255; 3]);
            }
        }
    }
}

#[test]
fn scan_keeps_what_is_not_a_finger() {
    type Print = fn(u32, u32) -> Option<[u8; 3]>;
    let prints: [(&str, Print); 7] = [
        ("nothing", |_, _| None),
        ("a header", |_, y| (y < 110).then_some([190, 138, 105])),
        ("a band", |_, y| {
            (60..110).contains(&y).then_some([190, 138, 105])
        }),
        ("a side bar", |x, _| (x < 90).then_some([190, 138, 105])),
        ("a sliver of the desk", |x, y| {
            (x < 12 && y < 1000).then_some([140, 95, 60])
        }),
        ("a red corner", |x, y| {
            (x + y < 260).then_some([200, 25, 30])
        }),
        ("a picture inside", |x, y| {
            ((400..700).contains(&x) && (500..900).contains(&y)).then_some([190, 138, 105])
        }),
    ];
    for (name, print) in prints {
        // On white and on brown paper.
        for paper in [[235; 3], [196, 160, 118]] {
            let image = image::RgbImage::from_fn(600, 800, |x, y| {
                let (x, y) = (2 * x, 2 * y);
                let text = y % 40 < 10 && x % 30 < 18 && (180..1020).contains(&x);
                let plain = if text { [35; 3] } else { paper };
                image::Rgb(print(x, y).unwrap_or(plain))
            });
            let photo = open_photo("prints.png", image);
            let render = |without_fingers| {
                photo
                    .render(
                        corners(WHOLE_PHOTO),
                        0,
                        ScanLook::Original,
                        without_fingers,
                        1600,
                    )
                    .unwrap()
                    .pixels
            };
            assert!(render(false) == render(true), "{name} on {paper:?} changed");
        }
    }
}

#[test]
fn scans_without_fingers_reach_the_pdf() {
    let image = png(page_with_thumbs([190.0, 138.0, 105.0], [1.0; 3]).into());
    for without_fingers in [false, true] {
        let (result, output) = run_tool("thumbs", &[&image], |fds, out| {
            let page = ScanPage {
                photo_fd: fds[0],
                corners: corners(WHOLE_PHOTO),
                rotation: 0,
            };
            scan_to_pdf(
                vec![page],
                ScanLook::Color,
                without_fingers,
                out,
                Recorder::new(None),
            )
        });
        result.unwrap();
        let document = open("thumbs-check.pdf", &output.bytes(), None).unwrap();
        let page = document.render_page(0, 600).unwrap();
        let [_, _, blue] = color_at(&page, 0.02, 700.0 / 1600.0);
        assert_eq!(blue > 245, without_fingers);
    }
}

#[test]
fn scan_looks_remove_shadows() {
    // Yellowish paper whose right half lies in shadow, with a faint and a dark line across.
    let image = image::RgbImage::from_fn(1200, 1600, |x, y| {
        let paper = [230.0, 220.0, 190.0];
        let light = if x < 600 { 1.0 } else { 0.5 };
        let ink = match y {
            400..404 => 0.8,
            800..810 => 0.15,
            _ => 1.0,
        };
        image::Rgb(paper.map(|level: f32| (level * light * ink) as u8))
    });
    let photo = open_photo("shadow.png", image);
    let render = |look| {
        photo
            .render(corners(WHOLE_PHOTO), 0, look, false, 1600)
            .unwrap()
    };
    for look in [ScanLook::Color, ScanLook::Gray, ScanLook::BlackWhite] {
        let page = render(look);
        for x in [0.1, 0.9] {
            assert!(
                color_at(&page, x, 0.1).iter().all(|&level| level > 250),
                "paper is white in {look:?} at {x}"
            );
            let dark = color_at(&page, x, 805.0 / 1600.0);
            assert!(dark.iter().all(|&level| level < 40), "{dark:?} in {look:?}");
        }
    }
    let page = render(ScanLook::BlackWhite);
    assert!(page.pixels.chunks(4).all(|p| p[0] == 0 || p[0] == 255));
    assert_eq!(
        color_at(&page, 0.9, 402.0 / 1600.0),
        [0; 3],
        "faint lines survive, even in shadow"
    );
    assert_eq!(
        color_at(&render(ScanLook::Original), 0.1, 0.1),
        [230, 220, 190]
    );
}

#[test]
fn scans_become_one_page_each() {
    let photo = jpeg(300, 200);
    let rotated = with_exif_rotation(&photo);
    for look in [
        ScanLook::Color,
        ScanLook::Gray,
        ScanLook::BlackWhite,
        ScanLook::Original,
    ] {
        let recorder = Recorder::new(None);
        let (result, output) = run_tool("scan", &[&photo, &rotated, &photo], |fds, out| {
            let pages = fds
                .into_iter()
                .zip([0, 0, 90])
                .map(|(photo_fd, rotation)| ScanPage {
                    photo_fd,
                    corners: corners(WHOLE_PHOTO),
                    rotation,
                });
            scan_to_pdf(pages.collect(), look, false, out, recorder)
        });
        result.unwrap();
        let document = open("scan-check.pdf", &output.bytes(), None).unwrap();
        let wide: Vec<bool> = document
            .page_sizes()
            .unwrap()
            .iter()
            .map(|size| size.width > size.height)
            .collect();
        assert_eq!(wide, [true, false, false], "{look:?}");
        document.render_page(0, 200).unwrap();
        let bits: Vec<i64> = lopdf::Document::load_mem(&output.bytes())
            .unwrap()
            .objects
            .values()
            .filter_map(|o| {
                o.as_stream()
                    .ok()?
                    .dict
                    .get(b"BitsPerComponent")
                    .ok()?
                    .as_i64()
                    .ok()
            })
            .collect();
        let expected = if look == ScanLook::BlackWhite { 1 } else { 8 };
        assert_eq!(bits, [expected; 3], "{look:?}");
    }
}

#[test]
fn black_and_white_scans_show_what_the_preview_shows() {
    // Ink only in the top left quarter, at a width that does not fill whole bytes.
    let image = image::RgbImage::from_fn(501, 701, |x, y| {
        let ink = x < 250 && y < 350 && x % 20 < 10;
        image::Rgb([if ink { 20 } else { 240 }; 3])
    });
    let bytes = png(image.into());
    let (result, output) = run_tool("bw", &[&bytes], |fds, out| {
        let page = ScanPage {
            photo_fd: fds[0],
            corners: corners(WHOLE_PHOTO),
            rotation: 0,
        };
        scan_to_pdf(
            vec![page],
            ScanLook::BlackWhite,
            false,
            out,
            Recorder::new(None),
        )
    });
    result.unwrap();
    let document = open("bw-check.pdf", &output.bytes(), None).unwrap();
    let page = document.render_page(0, 501).unwrap();
    let ink_in = |left: f32, top: f32| {
        (0..50).any(|step| color_at(&page, left + step as f32 / 120.0, top)[0] < 60)
    };
    assert!(ink_in(0.02, 0.25));
    assert!(!ink_in(0.55, 0.25) && !ink_in(0.02, 0.75) && !ink_in(0.55, 0.75));
}

#[test]
fn scan_rejects_bad_corners_and_files() {
    let crossed = corners([(0.1, 0.1), (0.9, 0.9), (0.9, 0.1), (0.1, 0.9)]);
    let flat = corners([(0.1, 0.5), (0.9, 0.5), (0.9, 0.5), (0.1, 0.5)]);
    assert!(corners_make_a_page(corners(WHOLE_PHOTO)));
    assert!(!corners_make_a_page(crossed));
    assert!(!corners_make_a_page(flat));
    let whole = corners(WHOLE_PHOTO);
    let photo = jpeg(300, 200);
    for (bytes, corners, rotation) in [
        (photo.as_slice(), crossed, 0),
        (&photo, flat, 0),
        (&photo, whole, 45),
        (b"plain text", whole, 0),
    ] {
        let (result, _output) = run_tool("scan-bad", &[bytes], |fds, out| {
            let page = ScanPage {
                photo_fd: fds[0],
                corners,
                rotation,
            };
            scan_to_pdf(vec![page], ScanLook::Color, false, out, Recorder::new(None))
        });
        assert!(matches!(result, Err(PdfError::InvalidInput { .. })));
    }
    let (result, _output) = run_tool("scan-none", &[], |_, out| {
        scan_to_pdf(Vec::new(), ScanLook::Color, false, out, Recorder::new(None))
    });
    assert!(matches!(result, Err(PdfError::InvalidInput { .. })));
}

#[test]
fn cancel_stops_a_scan() {
    let photo = jpeg(300, 200);
    let (result, _output) = run_tool("scan-cancel", &[&photo], |fds, out| {
        let page = ScanPage {
            photo_fd: fds[0],
            corners: corners(WHOLE_PHOTO),
            rotation: 0,
        };
        scan_to_pdf(
            vec![page],
            ScanLook::Color,
            false,
            out,
            Recorder::new(Some(0)),
        )
    });
    assert!(matches!(result, Err(PdfError::Cancelled)));
}
