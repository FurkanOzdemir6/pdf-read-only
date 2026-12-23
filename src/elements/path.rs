//! Path/vector graphics content element types.
//!
//! This module provides the `PathContent` type for representing
//! vector graphics in PDFs.

use crate::geometry::Rect;
use crate::model::ArtifactType;
use crate::model::Color;

/// Vector path content that can be extracted from or written to a PDF.
///
/// This represents vector graphics such as lines, curves, and shapes.
#[derive(Debug, Clone, serde::Serialize)]
pub struct PathContent {
    /// Bounding box of the path
    pub bbox: Rect,
    /// Path operations
    pub operations: Vec<PathOperation>,
    /// Stroke color (None for no stroke)
    pub stroke_color: Option<Color>,
    /// Fill color (None for no fill)
    pub fill_color: Option<Color>,
    /// Stroke width in points
    pub stroke_width: f32,
    /// Line cap style
    pub line_cap: LineCap,
    /// Line join style
    pub line_join: LineJoin,
    /// Optional dash pattern: `Some((dashes, phase))` emits a
    /// `[dashes...] phase d` operator before stroking. `dashes` is on/
    /// off lengths in points (e.g. `[3.0, 2.0]` = dash 3 pt, gap 2 pt,
    /// repeating); `phase` is the starting offset. `None` leaves the
    /// line solid.
    #[serde(default)]
    pub dash_pattern: Option<(Vec<f32>, f32)>,
    /// Miter limit (§8.4.3.5): the longest miter, as a ratio of the line
    /// width, before a miter join is drawn bevelled. Default 10.
    #[serde(default)]
    pub miter_limit: f32,
    /// Whether the path is filled by the even-odd rule (`f*`, `B*`, `b*`)
    /// rather than the nonzero winding rule (§8.5.3.3). Only meaningful
    /// when the path is filled.
    #[serde(default)]
    pub even_odd_fill: bool,
    /// Optional 2D affine transform in PDF row order `[a b c d e f]`.
    /// When set, the path is wrapped in `q ... cm ... Q` on emission
    /// so graphics-state stays scoped. Populated by
    /// `FluentPageBuilder::{rotated, scaled, translated, with_transform}`
    /// closures — v0.3.39 (text-only) extended here to cover paths.
    /// Bundle A-2 follow-up.
    #[serde(default)]
    pub matrix: Option<[f32; 6]>,
    /// Reading order index
    pub reading_order: Option<usize>,
    /// When set, this path is wrapped in `/Artifact <</Type /T>>  BDC … EMC`
    /// markers so accessibility tools can skip it. Useful for decorative
    /// separator lines (footnote rules, header/footer rules).
    #[serde(skip)]
    pub artifact_type: Option<ArtifactType>,
    /// Optional Content Group (PDF "layer") name resolved from the
    /// surrounding `BDC /OC … EMC` markers in the content stream. Set
    /// during path extraction by `PathExtractor` when an OCG is active;
    /// `None` for paths emitted outside any `/OC`-tagged marked-content
    /// region or in PDFs that do not declare optional content.
    ///
    /// The string is the human-readable `/Name` entry of the referenced
    /// `OptionalContentGroup`, e.g. `"A-GRID"`, `"S-COLS"`, `"A-WALL-DIM"`
    /// for PDFs exported from Revit/AutoCAD with layer metadata intact.
    /// Reference: ISO 32000-1:2008 §8.11 (Optional Content) + §14.6
    /// (Marked Content).
    #[serde(default)]
    pub layer: Option<String>,
    /// The clipping region in force when the path was painted (§8.5.4), as
    /// the box of the clipping paths in the space of `bbox`; `None` where
    /// nothing clipped. `PdfDocument::extract_paths` applies it.
    #[serde(skip)]
    pub clip_box: Option<Rect>,
}

impl PathContent {
    /// Create a new empty path content element.
    pub fn new(bbox: Rect) -> Self {
        Self {
            bbox,
            operations: Vec::new(),
            stroke_color: Some(Color::black()),
            fill_color: None,
            stroke_width: 1.0,
            line_cap: LineCap::Butt,
            line_join: LineJoin::Miter,
            dash_pattern: None,
            miter_limit: 10.0,
            even_odd_fill: false,
            matrix: None,
            reading_order: None,
            artifact_type: None,
            layer: None,
            clip_box: None,
        }
    }

    /// Create a path from operations.
    pub fn from_operations(operations: Vec<PathOperation>) -> Self {
        let bbox = Self::compute_bbox(&operations);
        Self {
            bbox,
            operations,
            stroke_color: Some(Color::black()),
            fill_color: None,
            stroke_width: 1.0,
            line_cap: LineCap::Butt,
            line_join: LineJoin::Miter,
            dash_pattern: None,
            miter_limit: 10.0,
            even_odd_fill: false,
            matrix: None,
            reading_order: None,
            artifact_type: None,
            layer: None,
            clip_box: None,
        }
    }

    /// Check if this path has a stroke.
    pub fn has_stroke(&self) -> bool {
        self.stroke_color.is_some() && self.stroke_width > 0.0
    }

    /// Check if this path has a fill.
    pub fn has_fill(&self) -> bool {
        self.fill_color.is_some()
    }

    /// Check if this path represents a single straight line (v0.3.14).
    ///
    /// A path is a straight line if it has exactly 2 operations:
    /// MoveTo followed by LineTo.
    pub fn is_straight_line(&self) -> bool {
        (self.operations.len() == 2
            && matches!(self.operations[0], PathOperation::MoveTo(_, _))
            && matches!(self.operations[1], PathOperation::LineTo(_, _)))
            || (self.operations.len() == 3
                && matches!(self.operations[0], PathOperation::MoveTo(_, _))
                && matches!(self.operations[1], PathOperation::LineTo(_, _))
                && matches!(self.operations[2], PathOperation::ClosePath))
    }

    /// Rendered extents of this path: the geometric [`bbox`](Self::bbox)
    /// inflated by the stroke (ISO 32000-1:2008 §8.4.3.2 — half the line
    /// width straddles each side of the path).
    ///
    /// Print-era producers draw a table's vertical rule as a ~1 pt
    /// horizontal segment stroked as wide as the table is tall, so the
    /// geometric bbox (1×0 pt) bears no resemblance to the bar the reader
    /// sees. Classifiers that reason about what is *rendered*
    /// (line orientation, table primitives, region hit-testing) should use
    /// this; consumers that need the raw path geometry (corner tests, SVG
    /// path data, editing) keep `bbox`.
    ///
    /// For a single straight segment the inflation is exact: half the
    /// stroke width perpendicular to the segment, plus the cap extension
    /// along it (`Butt` caps add nothing axially; `Round`/`Square` add half
    /// the width per end, §8.4.3.3). For any other shape the bbox is
    /// inflated by half the width on all four sides — a conservative
    /// superset that is exact for axis-aligned stroked outlines.
    ///
    /// Unstroked paths return `bbox` unchanged.
    pub fn rendered_bbox(&self) -> Rect {
        if !self.has_stroke() {
            return self.bbox;
        }
        let half = self.stroke_width * 0.5;

        if let [PathOperation::MoveTo(x0, y0), PathOperation::LineTo(x1, y1), ..] =
            self.operations.as_slice()
        {
            if self.is_straight_line() {
                let (dx, dy) = (x1 - x0, y1 - y0);
                let len = dx.hypot(dy);
                // A zero-length butt-capped segment paints nothing
                // (§8.4.3.3), so its rendered extent is its degenerate
                // geometry; Round/Square caps paint a dot and fall through
                // to the all-sides outset below.
                if len <= f32::EPSILON && self.line_cap == LineCap::Butt {
                    return self.bbox;
                }
                if len > f32::EPSILON {
                    // Perpendicular unit vector scaled to the half-width,
                    // plus the axial cap extension.
                    let (px, py) = ((dy / len * half).abs(), (dx / len * half).abs());
                    let (cx, cy) = if self.line_cap == LineCap::Butt {
                        (0.0, 0.0)
                    } else {
                        ((dx / len * half).abs(), (dy / len * half).abs())
                    };
                    return Rect::new(
                        self.bbox.x - px - cx,
                        self.bbox.y - py - cy,
                        self.bbox.width + 2.0 * (px + cx),
                        self.bbox.height + 2.0 * (py + cy),
                    );
                }
            }
        }

        Rect::new(
            self.bbox.x - half,
            self.bbox.y - half,
            self.bbox.width + 2.0 * half,
            self.bbox.height + 2.0 * half,
        )
    }

    /// Check if this path is a horizontal line within a tolerance (v0.3.16).
    ///
    /// `tolerance` bounds the *geometric* minor extent as before (a nearly
    /// axis-aligned segment or sliver rectangle). Orientation is then
    /// confirmed on the [`rendered_bbox`](Self::rendered_bbox): a 1 pt
    /// segment stroked 430 pt wide renders as a vertical bar and must not
    /// classify as a horizontal line just because its raw geometry is a
    /// horizontal speck.
    pub fn is_horizontal_line(&self, tolerance: f32) -> bool {
        if !self.is_straight_line() && !self.is_rectangle() {
            return false;
        }
        let rendered = self.rendered_bbox();
        self.bbox.height.abs() < tolerance && rendered.width.abs() >= rendered.height.abs()
    }

    /// Check if this path is a vertical line within a tolerance (v0.3.16).
    ///
    /// Same contract as [`is_horizontal_line`](Self::is_horizontal_line):
    /// geometric thinness within `tolerance`, orientation confirmed on the
    /// rendered extents.
    pub fn is_vertical_line(&self, tolerance: f32) -> bool {
        if !self.is_straight_line() && !self.is_rectangle() {
            return false;
        }
        let rendered = self.rendered_bbox();
        self.bbox.width.abs() < tolerance && rendered.height.abs() >= rendered.width.abs()
    }

    /// Check if this path represents a single rectangle (v0.3.14).
    ///
    /// A path is a rectangle if it has exactly 1 operation: Rectangle,
    /// or if it has 5 operations: MoveTo, 3x LineTo, ClosePath that form a rectangle.
    pub fn is_rectangle(&self) -> bool {
        // Case 1: Simple Rectangle operator (re)
        if self.operations.len() == 1
            && matches!(self.operations[0], PathOperation::Rectangle(_, _, _, _))
        {
            return true;
        }

        // Case 2: MoveTo + 3x LineTo + (Optional ClosePath)
        // Must be axis-aligned. We check that consecutive points share X or Y.
        if (self.operations.len() == 5 && matches!(self.operations[4], PathOperation::ClosePath))
            || (self.operations.len() == 4)
        {
            if let (
                PathOperation::MoveTo(x0, y0),
                PathOperation::LineTo(x1, y1),
                PathOperation::LineTo(x2, y2),
                PathOperation::LineTo(x3, y3),
            ) = (
                &self.operations[0],
                &self.operations[1],
                &self.operations[2],
                &self.operations[3],
            ) {
                let tol = 0.1;
                // Check if p0..p3 form 3 sides of an axis-aligned rect
                let side1 = ((x0 - x1).abs() < tol) || ((y0 - y1).abs() < tol);
                let side2 = ((x1 - x2).abs() < tol) || ((y1 - y2).abs() < tol);
                let side3 = ((x2 - x3).abs() < tol) || ((y2 - y3).abs() < tol);

                return side1 && side2 && side3;
            }
        }

        false
    }

    /// The straight pieces of a path of several subpaths with no curves: one
    /// path per rule (a segment on the axes, of a stroked path) and per box (a
    /// rectangle, or a closed four-sided subpath on the axes), each with its
    /// own box and this path's paint; a diagonal segment, hatching or a plot,
    /// gives none. A stroke paints every subpath of its path (ISO
    /// 32000-1:2008 §8.5.2), so a table's rules drawn as one path of many
    /// `m … l` pairs are the same rules as one stroke each; read whole, the
    /// path's box is the table's, neither a line nor a box of one cell.
    /// `None` for a path of one subpath or one with a curve.
    pub fn straight_pieces(&self) -> Option<Vec<PathContent>> {
        let starts = self
            .operations
            .iter()
            .filter(|op| matches!(op, PathOperation::MoveTo(..) | PathOperation::Rectangle(..)))
            .count();
        if starts < 2
            || self
                .operations
                .iter()
                .any(|op| matches!(op, PathOperation::CurveTo(..)))
        {
            return None;
        }
        // The paint, copied once: a piece is this path without its
        // operations (copying them per piece made a long path quadratic).
        let mut template = self.clone();
        template.operations = Vec::new();
        let piece = |ops: Vec<PathOperation>, bbox: Rect| PathContent {
            bbox,
            operations: ops,
            ..template.clone()
        };
        // A path of more pieces than any table draws is a drawing; it stays
        // whole rather than flooding the rule search.
        if self.operations.len() > MAX_STRAIGHT_PIECES {
            return None;
        }
        // Subpaths as point lists, and whether each was closed.
        let mut subpaths: Vec<(Vec<(f32, f32)>, bool)> = Vec::new();
        let mut rects: Vec<(f32, f32, f32, f32)> = Vec::new();
        for op in &self.operations {
            match *op {
                PathOperation::MoveTo(x, y) => subpaths.push((vec![(x, y)], false)),
                PathOperation::LineTo(x, y) => match subpaths.last_mut() {
                    Some((points, false)) => points.push((x, y)),
                    _ => subpaths.push((vec![(x, y)], false)),
                },
                PathOperation::ClosePath => {
                    if let Some(last) = subpaths.last_mut() {
                        last.1 = true;
                    }
                },
                PathOperation::Rectangle(x, y, w, h) => rects.push((x, y, w, h)),
                PathOperation::CurveTo(..) => return None,
            }
        }
        const AXIS: f32 = 0.5;
        let axis =
            |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() <= AXIS || (a.1 - b.1).abs() <= AXIS;
        let mut out = Vec::new();
        for (x, y, w, h) in rects {
            let bbox = Rect::new(x.min(x + w), y.min(y + h), w.abs(), h.abs());
            out.push(piece(vec![PathOperation::Rectangle(x, y, w, h)], bbox));
        }
        let filled = self.fill_color.is_some() && self.stroke_color.is_none();
        for (mut points, closed) in subpaths {
            if closed && points.first() != points.last() {
                let first = points[0];
                points.push(first);
            }
            if points.first() == points.last() && points.len() > 1 {
                points.pop();
            }
            // A closed subpath of four sides on the axes is a box.
            let as_box = points.len() == 4
                && (closed || filled)
                && (0..4).all(|i| axis(points[i], points[(i + 1) % 4]));
            if as_box {
                let (x0, x1) = points
                    .iter()
                    .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
                let (y0, y1) = points
                    .iter()
                    .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
                out.push(piece(
                    vec![PathOperation::Rectangle(x0, y0, x1 - x0, y1 - y0)],
                    Rect::new(x0, y0, x1 - x0, y1 - y0),
                ));
                continue;
            }
            // A fill draws areas, not rules; a stroke draws its segments on
            // the axes as rules (a diagonal is hatching or a plot, no rule).
            if filled {
                continue;
            }
            let mut segments: Vec<((f32, f32), (f32, f32))> =
                points.windows(2).map(|w| (w[0], w[1])).collect();
            if closed && points.len() > 2 {
                segments.push((points[points.len() - 1], points[0]));
            }
            for (p0, p1) in segments {
                if p0 == p1 || !axis(p0, p1) {
                    continue;
                }
                let bbox = Rect::new(
                    p0.0.min(p1.0),
                    p0.1.min(p1.1),
                    (p1.0 - p0.0).abs(),
                    (p1.1 - p0.1).abs(),
                );
                out.push(piece(
                    vec![
                        PathOperation::MoveTo(p0.0, p0.1),
                        PathOperation::LineTo(p1.0, p1.1),
                    ],
                    bbox,
                ));
            }
        }
        (out.len() >= 2).then_some(out)
    }

    /// Check if this path is "box-like" or "line-like" based on its dimensions (v0.3.16).
    /// This is a fuzzy heuristic for table detection.
    ///
    /// Line length is judged on the [`rendered_bbox`](Self::rendered_bbox)
    /// while thinness stays geometric, so a table rule encoded as a short
    /// segment with a table-height stroke width — a 1×0 pt geometric speck
    /// rendering as a 1×430 pt bar — is recognized as the ruling it draws
    ///, and an ordinary rule with a thick stroke keeps
    /// classifying as a line exactly as before.
    ///
    /// Thresholds (inherited from the v0.3.16 heuristic): a ruling must
    /// run more than 5 pt — half an em at 10 pt body text — so tick marks
    /// and list bullets don't qualify; it must be under 2 pt across, twice
    /// the heaviest common ruling weight (typical PDF rules are 0.5–1 pt)
    /// while safely below any filled cell; and a box must stay under
    /// 1000 pt per side, which exceeds a US-Letter page (612×792), so only
    /// full-page frames and margin decorations are excluded.
    pub fn is_table_primitive(&self) -> bool {
        let rendered = self.rendered_bbox();

        // Very thin horizontal or vertical line: extends > 5.0 along its
        // rendered axis, geometrically thinner than 2.0 across it, and
        // rendered at least 2:1 elongated — a zero-length segment with a
        // fat round/square cap (dot leaders, bullets) renders as a square
        // blob, not a ruling, and must not seed line clusters.
        if (rendered.width.abs() > 5.0
            && self.bbox.height.abs() < 2.0
            && rendered.width.abs() >= 2.0 * rendered.height.abs())
            || (rendered.height.abs() > 5.0
                && self.bbox.width.abs() < 2.0
                && rendered.height.abs() >= 2.0 * rendered.width.abs())
        {
            return true;
        }

        // Rectangular-ish box (not too small, not too large) — geometric,
        // as before.
        let w = self.bbox.width.abs();
        let h = self.bbox.height.abs();
        w > 5.0 && h > 5.0 && w < 1000.0 && h < 1000.0
    }

    // === Convenience Constructors ===

    /// Create a line path from (x1, y1) to (x2, y2).
    ///
    /// # Example
    ///
    /// ```ignore
    /// let line = PathContent::line(10.0, 10.0, 100.0, 100.0);
    /// ```
    pub fn line(x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        let ops = vec![PathOperation::MoveTo(x1, y1), PathOperation::LineTo(x2, y2)];
        Self::from_operations(ops)
    }

    /// Compute bounding box from path operations.
    fn compute_bbox(operations: &[PathOperation]) -> Rect {
        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;

        for op in operations {
            match op {
                PathOperation::MoveTo(x, y) | PathOperation::LineTo(x, y) => {
                    min_x = min_x.min(*x);
                    min_y = min_y.min(*y);
                    max_x = max_x.max(*x);
                    max_y = max_y.max(*y);
                },
                PathOperation::CurveTo(x1, y1, x2, y2, x3, y3) => {
                    for (x, y) in [(*x1, *y1), (*x2, *y2), (*x3, *y3)] {
                        min_x = min_x.min(x);
                        min_y = min_y.min(y);
                        max_x = max_x.max(x);
                        max_y = max_y.max(y);
                    }
                },
                PathOperation::Rectangle(x, y, w, h) => {
                    min_x = min_x.min(*x);
                    min_y = min_y.min(*y);
                    max_x = max_x.max(*x + *w);
                    max_y = max_y.max(*y + *h);
                },
                PathOperation::ClosePath => {},
            }
        }

        if min_x == f32::MAX {
            Rect::new(0.0, 0.0, 0.0, 0.0)
        } else {
            Rect::new(min_x, min_y, max_x - min_x, max_y - min_y)
        }
    }
}

/// The most operations a path may have and still be split into its straight
/// pieces for table detection ([`PathContent::straight_pieces`]); a table's
/// grid drawn as one path stays far under it.
const MAX_STRAIGHT_PIECES: usize = 20_000;

impl Default for PathContent {
    fn default() -> Self {
        Self {
            bbox: Rect::new(0.0, 0.0, 0.0, 0.0),
            operations: Vec::new(),
            stroke_color: Some(Color::black()),
            fill_color: None,
            stroke_width: 1.0,
            line_cap: LineCap::Butt,
            line_join: LineJoin::Miter,
            dash_pattern: None,
            miter_limit: 10.0,
            even_odd_fill: false,
            matrix: None,
            reading_order: None,
            artifact_type: None,
            layer: None,
            clip_box: None,
        }
    }
}

/// A single path operation.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub enum PathOperation {
    /// Move to a point (m operator)
    MoveTo(f32, f32),
    /// Line to a point (l operator)
    LineTo(f32, f32),
    /// Bezier curve to a point (c operator)
    /// (control1_x, control1_y, control2_x, control2_y, end_x, end_y)
    CurveTo(f32, f32, f32, f32, f32, f32),
    /// Rectangle (re operator)
    /// (x, y, width, height)
    Rectangle(f32, f32, f32, f32),
    /// Close the current path (h operator)
    ClosePath,
}

/// Line cap style for strokes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
pub enum LineCap {
    /// Butt cap - line ends exactly at endpoint
    #[default]
    Butt,
    /// Round cap - semicircle at endpoint
    Round,
    /// Square cap - half square at endpoint
    Square,
}

/// Line join style for strokes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
pub enum LineJoin {
    /// Miter join - sharp corner
    #[default]
    Miter,
    /// Round join - circular arc
    Round,
    /// Bevel join - diagonal corner
    Bevel,
}

#[cfg(test)]
mod tests {
    /// Rules drawn as one path of several `m … l` subpaths come apart into
    /// one line each; a single subpath and a curved path stay whole.
    #[test]
    fn test_a_path_of_several_straight_subpaths_comes_apart_into_its_pieces() {
        let mut grid = PathContent::line(0.0, 0.0, 100.0, 0.0);
        grid.operations = vec![
            PathOperation::MoveTo(0.0, 0.0),
            PathOperation::LineTo(100.0, 0.0),
            PathOperation::MoveTo(0.0, 20.0),
            PathOperation::LineTo(100.0, 20.0),
            PathOperation::MoveTo(50.0, 0.0),
            PathOperation::LineTo(50.0, 20.0),
        ];
        grid.bbox = Rect::new(0.0, 0.0, 100.0, 20.0);
        let pieces = grid.straight_pieces().expect("three rules");
        assert_eq!(pieces.len(), 3);
        assert!(pieces[0].is_horizontal_line(1.0) && pieces[1].is_horizontal_line(1.0));
        assert!(pieces[2].is_vertical_line(1.0));
        assert_eq!(pieces[2].bbox, Rect::new(50.0, 0.0, 0.0, 20.0));
        assert!(PathContent::line(0.0, 0.0, 10.0, 0.0)
            .straight_pieces()
            .is_none());
        let mut curved = grid.clone();
        curved
            .operations
            .push(PathOperation::CurveTo(0.0, 0.0, 1.0, 1.0, 2.0, 2.0));
        assert!(curved.straight_pieces().is_none());
        // Diagonal segments are no rules; filled quads are boxes.
        let mut hatch = grid.clone();
        hatch.operations = vec![
            PathOperation::MoveTo(0.0, 0.0),
            PathOperation::LineTo(10.0, 10.0),
            PathOperation::MoveTo(10.0, 0.0),
            PathOperation::LineTo(20.0, 10.0),
            PathOperation::MoveTo(0.0, 30.0),
            PathOperation::LineTo(40.0, 30.0),
        ];
        let rules = hatch.straight_pieces();
        assert!(rules.is_none(), "one rule is not several pieces: {rules:?}");
        let mut shading = grid.clone();
        shading.stroke_color = None;
        shading.fill_color = Some(crate::model::Color::black());
        shading.operations = vec![
            PathOperation::MoveTo(0.0, 0.0),
            PathOperation::LineTo(50.0, 0.0),
            PathOperation::LineTo(50.0, 12.0),
            PathOperation::LineTo(0.0, 12.0),
            PathOperation::ClosePath,
            PathOperation::MoveTo(60.0, 0.0),
            PathOperation::LineTo(90.0, 0.0),
            PathOperation::LineTo(90.0, 12.0),
            PathOperation::LineTo(60.0, 12.0),
            PathOperation::ClosePath,
        ];
        let boxes = shading.straight_pieces().expect("two boxes");
        assert_eq!(boxes.len(), 2);
        assert!(boxes.iter().all(|b| b.is_rectangle()));
        assert_eq!(boxes[1].bbox, Rect::new(60.0, 0.0, 30.0, 12.0));
        // A path of more segments than any table draws stays whole.
        let mut drawing = grid.clone();
        drawing.operations = (0..=MAX_STRAIGHT_PIECES)
            .map(|i| {
                if i % 2 == 0 {
                    PathOperation::MoveTo(i as f32, 0.0)
                } else {
                    PathOperation::LineTo(i as f32, 5.0)
                }
            })
            .collect();
        assert!(drawing.straight_pieces().is_none());
    }

    use super::*;

    #[test]
    fn test_path_from_operations() {
        let ops = vec![
            PathOperation::MoveTo(10.0, 10.0),
            PathOperation::LineTo(50.0, 10.0),
            PathOperation::LineTo(50.0, 50.0),
            PathOperation::LineTo(10.0, 50.0),
            PathOperation::ClosePath,
        ];

        let path = PathContent::from_operations(ops);

        assert_eq!(path.bbox.x, 10.0);
        assert_eq!(path.bbox.y, 10.0);
        assert_eq!(path.bbox.width, 40.0);
        assert_eq!(path.bbox.height, 40.0);
    }

    #[test]
    fn test_compute_bbox_from_rectangle() {
        let ops = vec![PathOperation::Rectangle(20.0, 30.0, 100.0, 50.0)];
        let path = PathContent::from_operations(ops);

        assert_eq!(path.bbox.x, 20.0);
        assert_eq!(path.bbox.y, 30.0);
        assert_eq!(path.bbox.width, 100.0);
        assert_eq!(path.bbox.height, 50.0);
    }

    // === to_points ===

    /// Ground-truth cubic Bézier evaluation, used to validate flattening.
    fn cubic_at(
        p0: (f32, f32),
        p1: (f32, f32),
        p2: (f32, f32),
        p3: (f32, f32),
        t: f32,
    ) -> (f32, f32) {
        let mt = 1.0 - t;
        let x = mt * mt * mt * p0.0
            + 3.0 * mt * mt * t * p1.0
            + 3.0 * mt * t * t * p2.0
            + t * t * t * p3.0;
        let y = mt * mt * mt * p0.1
            + 3.0 * mt * mt * t * p1.1
            + 3.0 * mt * t * t * p2.1
            + t * t * t * p3.1;
        (x, y)
    }

}
