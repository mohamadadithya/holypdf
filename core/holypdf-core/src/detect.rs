//! Finding a sheet of paper in a photo: four straight edges that enclose a large area.

use std::f32::consts::{FRAC_PI_2, PI};

use image::RgbImage;

/// The photo is shrunk to this long side first. Enough for page edges, too coarse for most text.
const WORK_SIDE: u32 = 360;
/// Weakest brightness step, in gray levels, that counts as an edge. White paper on a pale desk
/// is not much above it.
const MIN_STEP: f32 = 3.0;
/// Steps this strong all count the same, so dark text cannot outvote a pale page edge.
const FULL_STEP: f32 = 12.0;
const ANGLE_BINS: usize = 180;
const MAX_LINES: usize = 32;
/// The page must cover at least this share of the photo.
const MIN_AREA: f32 = 0.12;
/// Share of each side, and of the whole outline, that must lie on a visible edge.
const MIN_SIDE_SUPPORT: f32 = 0.35;
const MIN_OUTLINE_SUPPORT: f32 = 0.6;
/// Difference in gray levels between the page and what is behind it.
const MIN_CONTRAST: f32 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub(crate) fn distance(self, other: Point) -> f32 {
        (self.x - other.x).hypot(self.y - other.y)
    }
}

/// Four corners, clockwise from the top left.
pub(crate) type Quad = [Point; 4];

/// The points where `x * cos + y * sin == rho`.
#[derive(Debug, Clone, Copy)]
struct Line {
    angle: f32,
    cos: f32,
    sin: f32,
    rho: f32,
}

impl Line {
    fn new(angle: f32, rho: f32) -> Self {
        let (sin, cos) = angle.sin_cos();
        Self {
            angle,
            cos,
            sin,
            rho,
        }
    }

    fn intersection(self, other: Line) -> Option<Point> {
        let det = self.cos * other.sin - self.sin * other.cos;
        (det.abs() > 0.1).then(|| Point {
            x: (self.rho * other.sin - other.rho * self.sin) / det,
            y: (self.cos * other.rho - other.cos * self.rho) / det,
        })
    }
}

/// Angle between two undirected lines, 0 to 90 degrees in radians.
fn angle_between(a: f32, b: f32) -> f32 {
    let difference = (a - b).rem_euclid(PI);
    difference.min(PI - difference)
}

/// The page in `photo`, in its pixel coordinates, or `None` when no outline stands out.
pub(crate) fn find_page(photo: &RgbImage) -> Option<Quad> {
    let scale = WORK_SIDE as f32 / photo.width().max(photo.height()) as f32;
    if scale >= 1.0 {
        return None;
    }
    let width = ((photo.width() as f32 * scale).round() as u32).max(16);
    let height = ((photo.height() as f32 * scale).round() as u32).max(16);
    let small = image::imageops::blur(&image::imageops::thumbnail(photo, width, height), 1.0);
    let edges = Edges::new(&small);
    let outline = best_outline(&small, &edges, &edges.lines())?;
    let (x_scale, y_scale) = (
        photo.width() as f32 / width as f32,
        photo.height() as f32 / height as f32,
    );
    let rough = outline.map(|corner| Point {
        x: (corner.x + 0.5) * x_scale,
        y: (corner.y + 0.5) * y_scale,
    });
    Some(refine(photo, rough, 2.5 * x_scale.max(y_scale)))
}

/// Thin edges of an image: how strong each pixel's edge is (0 for none, up to 1) and the
/// direction across it.
struct Edges {
    width: usize,
    height: usize,
    strength: Vec<f32>,
    angle: Vec<f32>,
}

impl Edges {
    fn new(image: &RgbImage) -> Self {
        let (width, height) = (image.width() as usize, image.height() as usize);
        let pixels = image.as_raw();
        let mut gradient = vec![(0.0f32, 0.0f32); width * height];
        for y in 1..height - 1 {
            for x in 1..width - 1 {
                // The color channel with the largest step, so a red folder on a green desk has edges too.
                gradient[y * width + x] = (0..3)
                    .map(|channel| {
                        let at = |dx: usize, dy: usize| {
                            f32::from(pixels[((y + dy - 1) * width + x + dx - 1) * 3 + channel])
                        };
                        let gx = at(2, 0) + 2.0 * at(2, 1) + at(2, 2)
                            - at(0, 0)
                            - 2.0 * at(0, 1)
                            - at(0, 2);
                        let gy = at(0, 2) + 2.0 * at(1, 2) + at(2, 2)
                            - at(0, 0)
                            - 2.0 * at(1, 0)
                            - at(2, 0);
                        (gx / 8.0, gy / 8.0)
                    })
                    .max_by(|a, b| a.0.hypot(a.1).total_cmp(&b.0.hypot(b.1)))
                    .unwrap_or_default();
            }
        }
        let magnitude = |x: usize, y: usize| {
            let (gx, gy) = gradient[y * width + x];
            gx.hypot(gy)
        };
        let mut strength = vec![0.0; width * height];
        let mut angle = vec![0.0; width * height];
        for y in 1..height - 1 {
            for x in 1..width - 1 {
                let here = magnitude(x, y);
                if here < MIN_STEP {
                    continue;
                }
                // Keep only the ridge: pixels at least as strong as both neighbors across the edge.
                let (gx, gy) = gradient[y * width + x];
                let (dx, dy) = ((gx / here).round() as isize, (gy / here).round() as isize);
                let neighbor = |sign: isize| {
                    magnitude(
                        (x as isize + sign * dx) as usize,
                        (y as isize + sign * dy) as usize,
                    )
                };
                if here >= neighbor(1) && here >= neighbor(-1) {
                    strength[y * width + x] = (here / FULL_STEP).min(1.0);
                    angle[y * width + x] = gy.atan2(gx).rem_euclid(PI);
                }
            }
        }
        Self {
            width,
            height,
            strength,
            angle,
        }
    }

    /// The strongest straight lines, by a Hough transform: every edge pixel votes for the lines
    /// through it that run along its edge.
    fn lines(&self) -> Vec<Line> {
        let diagonal = (self.width as f32).hypot(self.height as f32).ceil() as usize + 1;
        let rho_bins = 2 * diagonal + 1;
        let bin_angle = |bin: usize| bin as f32 * PI / ANGLE_BINS as f32;
        let directions: Vec<(f32, f32)> = (0..ANGLE_BINS)
            .map(|bin| bin_angle(bin).sin_cos())
            .collect();
        let mut votes = vec![0.0f32; ANGLE_BINS * rho_bins];
        for y in 0..self.height {
            for x in 0..self.width {
                let strength = self.strength[y * self.width + x];
                if strength == 0.0 {
                    continue;
                }
                let center =
                    (self.angle[y * self.width + x] * ANGLE_BINS as f32 / PI).round() as usize;
                for turn in 0..7 {
                    let bin = (center + ANGLE_BINS + turn - 3) % ANGLE_BINS;
                    let (sin, cos) = directions[bin];
                    let rho = x as f32 * cos + y as f32 * sin;
                    votes[bin * rho_bins + (rho.round() + diagonal as f32) as usize] += strength;
                }
            }
        }

        let threshold = 0.12 * self.width.min(self.height) as f32;
        let mut candidates: Vec<(f32, usize, usize)> = votes
            .iter()
            .enumerate()
            .filter(|(_, vote)| **vote >= threshold)
            .map(|(index, vote)| (*vote, index / rho_bins, index % rho_bins))
            .collect();
        candidates.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        let mut lines: Vec<Line> = Vec::new();
        let center = (self.width as f32 / 2.0, self.height as f32 / 2.0);
        for (_, angle_bin, rho_bin) in candidates {
            let line = Line::new(bin_angle(angle_bin), rho_bin as f32 - diagonal as f32);
            // Compare distances at the middle of the image, where a small turn moves a line least.
            let offset = |line: &Line| line.rho - center.0 * line.cos - center.1 * line.sin;
            let duplicate = lines.iter().any(|kept| {
                let flipped = (kept.angle - line.angle).abs() > FRAC_PI_2;
                let kept_offset = if flipped { -offset(kept) } else { offset(kept) };
                angle_between(kept.angle, line.angle) < 0.07
                    && (kept_offset - offset(&line)).abs() < 4.0
            });
            if !duplicate {
                lines.push(line);
                if lines.len() == MAX_LINES {
                    break;
                }
            }
        }
        lines
    }

    /// Share of the segment from `from` to `to` that runs along an edge.
    fn support(&self, from: Point, to: Point) -> f32 {
        let length = from.distance(to);
        let (nx, ny) = ((from.y - to.y) / length, (to.x - from.x) / length);
        let across = ny.atan2(nx).rem_euclid(PI);
        let samples = (length / 3.0).ceil().max(1.0) as usize;
        let hits = (0..samples)
            .filter(|&sample| {
                let t = (sample as f32 + 0.5) / samples as f32;
                let (x, y) = (from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
                [0.0f32, 1.0, -1.0, 2.0, -2.0].iter().any(|&step| {
                    let (px, py) = ((x + nx * step).round(), (y + ny * step).round());
                    if px < 0.0 || py < 0.0 || px >= self.width as f32 || py >= self.height as f32 {
                        return false;
                    }
                    let index = py as usize * self.width + px as usize;
                    self.strength[index] > 0.0 && angle_between(self.angle[index], across) < 0.3
                })
            })
            .count();
        hits as f32 / samples as f32
    }
}

/// The four lines that best enclose a page. Large outlines win over ones inside them, such as a
/// table on the page, as long as their sides are visible.
fn best_outline(image: &RgbImage, edges: &Edges, lines: &[Line]) -> Option<Quad> {
    let (width, height) = (edges.width as f32, edges.height as f32);
    let mut pairs = Vec::new();
    for (index, &a) in lines.iter().enumerate() {
        for &b in &lines[index + 1..] {
            if angle_between(a.angle, b.angle) < 0.6 {
                pairs.push((a, b));
            }
        }
    }
    let mut best: Option<(f32, Quad)> = None;
    for (index, &(a, b)) in pairs.iter().enumerate() {
        for &(c, d) in &pairs[index + 1..] {
            if angle_between(a.angle, c.angle) < 0.8 {
                continue;
            }
            let corners = [(a, c), (a, d), (b, d), (b, c)].map(|(p, q)| p.intersection(q));
            let [Some(p0), Some(p1), Some(p2), Some(p3)] = corners else {
                continue;
            };
            let quad = [p0, p1, p2, p3];
            let margin = 0.02 * width.max(height);
            if quad.iter().any(|corner| {
                corner.x < -margin
                    || corner.y < -margin
                    || corner.x > width + margin
                    || corner.y > height + margin
            }) {
                continue;
            }
            let Some(quad) = clockwise_from_top_left(quad) else {
                continue;
            };
            let area = area(&quad) / (width * height);
            if area < MIN_AREA || !has_page_angles(&quad) {
                continue;
            }
            let size = area.sqrt();
            if best.is_some_and(|(score, _)| size <= score) {
                continue;
            }
            let support: Vec<f32> = (0..4)
                .map(|side| edges.support(quad[side], quad[(side + 1) % 4]))
                .collect();
            let weakest = support.iter().copied().fold(1.0, f32::min);
            let mean = support.iter().sum::<f32>() / 4.0;
            if weakest < MIN_SIDE_SUPPORT || mean < MIN_OUTLINE_SUPPORT {
                continue;
            }
            let score = size * mean * (0.5 + 0.5 * weakest);
            if best.is_none_or(|(top, _)| score > top) && stands_out(image, &quad) {
                best = Some((score, quad));
            }
        }
    }
    best.map(|(_, quad)| {
        quad.map(|corner| Point {
            x: corner.x.clamp(0.0, width - 1.0),
            y: corner.y.clamp(0.0, height - 1.0),
        })
    })
}

/// Whether the inside of the outline differs from the outside along at least three sides. Ruled
/// lines and table borders have the same paper on both sides.
fn stands_out(image: &RgbImage, quad: &Quad) -> bool {
    const SAMPLES: usize = 40;
    let contrasting = (0..4)
        .filter(|&side| {
            let (from, to) = (quad[side], quad[(side + 1) % 4]);
            let length = from.distance(to);
            let (nx, ny) = ((from.y - to.y) / length, (to.x - from.x) / length);
            // A page often reaches almost to the rim of the photo; what is there stands for what lies beyond.
            let pixel = |t: f32, distance: f32| {
                let x = from.x + (to.x - from.x) * t + nx * distance;
                let y = from.y + (to.y - from.y) * t + ny * distance;
                image.get_pixel(
                    x.round().clamp(0.0, image.width() as f32 - 1.0) as u32,
                    y.round().clamp(0.0, image.height() as f32 - 1.0) as u32,
                )
            };
            // The middle value, so text that touches part of the side does not count.
            let difference = |channel: usize, distance: f32| {
                let mut differences = [0.0f32; SAMPLES];
                for (sample, difference) in differences.iter_mut().enumerate() {
                    let t = (sample as f32 + 0.5) / SAMPLES as f32;
                    let (inside, outside) = (pixel(t, distance), pixel(t, -distance));
                    *difference = f32::from(inside.0[channel]) - f32::from(outside.0[channel]);
                }
                differences.sort_unstable_by(f32::total_cmp);
                differences[SAMPLES / 2]
            };
            // At two distances, because a ruled line can sit at one of them but not at both.
            (0..3).any(|channel| {
                let (near, far) = (difference(channel, 4.0), difference(channel, 9.0));
                near.abs().min(far.abs()) >= MIN_CONTRAST && near.signum() == far.signum()
            })
        })
        .count();
    contrasting >= 3
}

/// Orders corners clockwise on screen, starting from the top left. `None` if they are not convex.
fn clockwise_from_top_left(quad: Quad) -> Option<Quad> {
    let center = Point {
        x: quad.iter().map(|p| p.x).sum::<f32>() / 4.0,
        y: quad.iter().map(|p| p.y).sum::<f32>() / 4.0,
    };
    let mut ordered = quad;
    ordered.sort_by(|a, b| {
        let angle = |p: &Point| (p.y - center.y).atan2(p.x - center.x);
        angle(a).total_cmp(&angle(b))
    });
    let first = (0..4)
        .min_by(|&a, &b| (ordered[a].x + ordered[a].y).total_cmp(&(ordered[b].x + ordered[b].y)))?;
    ordered.rotate_left(first);
    is_convex(&ordered).then_some(ordered)
}

/// Whether the corners, taken in order, turn the same way (clockwise on screen) at every corner.
pub(crate) fn is_convex(quad: &Quad) -> bool {
    (0..4).all(|index| {
        let (a, b, c) = (quad[index], quad[(index + 1) % 4], quad[(index + 2) % 4]);
        (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x) > 0.0
    })
}

pub(crate) fn area(quad: &Quad) -> f32 {
    (0..4)
        .map(|index| {
            let (a, b) = (quad[index], quad[(index + 1) % 4]);
            a.x * b.y - b.x * a.y
        })
        .sum::<f32>()
        .abs()
        / 2.0
}

/// A page seen at a usable angle keeps its corners between 50 and 130 degrees.
fn has_page_angles(quad: &Quad) -> bool {
    (0..4).all(|index| {
        let (before, here, after) = (quad[(index + 3) % 4], quad[index], quad[(index + 1) % 4]);
        let (ax, ay) = (before.x - here.x, before.y - here.y);
        let (bx, by) = (after.x - here.x, after.y - here.y);
        let cos = (ax * bx + ay * by) / (ax.hypot(ay) * bx.hypot(by));
        cos.abs() < 0.643
    })
}

/// Moves each side onto the strongest edge within `reach` pixels of it, at full resolution.
fn refine(photo: &RgbImage, quad: Quad, reach: f32) -> Quad {
    let sides: Vec<Option<Line>> = (0..4)
        .map(|side| refine_side(photo, quad[side], quad[(side + 1) % 4], reach))
        .collect();
    let mut refined = quad;
    for corner in 0..4 {
        let (Some(before), Some(after)) = (sides[(corner + 3) % 4], sides[corner]) else {
            continue;
        };
        if let Some(point) = before.intersection(after)
            && point.distance(quad[corner]) < 2.0 * reach
        {
            refined[corner] = Point {
                x: point.x.clamp(0.0, photo.width() as f32),
                y: point.y.clamp(0.0, photo.height() as f32),
            };
        }
    }
    if is_convex(&refined) { refined } else { quad }
}

fn refine_side(photo: &RgbImage, from: Point, to: Point, reach: f32) -> Option<Line> {
    const SAMPLES: usize = 60;
    let length = from.distance(to);
    let (nx, ny) = ((from.y - to.y) / length, (to.x - from.x) / length);
    let pixel = |x: f32, y: f32| {
        (x >= 0.0 && y >= 0.0 && x < photo.width() as f32 && y < photo.height() as f32)
            .then(|| photo.get_pixel(x as u32, y as u32).0)
    };
    // Offsets from the rough side to the strongest step, as (position along the side, offset).
    let mut offsets: Vec<(f32, f32)> = (0..SAMPLES)
        .filter_map(|sample| {
            // Corners are often bent or shaded, so stay clear of them.
            let t = 0.05 + 0.9 * sample as f32 / (SAMPLES - 1) as f32;
            let (x, y) = (from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
            let steps = reach.ceil() as i32;
            let (step, offset) = (-steps..=steps)
                .filter_map(|offset| {
                    let offset = offset as f32;
                    let average = |sign: f32| {
                        let mut sum = [0.0f32; 3];
                        for distance in [1.0, 2.0] {
                            let shift = offset + sign * distance;
                            let color = pixel(x + nx * shift, y + ny * shift)?;
                            for channel in 0..3 {
                                sum[channel] += f32::from(color[channel]) / 2.0;
                            }
                        }
                        Some(sum)
                    };
                    let (inside, outside) = (average(1.0)?, average(-1.0)?);
                    let step = (0..3)
                        .map(|channel| (inside[channel] - outside[channel]).abs())
                        .fold(0.0, f32::max);
                    Some((step, offset))
                })
                .max_by(|a, b| a.0.total_cmp(&b.0))?;
            (step >= MIN_STEP * 2.0).then_some((t, offset))
        })
        .collect();

    // Fit a straight line, then drop the points it misses and fit again.
    let mut fit = (0.0, 0.0);
    for tolerance in [reach / 2.0, reach / 4.0, 1.5] {
        if offsets.len() < SAMPLES / 4 {
            return None;
        }
        fit = fit_line(&offsets)?;
        offsets.retain(|&(t, offset)| (fit.0 + fit.1 * t - offset).abs() <= tolerance);
    }
    if offsets.len() >= SAMPLES / 4 {
        fit = fit_line(&offsets)?;
    }
    let start = Point {
        x: from.x + nx * fit.0,
        y: from.y + ny * fit.0,
    };
    let end = Point {
        x: to.x + nx * (fit.0 + fit.1),
        y: to.y + ny * (fit.0 + fit.1),
    };
    let angle = (end.x - start.x).atan2(start.y - end.y);
    let (sin, cos) = angle.sin_cos();
    Some(Line::new(angle, start.x * cos + start.y * sin))
}

/// Least squares `offset = intercept + slope * t`.
fn fit_line(points: &[(f32, f32)]) -> Option<(f32, f32)> {
    let count = points.len() as f32;
    let mean_t = points.iter().map(|p| p.0).sum::<f32>() / count;
    let mean_offset = points.iter().map(|p| p.1).sum::<f32>() / count;
    let spread: f32 = points.iter().map(|p| (p.0 - mean_t).powi(2)).sum();
    if spread < 1e-6 {
        return None;
    }
    let slope = points
        .iter()
        .map(|p| (p.0 - mean_t) * (p.1 - mean_offset))
        .sum::<f32>()
        / spread;
    Some((mean_offset - slope * mean_t, slope))
}
