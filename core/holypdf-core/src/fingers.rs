//! Painting over fingers that hold a page down or up, so only paper is left.
//!
//! A finger is a patch of skin color that reaches in from the edge of the page. What it covers is
//! lost; the paper around it fills its place.

use std::collections::VecDeque;

use image::{GrayImage, Luma, RgbImage, imageops};

/// Fingers are looked for on a copy of the page this long.
const WORK_SIDE: u32 = 360;
/// Skin this close to the edge, in pixels of that copy, reaches it. Corners are rarely exact.
const EDGE: usize = 4;
/// Smallest and largest share of the page one finger covers.
const MIN_AREA: f32 = 0.0015;
const MAX_AREA: f32 = 0.12;
/// A finger covers at most this share of any one side. Headers and frames cover more.
const MAX_CONTACT: f32 = 0.35;
/// The outline of a finger is blurred and shaded, so this many more pixels around it go too.
const RIM: usize = 4;
/// Side of the squares that the color of the paper is measured in.
const BLOCK: usize = 8;

/// Paints over the fingers on a straightened page. A page without any stays exactly as it is.
pub(crate) fn remove_fingers(page: &mut RgbImage) {
    let scale = (WORK_SIDE as f32 / page.width().max(page.height()) as f32).min(1.0);
    let side = |length: u32| ((length as f32 * scale).round() as u32).max(1);
    let small = imageops::thumbnail(page, side(page.width()), side(page.height()));
    let Some(fingers) = find_fingers(&small) else {
        return;
    };
    let cover = fingers.grown(RIM);
    let paper = paper_under(&small, &cover);
    let cover = imageops::blur(&cover.to_image(), 1.0);

    let (x_scale, y_scale) = (
        small.width() as f32 / page.width() as f32,
        small.height() as f32 / page.height() as f32,
    );
    for (x, y, pixel) in page.enumerate_pixels_mut() {
        let (x, y) = ((x as f32 + 0.5) * x_scale, (y as f32 + 0.5) * y_scale);
        let [covered] = smooth_at(&cover, x, y);
        if covered == 0.0 {
            continue;
        }
        let share = covered / 255.0;
        let paper: [f32; 3] = smooth_at(&paper, x / BLOCK as f32, y / BLOCK as f32);
        for (value, paper) in pixel.0.iter_mut().zip(paper) {
            *value = (f32::from(*value) * (1.0 - share) + paper * share + 0.5) as u8;
        }
    }
}

/// The color between the pixels around a point, in pixel coordinates.
fn smooth_at<P, const CHANNELS: usize>(
    image: &image::ImageBuffer<P, Vec<u8>>,
    x: f32,
    y: f32,
) -> [f32; CHANNELS]
where
    P: image::Pixel<Subpixel = u8>,
{
    let x = (x - 0.5).clamp(0.0, image.width() as f32 - 1.0);
    let y = (y - 0.5).clamp(0.0, image.height() as f32 - 1.0);
    let (left, top) = (x as u32, y as u32);
    let (right, bottom) = (
        (left + 1).min(image.width() - 1),
        (top + 1).min(image.height() - 1),
    );
    let (fx, fy) = (x - left as f32, y - top as f32);
    std::array::from_fn(|channel| {
        let at = |x, y| f32::from(image.get_pixel(x, y).channels()[channel]);
        let upper = at(left, top) + (at(right, top) - at(left, top)) * fx;
        let lower = at(left, bottom) + (at(right, bottom) - at(left, bottom)) * fx;
        upper + (lower - upper) * fy
    })
}

/// A set of pixels.
#[derive(Clone)]
struct Mask {
    width: usize,
    height: usize,
    set: Vec<bool>,
}

impl Mask {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            set: vec![false; width * height],
        }
    }

    fn to_image(&self) -> GrayImage {
        GrayImage::from_fn(self.width as u32, self.height as u32, |x, y| {
            let set = self.set[y as usize * self.width + x as usize];
            Luma([if set { 255 } else { 0 }])
        })
    }

    /// The pixels within `reach` of `index`, as far as they are on the page.
    fn near(&self, index: usize, reach: usize) -> impl Iterator<Item = usize> + use<> {
        let (x, y, width) = (index % self.width, index / self.width, self.width);
        let columns = x.saturating_sub(reach)..(x + reach + 1).min(self.width);
        let rows = y.saturating_sub(reach)..(y + reach + 1).min(self.height);
        rows.flat_map(move |row| columns.clone().map(move |column| row * width + column))
    }

    /// Every pixel within `reach` of the set ones, in a round shape.
    fn grown(&self, reach: usize) -> Self {
        let mut grown = self.clone();
        for index in (0..self.set.len()).filter(|&index| self.set[index]) {
            for near in self.near(index, reach) {
                let dx = (near % self.width).abs_diff(index % self.width);
                let dy = (near / self.width).abs_diff(index / self.width);
                grown.set[near] |= dx * dx + dy * dy <= reach * reach + 1;
            }
        }
        grown
    }

    fn inverted(&self) -> Self {
        Self {
            set: self.set.iter().map(|set| !set).collect(),
            ..*self
        }
    }

    /// Without the parts too thin to hold a spot of size `reach`. Next to the edge of the page
    /// thin parts go as well: they are slivers of the desk.
    fn opened(&self, reach: usize) -> Self {
        let mut inner = self.inverted().grown(reach).inverted();
        for (index, set) in inner.set.iter_mut().enumerate() {
            *set &= self.distance_to_edge(index) >= reach;
        }
        inner.grown(reach)
    }

    fn distance_to_edge(&self, index: usize) -> usize {
        let (x, y) = (index % self.width, index / self.width);
        x.min(y).min(self.width - 1 - x).min(self.height - 1 - y)
    }

    /// The connected parts, each as a list of its pixels.
    fn parts(&self) -> Vec<Vec<usize>> {
        let mut left = self.clone();
        let mut parts = Vec::new();
        for start in 0..self.set.len() {
            if !left.set[start] {
                continue;
            }
            left.set[start] = false;
            let mut part = vec![start];
            let mut next = 0;
            while next < part.len() {
                for near in left.near(part[next], 1) {
                    if left.set[near] {
                        left.set[near] = false;
                        part.push(near);
                    }
                }
                next += 1;
            }
            parts.push(part);
        }
        parts
    }
}

/// How a color compares to the paper's, which takes the color of the lamp out of it.
struct Tint {
    red: f32,
    green: f32,
    blue: f32,
}

impl Tint {
    /// How far the color is from gray, from 0 to 1.
    fn saturation(&self) -> f32 {
        1.0 - self.green.min(self.blue) / self.red.max(0.001)
    }

    /// Skin of any shade is a muted orange: red leads, and blue is not far above green.
    fn is_skin(&self) -> bool {
        self.is_reddish(1.1) && (0.15..0.8).contains(&self.saturation())
    }

    /// Also the pale and the shaded parts of a finger.
    fn may_be_skin(&self) -> bool {
        self.is_reddish(1.05) && self.saturation() > 0.08
    }

    fn is_reddish(&self, lead: f32) -> bool {
        self.red > 0.08 && self.red > self.green * lead && self.blue < self.green * 1.12
    }
}

/// The fingers on a reduced page, or `None` if there are none.
fn find_fingers(page: &RgbImage) -> Option<Mask> {
    let (width, height) = (page.width() as usize, page.height() as usize);
    let white = paper_color(page)?;
    let tints: Vec<Tint> = page
        .pixels()
        .map(|pixel| Tint {
            red: f32::from(pixel.0[0]) / white[0],
            green: f32::from(pixel.0[1]) / white[1],
            blue: f32::from(pixel.0[2]) / white[2],
        })
        .collect();
    let select = |matches: fn(&Tint) -> bool| Mask {
        set: tints.iter().map(matches).collect(),
        ..Mask::new(width, height)
    };
    let pale = select(Tint::may_be_skin);
    let skin = select(Tint::is_skin).opened(2);

    let mut fingers = Mask::new(width, height);
    for part in skin.parts() {
        if is_finger(&skin, &part) {
            for index in part {
                fingers.set[index] = true;
            }
        }
    }
    if !fingers.set.contains(&true) {
        return None;
    }
    // The pale parts next to the skin, and along the edge the rest of the hand behind the paper.
    let close = fingers.grown(RIM);
    let mut queue: VecDeque<usize> = (0..width * height)
        .filter(|&index| fingers.set[index])
        .collect();
    while let Some(index) = queue.pop_front() {
        for near in fingers.near(index, 1) {
            let allowed = close.set[near] || fingers.distance_to_edge(near) < EDGE;
            if pale.set[near] && allowed && !fingers.set[near] {
                fingers.set[near] = true;
                queue.push_back(near);
            }
        }
    }
    fill_nails(&mut fingers);
    Some(fingers)
}

/// Whether a patch of skin color reaches in from the edge and has the size of a finger.
fn is_finger(mask: &Mask, part: &[usize]) -> bool {
    let (width, height) = (mask.width, mask.height);
    let area = part.len() as f32 / (width * height) as f32;
    if !(MIN_AREA..MAX_AREA).contains(&area) {
        return false;
    }
    // Which rows reach the left and right side, and which columns the top and bottom.
    let mut rows = [vec![false; height], vec![false; height]];
    let mut columns = [vec![false; width], vec![false; width]];
    for index in part {
        let (x, y) = (index % width, index / width);
        rows[0][y] |= x < EDGE;
        rows[1][y] |= x + EDGE >= width;
        columns[0][x] |= y < EDGE;
        columns[1][x] |= y + EDGE >= height;
    }
    let contact = |side: &Vec<bool>| {
        let touched = side.iter().filter(|&&touched| touched).count();
        touched as f32 / side.len() as f32
    };
    let [left, right] = rows.each_ref().map(contact);
    let [top, bottom] = columns.each_ref().map(contact);
    let longest = left.max(right).max(top).max(bottom);
    // A printed band runs from one side to the other.
    let crosses = left.min(right) > 0.0 || top.min(bottom) > 0.0;
    longest > 0.0 && longest <= MAX_CONTACT && !crosses
}

/// Nails and highlights can be as pale as paper. They are the small gaps inside a finger.
fn fill_nails(fingers: &mut Mask) {
    let covered = fingers.set.iter().filter(|&&set| set).count();
    // Closing the narrow openings first turns a nail at the rim of a finger into a gap.
    let closed = fingers.grown(3).inverted().grown(3).inverted();
    for (set, closed) in fingers.set.iter_mut().zip(closed.set) {
        *set |= closed;
    }
    for gap in fingers.inverted().parts() {
        if gap.len() * 4 < covered {
            for index in gap {
                fingers.set[index] = true;
            }
        }
    }
}

fn brightness(pixel: &[u8; 3]) -> u32 {
    pixel.iter().map(|&value| u32::from(value)).sum()
}

/// The color of most of the paper. `None` if the page is too dark to tell.
fn paper_color(page: &RgbImage) -> Option<[f32; 3]> {
    let mut pixels: Vec<[u8; 3]> = page.pixels().map(|pixel| pixel.0).collect();
    pixels.sort_unstable_by_key(brightness);
    // Brighter than text and fingers, darker than glare.
    let paper = &pixels[pixels.len() * 6 / 10..(pixels.len() * 9 / 10).max(1)];
    let color = std::array::from_fn(|channel| {
        let sum: f32 = paper.iter().map(|pixel| f32::from(pixel[channel])).sum();
        sum / paper.len() as f32
    });
    color.iter().all(|&level| level >= 20.0).then_some(color)
}

/// The color of the paper in each block of the page. Covered blocks take on the colors around them.
fn paper_under(page: &RgbImage, cover: &Mask) -> RgbImage {
    let (columns, rows) = (cover.width.div_ceil(BLOCK), cover.height.div_ceil(BLOCK));
    let mut blocks = vec![None; columns * rows];
    for (index, block) in blocks.iter_mut().enumerate() {
        let (left, top) = (index % columns * BLOCK, index / columns * BLOCK);
        let (right, bottom) = (
            (left + BLOCK).min(cover.width),
            (top + BLOCK).min(cover.height),
        );
        let mut visible: Vec<[u8; 3]> = (top..bottom)
            .flat_map(|y| (left..right).map(move |x| (x, y)))
            .filter(|&(x, y)| !cover.set[y * cover.width + x])
            .map(|(x, y)| page.get_pixel(x as u32, y as u32).0)
            .collect();
        if visible.len() * 2 < (right - left) * (bottom - top) {
            continue;
        }
        // Text is darker than the paper.
        visible.sort_unstable_by_key(brightness);
        *block = Some(visible[visible.len() * 3 / 4].map(f32::from));
    }

    let known: Vec<bool> = blocks.iter().map(Option::is_some).collect();
    let grid = Mask::new(columns, rows);
    let average = |colors: &[[f32; 3]]| -> [f32; 3] {
        std::array::from_fn(|channel| {
            colors.iter().map(|color| color[channel]).sum::<f32>() / colors.len() as f32
        })
    };
    // Inwards from the rim first, then evened out so that no ring shows.
    while blocks.contains(&None) && blocks.iter().any(Option::is_some) {
        let before = blocks.clone();
        for (index, block) in blocks.iter_mut().enumerate().filter(|(_, b)| b.is_none()) {
            let near: Vec<_> = grid
                .near(index, 1)
                .filter_map(|near| before[near])
                .collect();
            *block = (!near.is_empty()).then(|| average(&near));
        }
    }
    let mut colors: Vec<[f32; 3]> = blocks.into_iter().map(Option::unwrap_or_default).collect();
    for _ in 0..columns.max(rows) {
        for index in (0..colors.len()).filter(|&index| !known[index]) {
            let near: Vec<_> = grid.near(index, 1).map(|near| colors[near]).collect();
            colors[index] = average(&near);
        }
    }
    RgbImage::from_fn(columns as u32, rows as u32, |x, y| {
        image::Rgb(colors[y as usize * columns + x as usize].map(|level| (level + 0.5) as u8))
    })
}
