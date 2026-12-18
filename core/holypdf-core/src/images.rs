//! Building a PDF from images: one page per image.

use std::fs::File;
use std::io::{Cursor, Read, Write};
use std::sync::Arc;

use flate2::Compression;
use flate2::write::ZlibEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::metadata::Orientation;
use image::{ColorType, DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, Stream};

use crate::edit::replace_page_tree;
use crate::{PdfError, Progress, file_from_fd, parallel_map, save_document};

/// The long side of every page, in points: the height of A4.
const PAGE_LONG_SIDE: f32 = 842.0;
/// Quality for photos that must be re-encoded, such as rotated camera JPEGs.
const JPEG_QUALITY: u8 = 90;

/// Writes a PDF with one page per image, in the order given. Pages take each image's shape,
/// with the long side as tall as A4. JPEG, PNG and WebP are supported.
#[uniffi::export]
pub fn images_to_pdf(
    image_fds: Vec<i32>,
    output_fd: i32,
    progress: Arc<dyn Progress>,
) -> Result<(), PdfError> {
    let inputs = image_fds
        .into_iter()
        .map(file_from_fd)
        .collect::<Result<Vec<_>, _>>()?;
    let output = file_from_fd(output_fd)?;
    if inputs.is_empty() {
        return Err(PdfError::InvalidInput {
            reason: "choose at least one image".into(),
        });
    }
    let total = inputs.len() as u32 + 1;
    let images = parallel_map(
        inputs.into_iter().enumerate().collect(),
        total,
        progress.as_ref(),
        |(index, mut input)| {
            let mut bytes = Vec::new();
            input.read_to_end(&mut bytes)?;
            pdf_image(bytes).ok_or_else(|| PdfError::InvalidInput {
                reason: format!("image {} is not a JPEG, PNG or WebP file", index + 1),
            })
        },
    )?;
    write_image_pdf(images, output, total, progress.as_ref())
}

/// Writes a PDF with one page per image, as the last of `total` steps. An image that failed
/// fails the whole PDF.
pub(crate) fn write_image_pdf(
    images: Vec<Result<PdfImage, PdfError>>,
    output: File,
    total: u32,
    progress: &dyn Progress,
) -> Result<(), PdfError> {
    let mut document = Document::with_version("1.7");
    let catalog_id =
        document.add_object(Dictionary::from_iter([("Type", Object::from("Catalog"))]));
    document.trailer.set("Root", catalog_id);
    let mut kids = Vec::new();
    for image in images {
        kids.push(add_page(&mut document, image?));
    }
    progress.on_progress(total - 1, total);
    replace_page_tree(&mut document, &kids)?;
    document.compress();
    save_document(&mut document, output)?;
    progress.on_progress(total, total);
    Ok(())
}

/// An image ready to embed: its PDF stream and its size in pixels.
pub(crate) struct PdfImage {
    pub stream: Stream,
    pub width: u32,
    pub height: u32,
}

/// Embeds JPEGs as they are when nothing needs changing. Anything else is decoded:
/// turned upright by its EXIF orientation, flattened onto white, and stored losslessly,
/// or as a JPEG again when it was one.
fn pdf_image(bytes: Vec<u8>) -> Option<PdfImage> {
    let reader = ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .ok()?;
    let format = reader.format()?;
    if !matches!(
        format,
        ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP
    ) {
        return None;
    }
    if format == ImageFormat::Png
        && let Some(image) = png_as_is(&bytes)
    {
        return Some(image);
    }
    let mut decoder = reader.into_decoder().ok()?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let color = decoder.color_type();
    if format == ImageFormat::Jpeg
        && orientation == Orientation::NoTransforms
        && matches!(color, ColorType::L8 | ColorType::Rgb8)
    {
        let (width, height) = decoder.dimensions();
        drop(decoder);
        let color_space = if color == ColorType::L8 {
            "DeviceGray"
        } else {
            "DeviceRGB"
        };
        return Some(PdfImage {
            stream: image_stream(width, height, color_space, "DCTDecode", bytes),
            width,
            height,
        });
    }

    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(orientation);
    let rgb = flatten_on_white(&image);
    let (width, height) = rgb.dimensions();
    if format == ImageFormat::Jpeg {
        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg, JPEG_QUALITY)
            .encode_image(&rgb)
            .ok()?;
        return Some(PdfImage {
            stream: image_stream(width, height, "DeviceRGB", "DCTDecode", jpeg),
            width,
            height,
        });
    }
    // Deflated here, on a worker thread, at the default level: document.compress() would use
    // the slowest level, which takes several times longer for a few percent.
    let mut deflated = ZlibEncoder::new(Vec::new(), Compression::default());
    deflated.write_all(rgb.as_raw()).ok()?;
    Some(PdfImage {
        stream: image_stream(
            width,
            height,
            "DeviceRGB",
            "FlateDecode",
            deflated.finish().ok()?,
        ),
        width,
        height,
    })
}

/// Embeds a PNG's compressed pixels without decoding them: PDF reads PNG row filters through
/// `/Predictor 15`. Only for 8-bit gray or RGB, not interlaced, with no transparency (`tRNS`)
/// and no EXIF (`eXIf`, which may turn the image); anything else is decoded instead.
fn png_as_is(bytes: &[u8]) -> Option<PdfImage> {
    let mut rest = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    let mut header = None;
    let mut pixels = Vec::new();
    while rest.len() >= 12 {
        let length = u32::from_be_bytes(rest[..4].try_into().ok()?) as usize;
        let kind = &rest[4..8];
        let data = rest.get(8..8 + length)?;
        match kind {
            b"IHDR" if data.len() == 13 => header = Some(data),
            b"IDAT" => pixels.extend_from_slice(data),
            b"tRNS" | b"eXIf" => return None,
            b"IEND" => break,
            _ => {}
        }
        rest = rest.get(12 + length..)?;
    }
    let header = header?;
    let width = u32::from_be_bytes(header[..4].try_into().ok()?);
    let height = u32::from_be_bytes(header[4..8].try_into().ok()?);
    let (bit_depth, color_type, interlace) = (header[8], header[9], header[12]);
    let (color_space, colors) = match color_type {
        0 => ("DeviceGray", 1),
        2 => ("DeviceRGB", 3),
        _ => return None,
    };
    if bit_depth != 8 || interlace != 0 || width == 0 || height == 0 || pixels.is_empty() {
        return None;
    }
    let mut stream = image_stream(width, height, color_space, "FlateDecode", pixels);
    stream.dict.set(
        "DecodeParms",
        Dictionary::from_iter([
            ("Predictor", Object::from(15)),
            ("Colors", colors.into()),
            ("BitsPerComponent", 8.into()),
            ("Columns", i64::from(width).into()),
        ]),
    );
    Some(PdfImage {
        stream,
        width,
        height,
    })
}

pub(crate) fn flatten_on_white(image: &DynamicImage) -> image::RgbImage {
    let rgba = image.to_rgba8();
    image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let over_white = |channel: u8| {
            ((u16::from(channel) * u16::from(a) + 255 * (255 - u16::from(a))) / 255) as u8
        };
        image::Rgb([over_white(r), over_white(g), over_white(b)])
    })
}

pub(crate) fn image_stream(
    width: u32,
    height: u32,
    color_space: &str,
    filter: &str,
    content: Vec<u8>,
) -> Stream {
    let dict = Dictionary::from_iter([
        ("Type", Object::from("XObject")),
        ("Subtype", "Image".into()),
        ("Width", i64::from(width).into()),
        ("Height", i64::from(height).into()),
        ("ColorSpace", color_space.into()),
        ("BitsPerComponent", 8.into()),
        ("Filter", filter.into()),
    ]);
    // Already compressed; document.compress() must leave it alone.
    let mut stream = Stream::new(dict, content);
    stream.allows_compression = false;
    stream
}

fn add_page(document: &mut Document, image: PdfImage) -> lopdf::ObjectId {
    let scale = PAGE_LONG_SIDE / image.width.max(image.height) as f32;
    let (width, height) = (image.width as f32 * scale, image.height as f32 * scale);
    let image_id = document.add_object(image.stream);
    let content = Content {
        operations: vec![
            Operation::new("q", vec![]),
            Operation::new(
                "cm",
                vec![
                    width.into(),
                    0.into(),
                    0.into(),
                    height.into(),
                    0.into(),
                    0.into(),
                ],
            ),
            Operation::new("Do", vec!["Im0".into()]),
            Operation::new("Q", vec![]),
        ],
    };
    let content_id = document.add_object(Stream::new(
        Dictionary::new(),
        content.encode().unwrap_or_default(),
    ));
    document.add_object(Dictionary::from_iter([
        ("Type", Object::from("Page")),
        (
            "MediaBox",
            vec![0.into(), 0.into(), width.into(), height.into()].into(),
        ),
        ("Contents", content_id.into()),
        (
            "Resources",
            Dictionary::from_iter([(
                "XObject",
                Dictionary::from_iter([("Im0", Object::Reference(image_id))]).into(),
            )])
            .into(),
        ),
    ]))
}
