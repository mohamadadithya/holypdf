//! Times each tool on large inputs, one tool per process so peak memory is per tool.
//!
//!   cargo run --release --example bench -- gen <dir>
//!   cargo run --release --example bench -- run <tool> <dir> <path to libpdfium>
//!
//! Tools: open, render, search, compress-low, compress-medium, compress-high, merge, reorder,
//! split, encrypt, decrypt, images-jpeg, images-png, export, export-render, scan-open, scan-color, scan-bw.
use holypdf_core::*;
use lopdf::content::{Content, Operation};
use lopdf::{Object, Stream, dictionary};
use std::fs::File;
use std::os::fd::IntoRawFd;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

const PHOTO_PAGES: u32 = 30;
const TEXT_PAGES: u32 = 300;
const PASSWORD: &str = "bench";

struct Silent;
impl Progress for Silent {
    fn on_progress(&self, _done: u32, _total: u32) {}
    fn is_cancelled(&self) -> bool {
        false
    }
}

/// A 3000x2000 photo-like picture that differs per `seed`, so a PDF of them holds no duplicates.
fn photo(seed: u32) -> image::RgbImage {
    let (width, height) = (3000u32, 2000u32);
    image::RgbImage::from_fn(width, height, |x, y| {
        let noise =
            ((x.wrapping_mul(7919) ^ y.wrapping_mul(104729) ^ seed.wrapping_mul(31)) % 23) as u8;
        image::Rgb([
            (x * 255 / width) as u8 ^ noise,
            (y * 255 / height) as u8,
            (seed * 40) as u8 ^ noise,
        ])
    })
}

fn jpeg(image: &image::RgbImage) -> Vec<u8> {
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 92)
        .encode_image(image)
        .unwrap();
    bytes
}

fn save_pdf(pages: Vec<(Vec<Operation>, Option<Vec<u8>>)>, path: &Path) {
    let mut doc = lopdf::Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(
        dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" },
    );
    let kids: Vec<Object> = pages
        .into_iter()
        .map(|(operations, photo)| {
            let mut xobjects = lopdf::Dictionary::new();
            if let Some(bytes) = photo {
                let image = doc.add_object(Stream::new(
                    dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => 3000, "Height" => 2000,
                        "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8, "Filter" => "DCTDecode" },
                    bytes,
                ));
                xobjects.set("Im1", image);
            }
            let content = doc.add_object(Stream::new(dictionary! {}, Content { operations }.encode().unwrap()));
            doc.add_object(dictionary! {
                "Type" => "Page", "Parent" => pages_id, "Contents" => content,
                "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
                "Resources" => dictionary! { "Font" => dictionary! { "F1" => font_id }, "XObject" => xobjects },
            })
            .into()
        })
        .collect();
    let count = kids.len() as i64;
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    doc.save(path).unwrap();
}

fn text(line: String, y: i64) -> Vec<Operation> {
    vec![
        Operation::new("BT", vec![]),
        Operation::new("Tf", vec!["F1".into(), 14.into()]),
        Operation::new("Td", vec![50.into(), y.into()]),
        Operation::new("Tj", vec![Object::string_literal(line)]),
        Operation::new("ET", vec![]),
    ]
}

fn generate(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    let photos: Vec<Vec<u8>> = (0..PHOTO_PAGES).map(|seed| jpeg(&photo(seed))).collect();
    for (index, bytes) in photos.iter().enumerate() {
        std::fs::write(dir.join(format!("photo-{index:02}.jpg")), bytes).unwrap();
    }
    for index in 0..10 {
        photo(index)
            .save(dir.join(format!("photo-{index:02}.png")))
            .unwrap();
    }
    let photo_pages = photos
        .into_iter()
        .enumerate()
        .map(|(index, bytes)| {
            let mut operations = vec![
                Operation::new("q", vec![]),
                Operation::new(
                    "cm",
                    vec![
                        595.into(),
                        0.into(),
                        0.into(),
                        397.into(),
                        0.into(),
                        300.into(),
                    ],
                ),
                Operation::new("Do", vec!["Im1".into()]),
                Operation::new("Q", vec![]),
            ];
            operations.extend(text(format!("Photo {}", index + 1), 200));
            (operations, Some(bytes))
        })
        .collect();
    save_pdf(photo_pages, &dir.join("photos.pdf"));
    let text_pages = (1..=TEXT_PAGES)
        .map(|page| {
            let operations = (0..45)
                .flat_map(|line| {
                    text(
                        format!(
                            "Page {page} line {line}: the quick brown fox jumps over the lazy dog"
                        ),
                        800 - line * 17,
                    )
                })
                .collect();
            (operations, None)
        })
        .collect();
    save_pdf(text_pages, &dir.join("text.pdf"));
    encrypt(
        read(&dir.join("photos.pdf")),
        write(&dir.join("photos-locked.pdf")),
        PASSWORD.into(),
    )
    .unwrap();
}

fn read(path: &Path) -> i32 {
    File::open(path).unwrap().into_raw_fd()
}

fn write(path: &Path) -> i32 {
    File::create(path).unwrap().into_raw_fd()
}

/// Peak resident memory of this process in MiB, where the OS reports it.
fn peak_memory_mib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("VmHWM:"))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib / 1024)
}

fn run(tool: &str, dir: &Path) {
    let photos = dir.join("photos.pdf");
    let texts = dir.join("text.pdf");
    let out = dir.join(format!("out-{tool}"));
    let progress = || Arc::new(Silent) as Arc<dyn Progress>;
    let compress_with = |level| compress(read(&photos), write(&out), level, progress()).map(|_| ());
    let jpegs = || {
        (0..PHOTO_PAGES)
            .map(|i| read(&dir.join(format!("photo-{i:02}.jpg"))))
            .collect()
    };
    let corner = |x, y| Corner { x, y };
    let scans = || {
        (0..10)
            .map(|i| ScanPage {
                photo_fd: read(&dir.join(format!("photo-{i:02}.jpg"))),
                corners: Corners {
                    top_left: corner(0.1, 0.05),
                    top_right: corner(0.95, 0.1),
                    bottom_right: corner(0.9, 0.95),
                    bottom_left: corner(0.05, 0.9),
                },
                rotation: 0,
            })
            .collect()
    };
    let started = Instant::now();
    let result = match tool {
        "open" => Document::open(read(&photos), None)
            .map(|document| assert_eq!(document.page_count(), PHOTO_PAGES)),
        "render" => Document::open(read(&photos), None)
            .and_then(|document| document.render_page(0, 1080).map(|_| ())),
        "search" => Document::open(read(&texts), None)
            .and_then(|document| document.search("lazy dog".into()).map(|_| ())),
        "compress-low" => compress_with(CompressLevel::Low),
        "compress-medium" => compress_with(CompressLevel::Medium),
        "compress-high" => compress_with(CompressLevel::High),
        "merge" => merge(vec![read(&photos), read(&texts)], write(&out), progress()),
        "reorder" => rearrange(
            read(&photos),
            write(&out),
            (0..PHOTO_PAGES)
                .rev()
                .map(|index| PageEdit {
                    index,
                    rotation: 90,
                })
                .collect(),
        ),
        "split" => rearrange(
            read(&texts),
            write(&out),
            (0..50)
                .map(|index| PageEdit { index, rotation: 0 })
                .collect(),
        ),
        "encrypt" => encrypt(read(&photos), write(&out), PASSWORD.into()),
        "decrypt" => decrypt(
            read(&dir.join("photos-locked.pdf")),
            write(&out),
            PASSWORD.into(),
        ),
        "images-jpeg" => images_to_pdf(jpegs(), write(&out), progress()),
        "images-png" => images_to_pdf(
            (0..10)
                .map(|i| read(&dir.join(format!("photo-{i:02}.png"))))
                .collect(),
            write(&out),
            progress(),
        ),
        "scan-open" => ScanPhoto::open(read(&dir.join("photo-00.jpg"))).map(|photo| {
            photo.find_page();
        }),
        "scan-color" => scan_to_pdf(scans(), ScanLook::Color, false, write(&out), progress()),
        "scan-bw" => scan_to_pdf(
            scans(),
            ScanLook::BlackWhite,
            false,
            write(&out),
            progress(),
        ),
        "export" => Document::open(read(&photos), None).and_then(|document| {
            (0..10).try_for_each(|index| {
                document
                    .export_page(index, 150, ExportFormat::Jpeg)
                    .map(|_| ())
            })
        }),
        // The rendering part of export alone: 150 dpi on a 595 pt page.
        "export-render" => Document::open(read(&photos), None).and_then(|document| {
            (0..10).try_for_each(|index| document.render_page(index, 1240).map(|_| ()))
        }),
        other => panic!("unknown tool {other}"),
    };
    let elapsed = started.elapsed().as_millis();
    result.unwrap();
    let size = std::fs::metadata(&out)
        .map(|m| format!("{} KiB", m.len() / 1024))
        .unwrap_or_default();
    let memory = peak_memory_mib()
        .map(|mib| format!("{mib} MiB"))
        .unwrap_or("-".into());
    println!("{tool:16} {elapsed:>7} ms   peak {memory:>8}   {size}");
    let _ = std::fs::remove_file(out);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("gen") => generate(Path::new(&args[2])),
        Some("run") => {
            init(args[4].clone()).unwrap();
            run(&args[2], Path::new(&args[3]));
        }
        _ => eprintln!("usage: bench gen <dir> | bench run <tool> <dir> <libpdfium path>"),
    }
}
