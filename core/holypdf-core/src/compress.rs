//! Makes PDFs smaller: drops unused objects, packs objects into compressed streams,
//! and, at the lossy levels, re-encodes large images as smaller JPEGs.

use std::io::{BufWriter, Write};
use std::sync::Arc;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, GrayImage, ImageFormat, RgbImage};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

use crate::{PdfError, Progress, file_from_fd};

/// Images above this many pixels are left alone: decoding them could exhaust a phone's memory.
const MAX_IMAGE_PIXELS: u64 = 50_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CompressLevel {
    /// Lossless: only unused objects and stream packing.
    Low,
    /// JPEG quality 70, images at most 2000 pixels on their long side.
    Medium,
    /// JPEG quality 45, images at most 1200 pixels on their long side.
    High,
}

impl CompressLevel {
    /// JPEG quality and longest image side, or `None` when images must stay untouched.
    fn image_settings(self) -> Option<(u8, u32)> {
        match self {
            CompressLevel::Low => None,
            CompressLevel::Medium => Some((70, 2000)),
            CompressLevel::High => Some((45, 1200)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct CompressResult {
    pub original_bytes: u64,
    pub compressed_bytes: u64,
}

/// Compresses the PDF behind `input_fd` into `output_fd`. Takes ownership of both descriptors.
///
/// Password-protected PDFs are refused with `PasswordRequired`: writing them out would drop
/// their protection. On error or cancellation, the output holds partial data and the caller
/// deletes it.
#[uniffi::export]
pub fn compress(
    input_fd: i32,
    output_fd: i32,
    level: CompressLevel,
    progress: Arc<dyn Progress>,
) -> Result<CompressResult, PdfError> {
    let input = file_from_fd(input_fd)?;
    let output = file_from_fd(output_fd)?;
    let original_bytes = input.metadata()?.len();
    let mut document = Document::load_from(input).map_err(|error| match error {
        lopdf::Error::Decryption(_) | lopdf::Error::InvalidPassword => PdfError::PasswordRequired,
        _ => PdfError::InvalidPdf,
    })?;
    if document.is_encrypted() || document.trailer.get(b"Encrypt").is_ok() {
        return Err(PdfError::PasswordRequired);
    }

    document.prune_objects();
    document.delete_zero_length_streams();

    let images = match level.image_settings() {
        Some(_) => image_ids(&document),
        None => Vec::new(),
    };
    // One step per image, plus one for writing the file.
    let total = images.len() as u32 + 1;
    if let Some((quality, max_side)) = level.image_settings() {
        for (done, id) in images.iter().enumerate() {
            if progress.is_cancelled() {
                return Err(PdfError::Cancelled);
            }
            progress.on_progress(done as u32, total);
            if let Some(Object::Stream(stream)) = document.objects.get_mut(id) {
                recompress_image(stream, quality, max_side);
            }
        }
    }
    if progress.is_cancelled() {
        return Err(PdfError::Cancelled);
    }
    progress.on_progress(total - 1, total);

    document.compress();
    let mut writer = BufWriter::new(output);
    document
        .save_modern(&mut writer)
        .map_err(|error| PdfError::Io {
            reason: error.to_string(),
        })?;
    writer.flush()?;
    let output = writer.into_inner().map_err(|error| error.into_error())?;
    let compressed_bytes = output.metadata()?.len();
    progress.on_progress(total, total);
    Ok(CompressResult {
        original_bytes,
        compressed_bytes,
    })
}

fn image_ids(document: &Document) -> Vec<ObjectId> {
    document
        .objects
        .iter()
        .filter(|(_, object)| match object {
            Object::Stream(stream) => is_name(&stream.dict, b"Subtype", b"Image"),
            _ => false,
        })
        .map(|(id, _)| *id)
        .collect()
}

/// Replaces the image with a smaller JPEG when that is safe and actually smaller.
/// Images it cannot handle exactly (masks, custom decode arrays, unusual color spaces) stay as they are.
fn recompress_image(stream: &mut Stream, quality: u8, max_side: u32) {
    let Some(image) = decode_image(stream) else {
        return;
    };
    let resized = if image.width().max(image.height()) > max_side {
        image.resize(max_side, max_side, FilterType::Triangle)
    } else {
        image
    };
    let mut jpeg = Vec::new();
    if JpegEncoder::new_with_quality(&mut jpeg, quality)
        .encode_image(&resized)
        .is_err()
    {
        return;
    }
    if jpeg.len() >= stream.content.len() {
        return;
    }
    stream.dict.set("Width", resized.width() as i64);
    stream.dict.set("Height", resized.height() as i64);
    stream.dict.set("BitsPerComponent", 8);
    stream.dict.set("Filter", "DCTDecode");
    stream.dict.remove(b"DecodeParms");
    stream.set_content(jpeg);
    stream.allows_compression = false;
}

fn decode_image(stream: &Stream) -> Option<DynamicImage> {
    let dict = &stream.dict;
    let unsafe_to_change = [b"ImageMask".as_slice(), b"Mask", b"Decode", b"SMaskInData"];
    if unsafe_to_change.iter().any(|key| dict.has(key)) {
        return None;
    }
    if dict
        .get(b"BitsPerComponent")
        .and_then(Object::as_i64)
        .ok()?
        != 8
    {
        return None;
    }
    let width = u32::try_from(dict.get(b"Width").and_then(Object::as_i64).ok()?).ok()?;
    let height = u32::try_from(dict.get(b"Height").and_then(Object::as_i64).ok()?).ok()?;
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS {
        return None;
    }
    let components = color_components(dict)?;
    let filters = stream.filters().unwrap_or_default();

    let image = match filters.as_slice() {
        [b"DCTDecode"] => {
            image::load_from_memory_with_format(&stream.content, ImageFormat::Jpeg).ok()?
        }
        [] | [b"FlateDecode"] => {
            let pixels = stream.get_plain_content().ok()?;
            if pixels.len() != (width * height * components) as usize {
                return None;
            }
            match components {
                1 => DynamicImage::ImageLuma8(GrayImage::from_raw(width, height, pixels)?),
                _ => DynamicImage::ImageRgb8(RgbImage::from_raw(width, height, pixels)?),
            }
        }
        _ => return None,
    };
    // A decoded image whose shape or channel count disagrees with the PDF's description is left alone.
    let decoded_components = u32::from(image.color().channel_count());
    if image.width() != width || image.height() != height || decoded_components != components {
        return None;
    }
    Some(image)
}

/// 1 for gray, 3 for RGB; `None` for color spaces a JPEG cannot carry as-is.
fn color_components(dict: &Dictionary) -> Option<u32> {
    match dict.get(b"ColorSpace").ok()? {
        Object::Name(name) if name == b"DeviceGray" => Some(1),
        Object::Name(name) if name == b"DeviceRGB" => Some(3),
        // shortcut: ICCBased images are skipped; resolve the profile's /N to include them if PDFs from scanners stay large.
        _ => None,
    }
}

fn is_name(dict: &Dictionary, key: &[u8], value: &[u8]) -> bool {
    matches!(dict.get(key), Ok(Object::Name(name)) if name == value)
}
