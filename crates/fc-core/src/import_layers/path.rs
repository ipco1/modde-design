//! SVG path data (`d="M10 10 C…"`) to pen-path points (C12.1).
//!
//! [`parse`] reads path data into absolute segments (lines and cubic beziers: quadratics, arcs, `H`, `V`, `S` and `T`
//! are turned into those). [`contours`] applies a transform and cuts the path into contours. [`fit`] makes a contour's
//! [`PathPoint`]s.
//!
//! A pen point has one handle, mirrored on the other side (a smooth point). An SVG curve can have two different
//! handles at an anchor, and a line can meet a curve there. The fit keeps what it can: a smooth anchor gets the average
//! of its two handles, a corner (a line next to a curve, or a turn of more than [`SMOOTH_LIMIT_DEGREES`]) gets none, and a
//! curve that the points can't draw within [`FIT_TOLERANCE`] of the shape's size is split in two, up to
//! [`MAX_SPLIT_ROUNDS`] times. ponytail: a curve that still misses after that stays a little off; independent handles
//! (web-cut's C4.1) are the real fix.
//!
//! The input is outside data: every count is capped ([`MAX_SEGMENTS`], [`MAX_FIT_PIECES`]) and nothing panics.

use crate::math::{V2, v2};
use crate::model::PathPoint;

/// Most segments one `d` attribute is read to.
pub const MAX_SEGMENTS: usize = 60_000;
/// Most pieces a contour has while it is being fitted.
const MAX_FIT_PIECES: usize = 6_000;
/// A turn bigger than this between the two handles of an anchor makes it a corner.
const SMOOTH_LIMIT_DEGREES: f32 = 12.0;
/// How far, as a share of the shape's diagonal, a fitted curve may stray from the real one.
const FIT_TOLERANCE: f32 = 0.004;
/// A curve is split at most this many times to fit better.
const MAX_SPLIT_ROUNDS: usize = 3;
/// Most contours looked at for holes in one path.
const MAX_CONTOURS_FOR_HOLES: usize = 200;
/// Steps a curve is flattened to when a contour with holes is joined into one polygon.
const FLATTEN_STEPS: usize = 12;

/// One absolute path segment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    Move(V2),
    Line(V2),
    Cubic(V2, V2, V2),
    Close,
}

/// A 2D transform: `x' = a x + c y + e`, `y' = b x + d y + f`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub e: f32,
    pub f: f32,
}

impl Matrix {
    pub const IDENTITY: Matrix = Matrix { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };

    pub fn translate(x: f32, y: f32) -> Matrix {
        Matrix { e: x, f: y, ..Matrix::IDENTITY }
    }

    pub fn scale(x: f32, y: f32) -> Matrix {
        Matrix { a: x, d: y, ..Matrix::IDENTITY }
    }

    /// `self` applied after `other` (`self * other`): a point goes through `other` first.
    pub fn after(self, other: Matrix) -> Matrix {
        Matrix {
            a: self.a * other.a + self.c * other.b,
            b: self.b * other.a + self.d * other.b,
            c: self.a * other.c + self.c * other.d,
            d: self.b * other.c + self.d * other.d,
            e: self.a * other.e + self.c * other.f + self.e,
            f: self.b * other.e + self.d * other.f + self.f,
        }
    }

    pub fn apply(&self, point: V2) -> V2 {
        v2(self.a * point.x + self.c * point.y + self.e, self.b * point.x + self.d * point.y + self.f)
    }

    /// No rotation or skew: a rectangle stays a rectangle.
    pub fn is_axis_aligned(&self) -> bool {
        self.b.abs() < 1e-4 && self.c.abs() < 1e-4
    }

    /// How much lengths scale on average (the square root of the area scale).
    pub fn mean_scale(&self) -> f32 {
        (self.a * self.d - self.b * self.c).abs().sqrt()
    }

    pub fn is_finite(&self) -> bool {
        [self.a, self.b, self.c, self.d, self.e, self.f].iter().all(|value| value.is_finite())
    }
}

/// `translate(10 20) rotate(45) scale(2)`, `matrix(a b c d e f)`, `skewX(10)`: the transform a `transform` attribute
/// says. `None` when it can't be read.
pub fn parse_transform(text: &str) -> Option<Matrix> {
    let mut matrix = Matrix::IDENTITY;
    let mut rest = text.trim();
    while !rest.is_empty() {
        let open = rest.find('(')?;
        let close = rest.find(')')?;
        if close < open {
            return None;
        }
        let name = rest[..open].trim().trim_start_matches(',').trim();
        let numbers: Vec<f32> = rest[open + 1..close]
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|part| !part.is_empty())
            .map(|part| part.parse::<f32>().ok().filter(|number| number.is_finite()))
            .collect::<Option<Vec<f32>>>()?;
        let step = match (name, numbers.as_slice()) {
            ("translate", [x]) => Matrix::translate(*x, 0.0),
            ("translate", [x, y]) => Matrix::translate(*x, *y),
            ("scale", [s]) => Matrix::scale(*s, *s),
            ("scale", [x, y]) => Matrix::scale(*x, *y),
            ("rotate", [angle]) => rotation(*angle),
            ("rotate", [angle, cx, cy]) => {
                Matrix::translate(*cx, *cy).after(rotation(*angle)).after(Matrix::translate(-cx, -cy))
            }
            ("skewX", [angle]) => Matrix { c: angle.to_radians().tan(), ..Matrix::IDENTITY },
            ("skewY", [angle]) => Matrix { b: angle.to_radians().tan(), ..Matrix::IDENTITY },
            ("matrix", [a, b, c, d, e, f]) => Matrix { a: *a, b: *b, c: *c, d: *d, e: *e, f: *f },
            _ => return None,
        };
        // Each transform in the list applies inside the ones before it.
        matrix = matrix.after(step);
        rest = rest[close + 1..].trim_start().trim_start_matches(',').trim_start();
    }
    matrix.is_finite().then_some(matrix)
}

fn rotation(degrees: f32) -> Matrix {
    let (sin, cos) = degrees.to_radians().sin_cos();
    Matrix { a: cos, b: sin, c: -sin, d: cos, e: 0.0, f: 0.0 }
}

struct Scanner<'a> {
    bytes: &'a [u8],
    text: &'a str,
    position: usize,
}

impl Scanner<'_> {
    fn skip_separators(&mut self) {
        while self.position < self.bytes.len() && (self.bytes[self.position].is_ascii_whitespace() || self.bytes[self.position] == b',') {
            self.position += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_separators();
        self.bytes.get(self.position).copied()
    }

    fn has_number(&mut self) -> bool {
        matches!(self.peek(), Some(b'0'..=b'9' | b'.' | b'-' | b'+'))
    }

    fn number(&mut self) -> Option<f32> {
        self.skip_separators();
        let start = self.position;
        let mut at = start;
        if matches!(self.bytes.get(at), Some(b'+' | b'-')) {
            at += 1;
        }
        let mut digits = 0;
        while self.bytes.get(at).is_some_and(u8::is_ascii_digit) {
            at += 1;
            digits += 1;
        }
        if self.bytes.get(at) == Some(&b'.') {
            at += 1;
            while self.bytes.get(at).is_some_and(u8::is_ascii_digit) {
                at += 1;
                digits += 1;
            }
        }
        if digits == 0 {
            return None;
        }
        if matches!(self.bytes.get(at), Some(b'e' | b'E')) {
            let mut exponent = at + 1;
            if matches!(self.bytes.get(exponent), Some(b'+' | b'-')) {
                exponent += 1;
            }
            if self.bytes.get(exponent).is_some_and(u8::is_ascii_digit) {
                while self.bytes.get(exponent).is_some_and(u8::is_ascii_digit) {
                    exponent += 1;
                }
                at = exponent;
            }
        }
        let value: f32 = self.text[start..at].parse().ok()?;
        self.position = at;
        value.is_finite().then_some(value)
    }

    /// An arc flag: one `0` or `1`, with no separator needed after it.
    fn flag(&mut self) -> Option<bool> {
        self.skip_separators();
        let flag = match self.bytes.get(self.position)? {
            b'0' => false,
            b'1' => true,
            _ => return None,
        };
        self.position += 1;
        Some(flag)
    }

    fn pair(&mut self) -> Option<V2> {
        let x = self.number()?;
        let y = self.number()?;
        Some(v2(x, y))
    }
}

/// Reads path data. What can't be read ends the path there (SVG draws the part before an error).
pub fn parse(data: &str) -> Vec<Segment> {
    let mut scanner = Scanner { bytes: data.as_bytes(), text: data, position: 0 };
    let mut segments: Vec<Segment> = Vec::new();
    let mut current = V2::ZERO;
    let mut start = V2::ZERO;
    let mut last_cubic_control: Option<V2> = None;
    let mut last_quad_control: Option<V2> = None;
    let mut command = b' ';
    loop {
        if segments.len() >= MAX_SEGMENTS {
            break;
        }
        let Some(next) = scanner.peek() else { break };
        if next.is_ascii_alphabetic() {
            command = next;
            scanner.position += 1;
        } else if !scanner.has_number() || command == b' ' || matches!(command, b'Z' | b'z') {
            break;
        }
        let is_relative = command.is_ascii_lowercase();
        let origin = if is_relative { current } else { V2::ZERO };
        let step = (|| -> Option<()> {
            match command.to_ascii_uppercase() {
                b'M' => {
                    let to = scanner.pair()? + origin;
                    segments.push(Segment::Move(to));
                    current = to;
                    start = to;
                    // More pairs after a move are lines.
                    command = if is_relative { b'l' } else { b'L' };
                    last_cubic_control = None;
                    last_quad_control = None;
                }
                b'L' => {
                    let to = scanner.pair()? + origin;
                    segments.push(Segment::Line(to));
                    current = to;
                    last_cubic_control = None;
                    last_quad_control = None;
                }
                b'H' => {
                    let x = scanner.number()?;
                    let to = v2(if is_relative { current.x + x } else { x }, current.y);
                    segments.push(Segment::Line(to));
                    current = to;
                    last_cubic_control = None;
                    last_quad_control = None;
                }
                b'V' => {
                    let y = scanner.number()?;
                    let to = v2(current.x, if is_relative { current.y + y } else { y });
                    segments.push(Segment::Line(to));
                    current = to;
                    last_cubic_control = None;
                    last_quad_control = None;
                }
                b'C' => {
                    let first = scanner.pair()? + origin;
                    let second = scanner.pair()? + origin;
                    let to = scanner.pair()? + origin;
                    segments.push(Segment::Cubic(first, second, to));
                    current = to;
                    last_cubic_control = Some(second);
                    last_quad_control = None;
                }
                b'S' => {
                    let second = scanner.pair()? + origin;
                    let to = scanner.pair()? + origin;
                    let first = match last_cubic_control {
                        Some(control) => current * 2.0 - control,
                        None => current,
                    };
                    segments.push(Segment::Cubic(first, second, to));
                    current = to;
                    last_cubic_control = Some(second);
                    last_quad_control = None;
                }
                b'Q' => {
                    let control = scanner.pair()? + origin;
                    let to = scanner.pair()? + origin;
                    segments.push(quadratic(current, control, to));
                    current = to;
                    last_quad_control = Some(control);
                    last_cubic_control = None;
                }
                b'T' => {
                    let to = scanner.pair()? + origin;
                    let control = match last_quad_control {
                        Some(control) => current * 2.0 - control,
                        None => current,
                    };
                    segments.push(quadratic(current, control, to));
                    current = to;
                    last_quad_control = Some(control);
                    last_cubic_control = None;
                }
                b'A' => {
                    let rx = scanner.number()?;
                    let ry = scanner.number()?;
                    let rotation = scanner.number()?;
                    let is_large = scanner.flag()?;
                    let is_sweep = scanner.flag()?;
                    let to = scanner.pair()? + origin;
                    arc(current, rx, ry, rotation, is_large, is_sweep, to, &mut segments);
                    current = to;
                    last_cubic_control = None;
                    last_quad_control = None;
                }
                b'Z' => {
                    segments.push(Segment::Close);
                    current = start;
                    last_cubic_control = None;
                    last_quad_control = None;
                }
                _ => return None,
            }
            Some(())
        })();
        if step.is_none() {
            break;
        }
    }
    segments
}

fn quadratic(from: V2, control: V2, to: V2) -> Segment {
    Segment::Cubic(from + (control - from) * (2.0 / 3.0), to + (control - to) * (2.0 / 3.0), to)
}

/// An elliptical arc as cubic beziers, at most a quarter turn each (SVG implementation notes, F.6).
#[allow(clippy::too_many_arguments)]
fn arc(from: V2, rx: f32, ry: f32, rotation_degrees: f32, is_large: bool, is_sweep: bool, to: V2, out: &mut Vec<Segment>) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if from == to {
        return;
    }
    if rx < 1e-6 || ry < 1e-6 {
        out.push(Segment::Line(to));
        return;
    }
    let (sin, cos) = rotation_degrees.to_radians().sin_cos();
    let half = (from - to) * 0.5;
    let x1 = cos * half.x + sin * half.y;
    let y1 = -sin * half.x + cos * half.y;
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lambda > 1.0 {
        let root = lambda.sqrt();
        rx *= root;
        ry *= root;
    }
    let numerator = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let denominator = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let sign = if is_large == is_sweep { -1.0 } else { 1.0 };
    let factor = if denominator.abs() < 1e-9 { 0.0 } else { sign * (numerator / denominator).max(0.0).sqrt() };
    let cx1 = factor * rx * y1 / ry;
    let cy1 = -factor * ry * x1 / rx;
    let mid = (from + to) * 0.5;
    let center = v2(cos * cx1 - sin * cy1 + mid.x, sin * cx1 + cos * cy1 + mid.y);
    let angle_of = |x: f32, y: f32| y.atan2(x);
    let start_angle = angle_of((x1 - cx1) / rx, (y1 - cy1) / ry);
    let end_angle = angle_of((-x1 - cx1) / rx, (-y1 - cy1) / ry);
    let mut sweep = end_angle - start_angle;
    if is_sweep && sweep < 0.0 {
        sweep += std::f32::consts::TAU;
    } else if !is_sweep && sweep > 0.0 {
        sweep -= std::f32::consts::TAU;
    }
    let pieces = (sweep.abs() / std::f32::consts::FRAC_PI_2).ceil().clamp(1.0, 4.0) as usize;
    let step = sweep / pieces as f32;
    let handle = 4.0 / 3.0 * (step / 4.0).tan();
    let point_at = |angle: f32| {
        let (s, c) = angle.sin_cos();
        let local = v2(rx * c, ry * s);
        v2(cos * local.x - sin * local.y + center.x, sin * local.x + cos * local.y + center.y)
    };
    let derivative_at = |angle: f32| {
        let (s, c) = angle.sin_cos();
        let local = v2(-rx * s, ry * c);
        v2(cos * local.x - sin * local.y, sin * local.x + cos * local.y)
    };
    for piece in 0..pieces {
        let a0 = start_angle + step * piece as f32;
        let a1 = a0 + step;
        let p0 = point_at(a0);
        let p3 = if piece + 1 == pieces { to } else { point_at(a1) };
        out.push(Segment::Cubic(p0 + derivative_at(a0) * handle, p3 - derivative_at(a1) * handle, p3));
    }
}

/// A piece of a contour while it is fitted: a line or a cubic from `from` to `to`.
#[derive(Clone, Copy, Debug)]
struct Piece {
    from: V2,
    first: V2,
    second: V2,
    to: V2,
    is_line: bool,
}

/// A subpath after the transform: pieces end to end, closed or open.
#[derive(Clone, Debug)]
pub struct Contour {
    pieces: Vec<Piece>,
    pub is_closed: bool,
}

/// The contours of `segments`, with `matrix` applied. A subpath with fewer than two points is left out.
pub fn contours(segments: &[Segment], matrix: &Matrix) -> Vec<Contour> {
    let mut found: Vec<Contour> = Vec::new();
    let mut pieces: Vec<Piece> = Vec::new();
    let mut start = V2::ZERO;
    let mut current = V2::ZERO;
    let flush = |pieces: &mut Vec<Piece>, is_closed: bool, found: &mut Vec<Contour>| {
        if !pieces.is_empty() {
            found.push(Contour { pieces: std::mem::take(pieces), is_closed });
        }
    };
    for segment in segments {
        match *segment {
            Segment::Move(to) => {
                flush(&mut pieces, false, &mut found);
                start = matrix.apply(to);
                current = start;
            }
            Segment::Line(to) => {
                let to = matrix.apply(to);
                pieces.push(Piece { from: current, first: current, second: to, to, is_line: true });
                current = to;
            }
            Segment::Cubic(first, second, to) => {
                let (first, second, to) = (matrix.apply(first), matrix.apply(second), matrix.apply(to));
                pieces.push(Piece { from: current, first, second, to, is_line: false });
                current = to;
            }
            Segment::Close => {
                if (current - start).length() > 1e-4 {
                    pieces.push(Piece { from: current, first: current, second: start, to: start, is_line: true });
                }
                flush(&mut pieces, true, &mut found);
                current = start;
            }
        }
    }
    flush(&mut pieces, false, &mut found);
    found
}

impl Contour {
    /// The bounding box of the contour's anchors (curves may bulge past it).
    pub fn bounds(&self) -> (V2, V2) {
        let mut low = v2(f32::MAX, f32::MAX);
        let mut high = v2(f32::MIN, f32::MIN);
        for piece in &self.pieces {
            for point in [piece.from, piece.to] {
                low = low.min(point);
                high = high.max(point);
            }
        }
        (low, high)
    }

    /// The contour as a polyline (curves in [`FLATTEN_STEPS`] steps).
    pub fn flattened(&self) -> Vec<V2> {
        let mut points = Vec::new();
        for piece in &self.pieces {
            if points.is_empty() {
                points.push(piece.from);
            }
            if piece.is_line {
                points.push(piece.to);
                continue;
            }
            for step in 1..=FLATTEN_STEPS {
                points.push(cubic_at(piece, step as f32 / FLATTEN_STEPS as f32));
            }
        }
        if self.is_closed && points.len() > 1 && (points[0] - points[points.len() - 1]).length() < 1e-4 {
            points.pop();
        }
        points
    }

    /// The point count a fit would start from.
    pub fn len(&self) -> usize {
        self.pieces.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }
}

fn cubic_at(piece: &Piece, t: f32) -> V2 {
    let u = 1.0 - t;
    piece.from * (u * u * u) + piece.first * (3.0 * u * u * t) + piece.second * (3.0 * u * t * t) + piece.to * (t * t * t)
}

/// Splits a cubic piece in two at its middle (de Casteljau).
fn split(piece: &Piece) -> [Piece; 2] {
    let p01 = (piece.from + piece.first) * 0.5;
    let p12 = (piece.first + piece.second) * 0.5;
    let p23 = (piece.second + piece.to) * 0.5;
    let p012 = (p01 + p12) * 0.5;
    let p123 = (p12 + p23) * 0.5;
    let middle = (p012 + p123) * 0.5;
    [
        Piece { from: piece.from, first: p01, second: p012, to: middle, is_line: false },
        Piece { from: middle, first: p123, second: p23, to: piece.to, is_line: false },
    ]
}

/// The handle each anchor gets: anchor `i` starts piece `i`, and ends piece `i - 1` (the last piece, when the
/// contour is closed).
fn anchor_handles(pieces: &[Piece], is_closed: bool) -> Vec<V2> {
    let count = if is_closed { pieces.len() } else { pieces.len() + 1 };
    (0..count)
        .map(|anchor| {
            let outgoing = pieces.get(anchor).map_or(V2::ZERO, |piece| if piece.is_line { V2::ZERO } else { piece.first - piece.from });
            let before = if anchor > 0 { Some(anchor - 1) } else if is_closed { pieces.len().checked_sub(1) } else { None };
            let incoming = before.and_then(|index| pieces.get(index)).map_or(V2::ZERO, |piece| {
                if piece.is_line { V2::ZERO } else { piece.to - piece.second }
            });
            match (incoming.length() > 1e-6, outgoing.length() > 1e-6) {
                (false, false) | (true, false) | (false, true) => V2::ZERO,
                (true, true) => {
                    let dot = incoming.x * outgoing.x + incoming.y * outgoing.y;
                    let cosine = dot / (incoming.length() * outgoing.length());
                    if cosine.clamp(-1.0, 1.0).acos().to_degrees() <= SMOOTH_LIMIT_DEGREES {
                        (incoming + outgoing) * 0.5
                    } else {
                        V2::ZERO
                    }
                }
            }
        })
        .collect()
}

/// How far the pen-point version of `piece` strays from the real curve, sampled at a quarter, a half and three
/// quarters.
fn misfit(piece: &Piece, start_handle: V2, end_handle: V2) -> f32 {
    let approx = Piece { from: piece.from, first: piece.from + start_handle, second: piece.to - end_handle, to: piece.to, is_line: false };
    [0.25f32, 0.5, 0.75].iter().map(|t| (cubic_at(piece, *t) - cubic_at(&approx, *t)).length()).fold(0.0, f32::max)
}

/// The pen points of a contour (see the module doc for how handles are chosen). The points are in the contour's own
/// coordinates.
pub fn fit(contour: &Contour) -> (Vec<PathPoint>, bool) {
    let (low, high) = contour.bounds();
    let diagonal = (high - low).length().max(1.0);
    let tolerance = (FIT_TOLERANCE * diagonal).max(0.02);
    let mut pieces = contour.pieces.clone();
    for _ in 0..MAX_SPLIT_ROUNDS {
        let handles = anchor_handles(&pieces, contour.is_closed);
        let mut next = Vec::with_capacity(pieces.len());
        let mut is_changed = false;
        for (index, piece) in pieces.iter().enumerate() {
            let end = (index + 1) % handles.len();
            let is_over = !piece.is_line && misfit(piece, handles[index], handles[end]) > tolerance;
            if is_over && pieces.len() + next.len() < MAX_FIT_PIECES {
                next.extend(split(piece));
                is_changed = true;
            } else {
                next.push(*piece);
            }
        }
        pieces = next;
        if !is_changed {
            break;
        }
    }
    let handles = anchor_handles(&pieces, contour.is_closed);
    let mut points: Vec<PathPoint> =
        pieces.iter().zip(&handles).map(|(piece, handle)| PathPoint { p: piece.from, handle: *handle }).collect();
    if !contour.is_closed && let Some(last) = pieces.last() {
        points.push(PathPoint { p: last.to, handle: handles.last().copied().unwrap_or(V2::ZERO) });
    }
    (points, contour.is_closed)
}

/// Whether `point` is inside the polygon (even-odd).
pub fn point_in_polygon(point: V2, polygon: &[V2]) -> bool {
    let mut inside = false;
    let mut previous = match polygon.last() {
        Some(last) => *last,
        None => return false,
    };
    for current in polygon {
        if (current.y > point.y) != (previous.y > point.y)
            && point.x < (previous.x - current.x) * (point.y - current.y) / (previous.y - current.y) + current.x
        {
            inside = !inside;
        }
        previous = *current;
    }
    inside
}

/// How the contours of one path group: each outer contour with the contours directly inside it (its holes). Contours
/// inside a hole are outer ones again (even-odd nesting). Too many contours are not nested at all.
pub fn nest(contours: &[Contour]) -> Vec<(usize, Vec<usize>)> {
    let all_outer = || (0..contours.len()).map(|index| (index, Vec::new())).collect();
    if contours.len() < 2 || contours.len() > MAX_CONTOURS_FOR_HOLES || contours.iter().any(|contour| !contour.is_closed) {
        return all_outer();
    }
    let polygons: Vec<Vec<V2>> = contours.iter().map(Contour::flattened).collect();
    let probes: Vec<Option<V2>> = polygons.iter().map(|polygon| polygon.first().copied()).collect();
    let containers = |index: usize| -> Vec<usize> {
        let Some(probe) = probes[index] else { return Vec::new() };
        (0..contours.len()).filter(|other| *other != index && point_in_polygon(probe, &polygons[*other])).collect()
    };
    let depths: Vec<Vec<usize>> = (0..contours.len()).map(containers).collect();
    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for index in 0..contours.len() {
        if depths[index].len() % 2 == 0 {
            groups.push((index, Vec::new()));
        }
    }
    for index in 0..contours.len() {
        if depths[index].len() % 2 == 1 {
            // The nearest outer contour: the deepest container that is itself outer.
            let owner = depths[index].iter().copied().filter(|other| depths[*other].len() % 2 == 0).max_by_key(|other| depths[*other].len());
            if let Some(owner) = owner && let Some(group) = groups.iter_mut().find(|group| group.0 == owner) {
                group.1.push(index);
            }
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: V2, b: V2) -> bool {
        (a - b).length() < 1e-3
    }

    #[test]
    fn commands_are_made_absolute_and_shorthands_expand() {
        let segments = parse("M10 10 h20 v20 H10 z m5 5 l5 0");
        assert_eq!(
            segments,
            vec![
                Segment::Move(v2(10.0, 10.0)),
                Segment::Line(v2(30.0, 10.0)),
                Segment::Line(v2(30.0, 30.0)),
                Segment::Line(v2(10.0, 30.0)),
                Segment::Close,
                Segment::Move(v2(15.0, 15.0)),
                Segment::Line(v2(20.0, 15.0)),
            ]
        );
    }

    #[test]
    fn numbers_may_touch_and_arcs_take_unseparated_flags() {
        let segments = parse("M0,0L-.5.5 1e1-2");
        assert_eq!(segments[1], Segment::Line(v2(-0.5, 0.5)));
        assert_eq!(segments[2], Segment::Line(v2(10.0, -2.0)));
        let arc = parse("M0 0a5 5 0 1010 0");
        let Segment::Cubic(_, _, end) = *arc.last().unwrap() else { panic!("an arc is cubics") };
        assert!(close(end, v2(10.0, 0.0)), "{end:?}");
        assert!(arc.len() >= 3, "a half turn is at least two cubics");
    }

    #[test]
    fn quadratics_and_smooth_curves_become_cubics() {
        let segments = parse("M0 0 Q10 10 20 0 T40 0 S60 10 80 0");
        assert!(segments[1..].iter().all(|segment| matches!(segment, Segment::Cubic(..))));
        assert_eq!(segments.len(), 4);
    }

    #[test]
    fn bad_data_ends_the_path_where_it_goes_wrong() {
        assert_eq!(parse("M0 0 L10 10 L x").len(), 2);
        assert!(parse("").is_empty());
        assert!(parse("L10 10").len() <= 1, "no move first");
        let long = format!("M0 0{}", " l1 1".repeat(MAX_SEGMENTS + 10));
        assert!(parse(&long).len() <= MAX_SEGMENTS);
    }

    #[test]
    fn transforms_compose_and_reject_garbage() {
        let matrix = parse_transform("translate(10 20) scale(2)").unwrap();
        assert!(close(matrix.apply(v2(1.0, 1.0)), v2(12.0, 22.0)));
        let turn = parse_transform("rotate(90)").unwrap();
        assert!(close(turn.apply(v2(1.0, 0.0)), v2(0.0, 1.0)));
        assert!(parse_transform("wobble(3)").is_none());
        assert!(parse_transform("translate(").is_none());
    }

    #[test]
    fn a_circle_of_arcs_fits_into_smooth_points_close_to_the_circle() {
        let segments = parse("M50 0 A50 50 0 1 1 50 100 A50 50 0 1 1 50 0 Z");
        let found = contours(&segments, &Matrix::IDENTITY);
        assert_eq!(found.len(), 1);
        let (points, is_closed) = fit(&found[0]);
        assert!(is_closed);
        assert!(points.len() >= 4 && points.len() <= 40, "{}", points.len());
        for point in &points {
            let radius = (point.p - v2(50.0, 50.0)).length();
            assert!((radius - 50.0).abs() < 0.5, "{radius}");
        }
        assert!(points.iter().all(|point| point.handle.length() > 1.0), "a circle has no corners");
    }

    #[test]
    fn lines_stay_corners_and_holes_nest_inside_their_outer_contour() {
        let square = parse("M0 0 H100 V100 H0 Z M25 25 H75 V75 H25 Z M200 0 h10 v10 h-10 Z");
        let found = contours(&square, &Matrix::IDENTITY);
        let (points, _) = fit(&found[0]);
        assert_eq!(points.len(), 4);
        assert!(points.iter().all(|point| point.handle == V2::ZERO));
        let groups = nest(&found);
        assert_eq!(groups.len(), 2, "two outer contours");
        assert_eq!(groups[0], (0, vec![1]));
        assert_eq!(groups[1], (2, vec![]));
    }
}
