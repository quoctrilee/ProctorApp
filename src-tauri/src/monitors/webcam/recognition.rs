//! Per-frame contract from models/recognition.py. No camera, UI or global state.
use super::native::{self, Frame};
use anyhow::{ensure, Result};
use serde::Serialize;

pub const COUNT: usize = 8400;
const SIDE: usize = 640;
type Point = [f64; 2];
type Points = [Point; 6];
type Rect = [f64; 4];

#[derive(Serialize, Debug)]
pub struct Face {
    rect: Rect,
    score: f64,
    kpts: Points,
}

#[derive(Serialize, Debug)]
pub struct Object {
    class_id: usize,
    name: String,
    score: f64,
    rect: Rect,
}

#[derive(Serialize, Debug)]
pub struct FrameResult {
    pub frame_id: u64,
    width: i32,
    height: i32,
    face_count: usize,
    faces: Vec<Face>,
    yaw: Option<f64>,
    pitch: Option<f64>,
    nose_offset: Option<f64>,
    vertical_offset: Option<f64>,
    objects_scanned: bool,
    objects: Vec<Object>,
}

impl FrameResult {
    pub(super) fn head_sample(&self) -> [Option<f64>; 4] {
        [self.yaw, self.pitch, self.nose_offset, self.vertical_offset]
    }

    pub fn face_count(&self) -> usize {
        self.face_count
    }

    pub(super) fn risk_signals(&self) -> [bool; 5] {
        let count = |class| self.objects.iter().filter(|o| o.class_id == class).count();
        let people = count(0);
        [self.has_phone(), people >= 2, count(63) > 0, count(73) > 0, people == 0]
    }

    pub fn has_phone(&self) -> bool {
        self.objects_scanned && self.objects.iter().any(|object| object.class_id == 67)
    }
}

pub struct Transform {
    w: i32,
    h: i32,
    scale: f64,
    nw: usize,
    nh: usize,
    x: usize,
    y: usize,
}

impl Transform {
    pub fn new(w: i32, h: i32) -> Self {
        let scale = SIDE as f64 / w.max(h) as f64;
        let dim = |v: i32| ((v as f64 * scale).round_ties_even() as usize).max(1);
        let (nw, nh) = (dim(w), dim(h));
        Self {
            w,
            h,
            scale,
            nw,
            nh,
            x: (SIDE - nw) / 2,
            y: (SIDE - nh) / 2,
        }
    }

    pub fn input(&self, frame: &Frame, flip: bool) -> Result<Vec<f32>> {
        let resized = frame.resize(self.nw, self.nh, flip)?;
        let mut blob = vec![114.0 / 255.0; 3 * SIDE * SIDE];
        for (row, line) in resized.chunks_exact(3 * self.nw).enumerate() {
            let start = (self.y + row) * SIDE + self.x;
            for (col, pixel) in line.chunks_exact(3).enumerate() {
                for c in 0..3 {
                    blob[c * SIDE * SIDE + start + col] = pixel[c] as f32 / 255.;
                }
            }
        }
        Ok(blob)
    }

    fn pixel(&self, x: f64, y: f64) -> Point {
        [
            (x - self.x as f64) / self.scale,
            (y - self.y as f64) / self.scale,
        ]
    }

    fn clip(&self, [x, y]: Point) -> Point {
        [
            x.clamp(0., (self.w - 1) as f64),
            y.clamp(0., (self.h - 1) as f64),
        ]
    }

    fn norm(&self, point: Point) -> Point {
        let [x, y] = self.clip(point);
        [x / self.w as f64, y / self.h as f64]
    }

    fn rect(&self, [l, t, r, b]: Rect) -> Rect {
        let [x, y] = self.norm([l, t]);
        let [u, v] = self.norm([r, b]);
        [x, y, u, v]
    }
}

fn iou(a: Rect, b: Rect) -> f64 {
    let area = |r: Rect| (r[2] - r[0]) * (r[3] - r[1]);
    let inter =
        (a[2].min(b[2]) - a[0].max(b[0])).max(0.) * (a[3].min(b[3]) - a[1].max(b[1])).max(0.);
    inter / (area(a) + area(b) - inter)
}

struct Candidate {
    index: usize,
    rect: Rect,
    score: f32,
    class: usize,
}

// NMS is performed in padded image space, before rounding or clipping.
fn decode(raw: &[f32], tr: &Transform, is_face: bool) -> Result<Vec<Candidate>> {
    let channels = if is_face { 17 } else { 84 };
    ensure!(raw.len() == channels * COUNT, "invalid output size");
    let mut candidates = Vec::new();
    for i in 0..COUNT {
        let at = |c: usize| raw[c * COUNT + i];
        let (w, h) = (at(2), at(3));
        if w <= 0. || h <= 0. || !w.is_finite() || !h.is_finite() {
            continue;
        }
        let (class, score) = if is_face {
            if at(4) < 0.25 {
                continue;
            }
            (0, at(4))
        } else {
            let mut best = 0;
            for k in 1..80 {
                if at(4 + k) > at(4 + best) {
                    best = k;
                }
            }
            let score = at(4 + best);
            if !matches!(best, 0 | 67 | 73 | 63) || score < if best == 67 { 0.20 } else { 0.35 } {
                continue;
            }
            (best, score)
        };
        if !(0..channels).all(|c| at(c).is_finite()) {
            continue;
        }
        let (x, y) = (at(0) - w / 2., at(1) - h / 2.);
        let rect = [x, y, x + w, y + h].map(f64::from);
        candidates.push(Candidate {
            index: i,
            rect,
            score,
            class,
        });
    }
    candidates.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<Candidate> = Vec::new();
    let limit = if is_face { 0.70 } else { 0.50 };
    for candidate in candidates {
        if kept
            .iter()
            .all(|p| p.class != candidate.class || iou(candidate.rect, p.rect) <= limit)
        {
            kept.push(candidate);
        }
    }
    kept.retain_mut(|p| {
        let [l, t, r, b] = p.rect;
        let [x, y] = tr.clip(tr.pixel(l, t));
        let [u, v] = tr.clip(tr.pixel(r, b));
        p.rect = [x, y, u, v].map(if is_face {
            f64::trunc
        } else {
            f64::round_ties_even
        });
        p.rect[2] > p.rect[0] && p.rect[3] > p.rect[1]
    });
    Ok(kept)
}

pub fn faces(raw: &[f32], tr: &Transform, flipped: bool) -> Result<Vec<Face>> {
    let mut faces = Vec::new();
    for candidate in decode(raw, tr, true)? {
        let at = |c: usize| raw[c * COUNT + candidate.index] as f64;
        let mut rect = candidate.rect;
        let mut kpts: Points = std::array::from_fn(|j| tr.pixel(at(5 + 2 * j), at(6 + 2 * j)));
        if flipped {
            let right = (tr.w - 1) as f64;
            rect = [right - rect[2], rect[1], right - rect[0], rect[3]];
            kpts = [0, 1, 3, 2, 5, 4].map(|j| [right - kpts[j][0], kpts[j][1]]);
        }
        faces.push(Face {
            rect,
            score: candidate.score as f64,
            kpts,
        });
    }
    Ok(faces)
}

pub fn objects(raw: &[f32], tr: &Transform, labels: &[String]) -> Result<Vec<Object>> {
    let mut found = Vec::new();
    let mut candidates = decode(raw, tr, false)?;
    candidates.sort_by_key(|c| [0, 67, 73, 63].iter().position(|&id| id == c.class));
    for c in candidates {
        found.push(Object {
            class_id: c.class,
            name: labels
                .get(c.class)
                .ok_or_else(|| anyhow::anyhow!("missing class label"))?
                .clone(),
            score: c.score as f64,
            rect: tr.rect(c.rect),
        });
    }
    Ok(found)
}

fn merge(mut original: Vec<Face>, mut other: Vec<Face>, tr: &Transform) -> Vec<Face> {
    if original.is_empty() {
        return other;
    }
    for face in &mut original {
        let best = other
            .iter()
            .enumerate()
            .map(|(i, b)| (i, iou(face.rect, b.rect)))
            .filter(|(_, iou)| *iou >= 0.6)
            .max_by(|a, b| a.1.total_cmp(&b.1));
        let Some((index, _)) = best else { continue };
        let flipped = other.remove(index);
        let fused = std::array::from_fn(|i| {
            std::array::from_fn(|j| (face.kpts[i][j] + flipped.kpts[i][j]) / 2.)
        });
        let valid = |points| native::pose(points, tr.w, tr.h).is_some();
        if valid(&fused) {
            face.kpts = fused;
            face.score = (face.score + flipped.score) / 2.;
        } else if !valid(&face.kpts) && valid(&flipped.kpts) {
            *face = flipped;
        }
    }
    original
}

fn offsets([nose, chin, left, right, ml, mr]: Points) -> (Option<f64>, Option<f64>) {
    let (dx, dy) = (right[0] - left[0], right[1] - left[1]);
    let span = dx.hypot(dy);
    if span < 30. || dx <= 0. || mr[0] <= ml[0] {
        return (None, None);
    }
    let mid = |a: Point, b: Point| [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.];
    let [x, y] = mid(left, right);
    let down = |p: Point| (-(p[0] - x) * dy + (p[1] - y) * dx) / span;
    let n = down(nose);
    let value = 100. * ((nose[0] - x) * dx + (nose[1] - y) * dy) / (span * span);
    let horizontal = (0. < n && n < down(chin) && value.abs() < 110.).then_some(value);
    let height = down(mid(ml, mr));
    let vertical = if height > 16f64.max(0.22 * span) && height < (1.6 * span).min(down(chin)) {
        let value = -100. * n / height;
        (value > -130. && value < 35.).then_some(value)
    } else {
        None
    };
    (horizontal, vertical)
}

pub fn combine(
    id: u64,
    tr: &Transform,
    first: Vec<Face>,
    flipped: Vec<Face>,
    objects: Option<Vec<Object>>,
) -> FrameResult {
    let mut faces = merge(first, flipped, tr);
    let mut yaw = None;
    let mut pitch = None;
    let mut nose_offset = None;
    let mut vertical_offset = None;
    if let [face] = faces.as_slice() {
        if let Some([y, p]) = native::pose(&face.kpts, tr.w, tr.h) {
            yaw = Some(y);
            pitch = Some(p);
        }
        (nose_offset, vertical_offset) = offsets(face.kpts);
    }
    for face in &mut faces {
        face.rect = tr.rect(face.rect);
        face.kpts = face.kpts.map(|p| tr.norm(p));
    }
    FrameResult {
        frame_id: id,
        width: tr.w,
        height: tr.h,
        face_count: faces.len(),
        faces,
        yaw,
        pitch,
        nose_offset,
        vertical_offset,
        objects_scanned: objects.is_some(),
        objects: objects.unwrap_or_default(),
    }
}
