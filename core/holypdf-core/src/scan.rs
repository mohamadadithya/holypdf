//! Scanning paper: finds the page in a photo, straightens it and cleans it up.

use std::fs::File;
use std::io::{Cursor, Read, Write};
use std::sync::Arc;

use flate2::Compression;
use flate2::write::ZlibEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::metadata::Orientation;
use image::{DynamicImage, GrayImage, ImageDecoder, ImageReader, RgbImage, imageops};

use crate::detect::{self, Bend, Point, Quad};
use crate::fingers::remove_fingers;
use crate::images::{PdfImage, flatten_on_white, image_stream, write_image_pdf};
use crate::{PdfError, Progress, RenderedPage, file_from_fd, parallel_map_on};

/// Long side of a scanned page, in pixels: A4 at 300 dpi.
const PAGE_SIDE: f32 = 3508.0;
/// Long side of the reduced copy of a photo that editing works on.
const PREVIEW_SIDE: u32 = 1200;
/// Quality for color and gray pages.
const JPEG_QUALITY: u8 = 85;
/// Photos decoded at once. Each takes its full size in memory, and phones take 50 MP photos.
const WORKERS: usize = 2;

/// Where the page is in a photo. Coordinates run from 0 to 1 across the upright photo, from its
/// top left corner.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct Corners {
    pub top_left: Corner,
    pub top_right: Corner,
    pub bottom_right: Corner,
    pub bottom_left: Corner,
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct Corner {
    pub x: f32,
    pub y: f32,
}

/// How scanned pages look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ScanLook {
    /// White paper without shadows, in color.
    Color,
    /// The same in gray.
    Gray,
    /// Only black and white: the smallest files, for text.
    BlackWhite,
    /// The photo's own colors and light.
    Original,
}

/// One page for `scan_to_pdf`: a photo, where the page is in it, and how far to turn the result
/// clockwise, in multiples of 90 degrees.
#[derive(Debug, Clone, Copy, uniffi::Record)]
pub struct ScanPage {
    pub photo_fd: i32,
    pub corners: Corners,
    pub rotation: i32,
}

/// A photo opened for editing. It keeps only a reduced copy in memory.
#[derive(uniffi::Object)]
pub struct ScanPhoto {
    preview: RgbImage,
}

#[uniffi::export]
impl ScanPhoto {
    /// Reads a JPEG, PNG or WebP photo and turns it upright.
    #[uniffi::constructor]
    pub fn open(photo_fd: i32) -> Result<Self, PdfError> {
        let photo = read_photo(file_from_fd(photo_fd)?)?.ok_or_else(|| not_a_photo(None))?;
        Ok(Self {
            preview: shrink(photo, PREVIEW_SIDE),
        })
    }

    /// The page's corners, or `None` when no page stands out from its background.
    pub fn find_page(&self) -> Option<Corners> {
        let quad = detect::find_page(&self.preview)?;
        let (width, height) = self.preview.dimensions();
        let [top_left, top_right, bottom_right, bottom_left] = quad.map(|point| Corner {
            x: (point.x / width as f32).clamp(0.0, 1.0),
            y: (point.y / height as f32).clamp(0.0, 1.0),
        });
        Some(Corners {
            top_left,
            top_right,
            bottom_right,
            bottom_left,
        })
    }

    /// The whole upright photo, reduced. Corners are fractions, so the ones found or chosen on
    /// it fit the full photo too.
    pub fn preview(&self) -> RenderedPage {
        rendered(&self.preview)
    }

    /// What the scanned page will look like, at most `max_side` pixels long. The options are
    /// those of `scan_to_pdf`.
    pub fn render(
        &self,
        corners: Corners,
        rotation: i32,
        look: ScanLook,
        without_fingers: bool,
        max_side: u32,
    ) -> Result<RenderedPage, PdfError> {
        let quad = page_quad(corners, rotation, &self.preview)?;
        let bends = detect::bends(&self.preview, &quad);
        let mut page = straighten(&self.preview, &quad, &bends, PREVIEW_SIDE as f32, 1.0);
        if without_fingers {
            remove_fingers(&mut page);
        }
        // Clean up before shrinking, so black and white pages get smooth text.
        let page = match look {
            ScanLook::Original => page,
            ScanLook::Color => clean_color(page),
            ScanLook::Gray => DynamicImage::ImageLuma8(clean_gray(page)).into_rgb8(),
            ScanLook::BlackWhite => {
                let mut gray = clean_gray(page);
                let ink = ink_mask(&gray);
                for (level, ink) in gray.iter_mut().zip(ink) {
                    *level = if ink { 0 } else { 255 };
                }
                DynamicImage::ImageLuma8(gray).into_rgb8()
            }
        };
        Ok(rendered(&shrink(page, max_side.max(1))))
    }
}

/// Whether the corners can be a page: in order, not crossed over, and not squeezed flat.
#[uniffi::export]
pub fn corners_make_a_page(corners: Corners) -> bool {
    let quad = quad_in_order(corners, 0);
    detect::is_convex(&quad) && detect::area(&quad) > 0.001
}

/// Writes a PDF with one straightened page per photo, in the order given. Pages take the shape of
/// the paper, with the long side as tall as A4. `without_fingers` paints paper over fingers that
/// reach in from the edge of a page.
#[uniffi::export]
pub fn scan_to_pdf(
    pages: Vec<ScanPage>,
    look: ScanLook,
    without_fingers: bool,
    output_fd: i32,
    progress: Arc<dyn Progress>,
) -> Result<(), PdfError> {
    // Take every descriptor before anything can fail, so all of them get closed.
    let inputs: Vec<_> = pages
        .into_iter()
        .map(|page| (file_from_fd(page.photo_fd), page))
        .collect();
    let output = file_from_fd(output_fd)?;
    if inputs.is_empty() {
        return Err(PdfError::InvalidInput {
            reason: "add at least one page".into(),
        });
    }
    let total = inputs.len() as u32 + 1;
    let images = parallel_map_on(
        WORKERS,
        inputs.into_iter().enumerate().collect(),
        total,
        progress.as_ref(),
        |(index, (photo, page))| {
            let photo = read_photo(photo?)?.ok_or_else(|| not_a_photo(Some(index)))?;
            let quad = page_quad(page.corners, page.rotation, &photo)?;
            let bends = detect::bends(&photo, &quad);
            let (photo, quad) = reduce_for(photo, quad);
            // Plain black and white needs about 300 dpi to look smooth, so enlarge smaller photos.
            let enlarge = if look == ScanLook::BlackWhite {
                2.0
            } else {
                1.0
            };
            let mut straight = straighten(&photo, &quad, &bends, PAGE_SIDE, enlarge);
            drop(photo);
            if without_fingers {
                remove_fingers(&mut straight);
            }
            page_image(straight, look)
        },
    )?;
    write_image_pdf(images, output, total, progress.as_ref())
}

fn not_a_photo(index: Option<usize>) -> PdfError {
    let name = index.map_or("the photo".into(), |index| format!("photo {}", index + 1));
    PdfError::InvalidInput {
        reason: format!("{name} is not a JPEG, PNG or WebP file"),
    }
}

/// The decoded photo, turned upright by its EXIF orientation. `None` if it is not an image.
fn read_photo(mut file: File) -> Result<Option<RgbImage>, PdfError> {
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let decode = || {
        let mut decoder = ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()
            .ok()?
            .into_decoder()
            .ok()?;
        let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
        let mut image = DynamicImage::from_decoder(decoder).ok()?;
        image.apply_orientation(orientation);
        Some(if image.color().has_alpha() {
            flatten_on_white(&image)
        } else {
            image.into_rgb8()
        })
    };
    Ok(decode())
}

fn shrink(image: RgbImage, max_side: u32) -> RgbImage {
    let long_side = image.width().max(image.height());
    if long_side <= max_side {
        return image;
    }
    let scaled =
        |side: u32| ((u64::from(side) * u64::from(max_side) / u64::from(long_side)) as u32).max(1);
    imageops::thumbnail(&image, scaled(image.width()), scaled(image.height()))
}

fn rendered(image: &RgbImage) -> RenderedPage {
    RenderedPage {
        width: image.width(),
        height: image.height(),
        pixels: image
            .pixels()
            .flat_map(|pixel| [pixel.0[0], pixel.0[1], pixel.0[2], 255])
            .collect(),
    }
}

/// The corners clockwise, starting with the one that becomes the top left after `rotation`.
fn quad_in_order(corners: Corners, rotation: i32) -> Quad {
    let mut quad = [
        corners.top_left,
        corners.top_right,
        corners.bottom_right,
        corners.bottom_left,
    ]
    .map(|corner| Point {
        x: corner.x,
        y: corner.y,
    });
    quad.rotate_right((rotation.rem_euclid(360) / 90) as usize);
    quad
}

/// The corners in the pixel coordinates of `photo`.
fn page_quad(corners: Corners, rotation: i32, photo: &RgbImage) -> Result<Quad, PdfError> {
    if rotation % 90 != 0 {
        return Err(PdfError::InvalidInput {
            reason: format!("{rotation} is not a multiple of 90 degrees"),
        });
    }
    if !corners_make_a_page(corners) {
        return Err(PdfError::InvalidInput {
            reason: "the corners do not form a page".into(),
        });
    }
    Ok(quad_in_order(corners, rotation).map(|corner| Point {
        x: corner.x * photo.width() as f32,
        y: corner.y * photo.height() as f32,
    }))
}

/// Shrinks a photo that shows the page much larger than a scan needs. `straighten` reads single
/// pixels, so skipping over many of them would turn fine print ragged.
fn reduce_for(photo: RgbImage, quad: Quad) -> (RgbImage, Quad) {
    let longest = (0..4)
        .map(|side| quad[side].distance(quad[(side + 1) % 4]))
        .fold(0.0, f32::max);
    if longest <= PAGE_SIDE * 1.4 {
        return (photo, quad);
    }
    let long_side = photo.width().max(photo.height()) as f32;
    let (width, height) = photo.dimensions();
    let photo = shrink(photo, (long_side * PAGE_SIDE / longest) as u32);
    let (x_scale, y_scale) = (
        photo.width() as f32 / width as f32,
        photo.height() as f32 / height as f32,
    );
    let quad = quad.map(|corner| Point {
        x: corner.x * x_scale,
        y: corner.y * y_scale,
    });
    (photo, quad)
}

/// Width divided by height of the paper behind `quad`. A photo taken at an angle squeezes the
/// page, so this works out the camera's perspective instead of measuring the sides (Zhang and He,
/// "Whiteboard scanning and image enhancement", 2007). It assumes an uncropped photo.
fn paper_aspect(quad: &Quad, photo: &RgbImage) -> f32 {
    type Vector = [f64; 3];
    let cross = |a: Vector, b: Vector| -> Vector {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let dot = |a: Vector, b: Vector| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    // Coordinates from the middle of the photo, in units of its long side.
    let long_side = f64::from(photo.width().max(photo.height()));
    let [top_left, top_right, bottom_right, bottom_left] = quad.map(|corner| {
        [
            (f64::from(corner.x) - f64::from(photo.width()) / 2.0) / long_side,
            (f64::from(corner.y) - f64::from(photo.height()) / 2.0) / long_side,
            1.0,
        ]
    });
    let diagonal = cross(top_left, bottom_right);
    let k2 = dot(diagonal, bottom_left) / dot(cross(top_right, bottom_right), bottom_left);
    let k3 = dot(diagonal, top_right) / dot(cross(bottom_left, bottom_right), top_right);
    let across: Vector = std::array::from_fn(|i| k2 * top_right[i] - top_left[i]);
    let down: Vector = std::array::from_fn(|i| k3 * bottom_left[i] - top_left[i]);

    // The focal length shows in how both pairs of sides converge. When a pair stays parallel it
    // does not show, and matters little: use that of a phone's main camera.
    let squared = -(across[0] * down[0] + across[1] * down[1]) / (across[2] * down[2]);
    let squared = if (0.25..4.0).contains(&squared) {
        squared
    } else {
        0.75 * 0.75
    };
    let length = |v: Vector| ((v[0] * v[0] + v[1] * v[1]) / squared + v[2] * v[2]).sqrt();
    (length(across) / length(down)) as f32
}

/// Cuts the page out of the photo and stretches it flat: `enlarge` times as large as it is in
/// the photo, but at most `max_side` pixels long. Where its sides bend, the page between them
/// follows: fully at the side, less and less towards the opposite one.
fn straighten(
    photo: &RgbImage,
    quad: &Quad,
    bends: &[Bend; 4],
    max_side: f32,
    enlarge: f32,
) -> RgbImage {
    let [p0, p1, p2, p3] = *quad;
    let aspect = paper_aspect(quad, photo);
    // As large as the better resolved sides, so no detail is lost.
    let width = p0
        .distance(p1)
        .max(p3.distance(p2))
        .max(p0.distance(p3).max(p1.distance(p2)) * aspect);
    let height = width / aspect;
    let scale = (max_side / width.max(height)).min(enlarge);
    let (width, height) = (
        (width * scale).round().max(1.0) as u32,
        (height * scale).round().max(1.0) as u32,
    );

    // The projection that takes the unit square to the quad (Heckbert, 1989).
    let (dx1, dx2, sx) = (p1.x - p2.x, p3.x - p2.x, p0.x - p1.x + p2.x - p3.x);
    let (dy1, dy2, sy) = (p1.y - p2.y, p3.y - p2.y, p0.y - p1.y + p2.y - p3.y);
    let det = dx1 * dy2 - dx2 * dy1;
    let g = (sx * dy2 - dx2 * sy) / det;
    let h = (dx1 * sy - sx * dy1) / det;
    let (a, b, c) = (p1.x - p0.x + g * p1.x, p3.x - p0.x + h * p3.x, p0.x);
    let (d, e, f) = (p1.y - p0.y + g * p1.y, p3.y - p0.y + h * p3.y, p0.y);

    let project = |u: f32, v: f32| {
        let w = g * u + h * v + 1.0;
        Point {
            x: (a * u + b * v + c) / w,
            y: (d * u + e * v + f) / w,
        }
    };
    // How far a bent side lies from the straight one at `on_side`, a point on the latter.
    let swing = |side: usize, on_side: Point| {
        let (from, to) = (quad[side], quad[(side + 1) % 4]);
        let offset = bends[side].at(from.distance(on_side) / from.distance(to));
        ((from.y - to.y) * offset, (to.x - from.x) * offset)
    };
    let columns: Vec<_> = (0..width)
        .map(|column| {
            let u = (column as f32 + 0.5) / width as f32;
            (u, swing(0, project(u, 0.0)), swing(2, project(u, 1.0)))
        })
        .collect();

    let source = photo.as_raw();
    let stride = photo.width() as usize * 3;
    let (max_x, max_y) = (photo.width() as f32 - 1.0, photo.height() as f32 - 1.0);
    let (last_x, last_y) = (photo.width() as usize - 1, photo.height() as usize - 1);
    let mut page = RgbImage::new(width, height);
    for (row, pixels) in page.chunks_exact_mut(width as usize * 3).enumerate() {
        let v = (row as f32 + 0.5) / height as f32;
        let (right_side, left_side) = (swing(1, project(1.0, v)), swing(3, project(0.0, v)));
        let pixels = pixels.as_chunks_mut::<3>().0.iter_mut();
        for (pixel, &(u, top_side, bottom_side)) in pixels.zip(&columns) {
            let flat = project(u, v);
            let between = |start: f32, end: f32, at: f32| start + (end - start) * at;
            let x = flat.x
                + between(top_side.0, bottom_side.0, v)
                + between(left_side.0, right_side.0, u);
            let y = flat.y
                + between(top_side.1, bottom_side.1, v)
                + between(left_side.1, right_side.1, u);
            let (x, y) = ((x - 0.5).clamp(0.0, max_x), (y - 0.5).clamp(0.0, max_y));
            let (left, top) = (x as usize, y as usize);
            let (fx, fy) = (x - left as f32, y - top as f32);
            let (right, bottom) = ((left + 1).min(last_x) * 3, (top + 1).min(last_y) * stride);
            let (left, top) = (left * 3, top * stride);
            for (channel, value) in pixel.iter_mut().enumerate() {
                let at = |y: usize, x: usize| f32::from(source[y + x + channel]);
                let upper = at(top, left) + (at(top, right) - at(top, left)) * fx;
                let lower = at(bottom, left) + (at(bottom, right) - at(bottom, left)) * fx;
                *value = (upper + (lower - upper) * fy + 0.5) as u8;
            }
        }
    }
    page
}

/// Evens out the light on a page: divides every pixel by the brightness of the paper around it,
/// so shadows and yellow lamp light turn white. `CHANNELS` is 3 for RGB, 1 for gray.
fn whiten<const CHANNELS: usize>(pixels: &mut [u8], width: usize, height: usize) {
    // The paper is the brightest common color in each block; text and lines are darker.
    let block = (width.max(height) / 48).max(8);
    let (columns, rows) = (width.div_ceil(block), height.div_ceil(block));
    let mut paper = vec![[0.0f32; CHANNELS]; columns * rows];
    for row in 0..rows {
        for column in 0..columns {
            let mut counts = [[0u32; 256]; CHANNELS];
            let mut total = 0;
            for y in (row * block..((row + 1) * block).min(height)).step_by(2) {
                for x in (column * block..((column + 1) * block).min(width)).step_by(2) {
                    let pixel = &pixels[(y * width + x) * CHANNELS..][..CHANNELS];
                    for (count, &value) in counts.iter_mut().zip(pixel) {
                        count[usize::from(value)] += 1;
                    }
                    total += 1;
                }
            }
            paper[row * columns + column] = counts.map(|count| {
                let mut above = total / 5;
                let mut level = 255;
                while level > 0 && count[level] <= above {
                    above -= count[level];
                    level -= 1;
                }
                level as f32
            });
        }
    }
    // A block inside a photo or a dark box has no paper in it. Keep it from turning white by
    // holding its paper near the rest of the page's.
    let mut typical = [0.0; CHANNELS];
    for (channel, typical) in typical.iter_mut().enumerate() {
        let mut levels: Vec<f32> = paper.iter().map(|block| block[channel]).collect();
        levels.sort_unstable_by(f32::total_cmp);
        *typical = levels[levels.len() * 3 / 4];
    }
    let neighbors = |row: usize, column: usize, reach: usize| {
        let rows = row.saturating_sub(reach)..(row + reach + 1).min(rows);
        let columns_near = column.saturating_sub(reach)..(column + reach + 1).min(columns);
        rows.flat_map(move |r| columns_near.clone().map(move |c| r * columns + c))
    };
    let brightest: Vec<[f32; CHANNELS]> = (0..columns * rows)
        .map(|index| {
            std::array::from_fn(|channel| {
                neighbors(index / columns, index % columns, 1)
                    .map(|near| paper[near][channel])
                    .fold(typical[channel] * 0.55, f32::max)
                    .max(1.0)
            })
        })
        .collect();
    let smooth: Vec<[f32; CHANNELS]> = (0..columns * rows)
        .map(|index| {
            std::array::from_fn(|channel| {
                let near = neighbors(index / columns, index % columns, 1);
                let (sum, count) = near.fold((0.0, 0.0), |(sum, count), near| {
                    (sum + brightest[near][channel], count + 1.0)
                });
                sum / count
            })
        })
        .collect();

    // Relative brightness, from black ink to white paper, with the ends pulled in a little: the
    // paper's grain becomes plain white and gray ink darker.
    const BLACK: f32 = 0.12;
    const WHITE: f32 = 0.92;
    let position = |pixel: usize, blocks: usize| {
        let at = ((pixel as f32 + 0.5) / block as f32 - 0.5).clamp(0.0, blocks as f32 - 1.0);
        let first = at as usize;
        (first, (first + 1).min(blocks - 1), at - first as f32)
    };
    let horizontal: Vec<_> = (0..width).map(|x| position(x, columns)).collect();
    for (y, line) in pixels.chunks_exact_mut(width * CHANNELS).enumerate() {
        let (top, bottom, fy) = position(y, rows);
        let light: Vec<[f32; CHANNELS]> = (0..columns)
            .map(|column| {
                let (upper, lower) = (
                    smooth[top * columns + column],
                    smooth[bottom * columns + column],
                );
                std::array::from_fn(|channel| {
                    upper[channel] + (lower[channel] - upper[channel]) * fy
                })
            })
            .collect();
        for (pixel, &(left, right, fx)) in line
            .as_chunks_mut::<CHANNELS>()
            .0
            .iter_mut()
            .zip(&horizontal)
        {
            for (channel, value) in pixel.iter_mut().enumerate() {
                let paper =
                    light[left][channel] + (light[right][channel] - light[left][channel]) * fx;
                let relative = (f32::from(*value) / paper - BLACK) / (WHITE - BLACK);
                *value = (relative.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            }
        }
    }
}

fn clean_color(mut page: RgbImage) -> RgbImage {
    let (width, height) = (page.width() as usize, page.height() as usize);
    whiten::<3>(&mut page, width, height);
    page
}

fn clean_gray(page: RgbImage) -> GrayImage {
    let mut gray = DynamicImage::ImageRgb8(page).into_luma8();
    let (width, height) = (gray.width() as usize, gray.height() as usize);
    whiten::<1>(&mut gray, width, height);
    gray
}

/// Which pixels of a cleaned gray page are ink, for pages in black and white only: the dark ones,
/// and those darker than their surroundings, such as pencil and fine print.
fn ink_mask(gray: &GrayImage) -> Vec<bool> {
    const DARK: u32 = 100;
    const DARKER_THAN_AROUND: u32 = 24;
    let (width, height) = (gray.width() as usize, gray.height() as usize);
    let reach = (width.max(height) / 100).max(4);
    // `sums[y][x]` adds up all pixels above and left of it, so any box takes four lookups.
    // Wrapping is fine: the differences are small enough to come out right.
    let stride = width + 1;
    let mut sums = vec![0u32; stride * (height + 1)];
    for (y, row) in gray.chunks_exact(width).enumerate() {
        let mut line = 0u32;
        for (x, &level) in row.iter().enumerate() {
            line += u32::from(level);
            sums[(y + 1) * stride + x + 1] = sums[y * stride + x + 1].wrapping_add(line);
        }
    }
    let mut ink = Vec::with_capacity(width * height);
    for (y, row) in gray.chunks_exact(width).enumerate() {
        let (top, bottom) = (y.saturating_sub(reach), (y + reach + 1).min(height));
        for (x, &level) in row.iter().enumerate() {
            let (left, right) = (x.saturating_sub(reach), (x + reach + 1).min(width));
            let sum = sums[bottom * stride + right]
                .wrapping_sub(sums[bottom * stride + left])
                .wrapping_sub(sums[top * stride + right])
                .wrapping_add(sums[top * stride + left]);
            let around = sum / ((bottom - top) * (right - left)) as u32;
            let level = u32::from(level);
            ink.push(level < DARK || level + DARKER_THAN_AROUND < around);
        }
    }
    ink
}

/// The finished page as a PDF image: a JPEG, or one bit per pixel for black and white.
fn page_image(page: RgbImage, look: ScanLook) -> Result<PdfImage, PdfError> {
    let (width, height) = page.dimensions();
    let (color_space, jpeg) = match look {
        ScanLook::Original => ("DeviceRGB", encode_jpeg(&page)?),
        ScanLook::Color => ("DeviceRGB", encode_jpeg(&clean_color(page))?),
        ScanLook::Gray => ("DeviceGray", encode_jpeg(&clean_gray(page))?),
        ScanLook::BlackWhite => return black_white_image(page),
    };
    Ok(PdfImage {
        stream: image_stream(width, height, color_space, "DCTDecode", jpeg),
        width,
        height,
    })
}

fn encode_jpeg<P>(image: &image::ImageBuffer<P, Vec<u8>>) -> Result<Vec<u8>, PdfError>
where
    P: image::Pixel<Subpixel = u8> + image::PixelWithColorType,
{
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, JPEG_QUALITY)
        .encode_image(image)
        .map_err(|error| PdfError::Io {
            reason: error.to_string(),
        })?;
    Ok(jpeg)
}

fn black_white_image(page: RgbImage) -> Result<PdfImage, PdfError> {
    let gray = clean_gray(page);
    let (width, height) = gray.dimensions();
    let mut deflated = ZlibEncoder::new(Vec::new(), Compression::default());
    for row in ink_mask(&gray).chunks_exact(width as usize) {
        let bits: Vec<u8> = row
            .chunks(8)
            .map(|pixels| {
                pixels
                    .iter()
                    .enumerate()
                    .fold(0, |byte, (bit, &ink)| byte | (u8::from(!ink) << (7 - bit)))
            })
            .collect();
        deflated.write_all(&bits)?;
    }
    let mut stream = image_stream(
        width,
        height,
        "DeviceGray",
        "FlateDecode",
        deflated.finish()?,
    );
    stream.dict.set("BitsPerComponent", 1);
    Ok(PdfImage {
        stream,
        width,
        height,
    })
}
