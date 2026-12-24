//! Civil-engineering symbols in a canvas (Canvas › Civil Engineering, `docs/canvas-symbols.md`):
//! supports, members, loads and hatching. Each is a freeform ([`ShapeExtra::symbol`]) whose
//! geometry is the symbol drawn for its frame, made again whenever the canvas's members change
//! ([`refresh`]), so its small parts (hatching, wheels, arrowheads) keep their size when it is
//! made larger. Outlines are open paths that come back to their start (not filled); arrowheads
//! and dots are closed paths, filled with the symbol's colour. Every symbol has an anchor: the
//! point that goes where it is placed and onto the snap points (a support's joint, a load's point
//! of action). In a file it is an ordinary freeform named "Symbol <code>".

use std::f32::consts::TAU;
use std::sync::Arc;

use serde_json::{Value, json};
use wordcraft_doc::connector::{LabelPos, ShapeExtra, SymbolKind, SymbolParams};
use wordcraft_doc::freeform::{FreePath, Freeform};
use wordcraft_doc::para::{Float, GroupChild, InlineObject, MAX_GROUP_CHILDREN, ShapeKind};
use wordcraft_doc::props::Rgb;

use super::paper::{mm, snap};
use super::{CanvasMember, MAX_SIDE, edit_canvas, selected_paper};
use crate::{CmdError, CmdResult, Session, p};

const INK: Rgb = Rgb(0x20, 0x20, 0x20);

/// A symbol's size when it is placed with a click, mm.
pub fn default_size(kind: SymbolKind) -> (f32, f32) {
    use SymbolKind::*;
    match kind {
        SupportPin | SupportRoller => (10.0, 10.0),
        SupportFixed => (3.0, 14.0),
        SupportHinge => (3.0, 3.0),
        SupportSpring => (8.0, 14.0),
        MemberBeam => (40.0, 2.0),
        MemberColumn => (2.0, 30.0),
        MemberTruss => (40.0, 12.0),
        LoadPoint => (4.0, 12.0),
        LoadUniform => (40.0, 8.0),
        LoadTriangular | LoadTrapezoidal => (40.0, 12.0),
        LoadMoment => (14.0, 14.0),
        HatchGround => (40.0, 3.0),
        HatchSoil => (40.0, 16.0),
        AxisGrid => (8.0, 40.0),
        AxisCenter => (44.0, 2.0),
        SectionRect | SectionStirrup => (16.0, 24.0),
        SectionI => (14.0, 24.0),
        SectionChannel => (9.0, 24.0),
        SectionAngle => (16.0, 16.0),
        SectionPipe => (20.0, 20.0),
        SectionRebar => (20.0, 28.0),
        SectionBar => (1.6, 1.6),
        ChannelRect | ChannelTriangle => (30.0, 15.0),
        ChannelTrapezoid => (40.0, 15.0),
        ChannelCompound => (60.0, 16.0),
        ChannelParabolic => (36.0, 14.0),
        ChannelCulvert => (20.0, 20.0),
        WaterLevel => (6.0, 5.0),
        electrical => super::electrical::size(electrical),
    }
}

/// Its outline's width, points.
fn stroke_width(kind: SymbolKind) -> f32 {
    match kind {
        SymbolKind::MemberBeam | SymbolKind::MemberColumn => 2.5,
        SymbolKind::MemberTruss => 1.2,
        SymbolKind::AxisGrid | SymbolKind::AxisCenter => 0.5,
        SymbolKind::SectionRect | SymbolKind::SectionRebar => 1.2,
        SymbolKind::ChannelRect
        | SymbolKind::ChannelTrapezoid
        | SymbolKind::ChannelTriangle
        | SymbolKind::ChannelCompound
        | SymbolKind::ChannelParabolic
        | SymbolKind::ChannelCulvert => 1.0,
        _ => 0.75,
    }
}

/// The point of a `w` × `h` frame that is placed and snapped: a support's joint, a member's
/// end, a load's point of action, a hatch's top-left corner.
pub fn anchor(kind: SymbolKind, w: f32, h: f32) -> (f32, f32) {
    use SymbolKind::*;
    match kind {
        SupportPin => (w / 2.0, mm(0.8)),
        SupportRoller | SupportSpring => (w / 2.0, 0.0),
        SupportFixed => (w, h / 2.0),
        SupportHinge | LoadMoment => (w / 2.0, h / 2.0),
        MemberBeam => (0.0, h / 2.0),
        MemberColumn | LoadPoint => (w / 2.0, h),
        MemberTruss | LoadUniform | LoadTriangular | LoadTrapezoidal => (0.0, h),
        HatchGround | HatchSoil => (0.0, 0.0),
        AxisGrid => (w / 2.0, w / 2.0),
        AxisCenter => (0.0, h / 2.0),
        SectionRect | SectionI | SectionChannel | SectionAngle | SectionPipe | SectionRebar | SectionBar | SectionStirrup => (w / 2.0, h / 2.0),
        // A channel's invert (the lowest point of its bed); the water level's surface point.
        ChannelRect | ChannelTrapezoid | ChannelTriangle | ChannelCompound | ChannelParabolic | ChannelCulvert => (w / 2.0, h),
        WaterLevel => (w / 2.0, mm(2.2)),
        electrical => super::electrical::anchor(electrical, w, h),
    }
}

/// Where the name of a grid axis goes: in its bubble, at the top of its frame (the label is
/// centred there rather than on the frame).
pub(super) fn bubble(w: f32) -> (f32, f32) {
    (w / 2.0, w / 2.0)
}

/// The label a symbol gets when it is placed, and where.
fn default_label(kind: SymbolKind) -> Option<(&'static str, LabelPos)> {
    match kind {
        SymbolKind::LoadPoint => Some(("P", LabelPos::Right)),
        SymbolKind::LoadUniform | SymbolKind::LoadTriangular | SymbolKind::LoadTrapezoidal => Some(("q", LabelPos::Top)),
        SymbolKind::LoadMoment => Some(("M", LabelPos::Top)),
        SymbolKind::AxisGrid => Some(("A", LabelPos::Center)),
        SymbolKind::AxisCenter => Some(("CL", LabelPos::Right)),
        _ => None,
    }
}

/// Paths of a symbol, built up.
pub(super) struct Pen(pub(super) Vec<FreePath>);

impl Pen {
    pub(super) fn line(&mut self, pts: &[[f32; 2]]) {
        self.0.push(FreePath { pts: pts.to_vec(), closed: false });
    }
    /// An outline, not filled: back to its start.
    pub(super) fn outline(&mut self, pts: &[[f32; 2]]) {
        let mut pts = pts.to_vec();
        if let Some(first) = pts.first().copied() {
            pts.push(first);
        }
        self.0.push(FreePath { pts, closed: false });
    }
    pub(super) fn filled(&mut self, pts: &[[f32; 2]]) {
        self.0.push(FreePath { pts: pts.to_vec(), closed: true });
    }
    pub(super) fn ring(x: f32, y: f32, r: f32) -> Vec<[f32; 2]> {
        (0..16).map(|k| k as f32 * TAU / 16.0).map(|a| [x + r * a.cos(), y + r * a.sin()]).collect()
    }
    pub(super) fn circle(&mut self, x: f32, y: f32, r: f32) {
        self.outline(&Self::ring(x, y, r));
    }
    pub(super) fn dot(&mut self, x: f32, y: f32, r: f32) {
        self.filled(&Self::ring(x, y, r));
    }
    /// A line across `x0`..`x1` at `y`, hatched at 45° below it to `depth`.
    fn ground(&mut self, x0: f32, x1: f32, y: f32, depth: f32, step: f32) {
        self.line(&[[x0, y], [x1, y]]);
        let mut x = x0 + depth;
        while x <= x1 + 0.01 {
            self.line(&[[x, y], [x - depth, y + depth]]);
            x += step;
        }
    }
    /// A thin chain line (long dash, gap, dot, gap) from (`x0`, `y0`) to (`x1`, `y1`).
    fn dash_dot(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 0.01 {
            return;
        }
        let (ux, uy) = (dx / len, dy / len);
        let at = |d: f32| [x0 + ux * d, y0 + uy * d];
        let mut d = 0.0;
        let mut guard = 0;
        while d < len && guard < 2000 {
            self.line(&[at(d), at((d + mm(6.0)).min(len))]);
            let dot = d + mm(7.5);
            if dot < len {
                self.line(&[at(dot), at((dot + mm(0.6)).min(len))]);
            }
            d += mm(9.6);
            guard += 1;
        }
    }
    /// A stirrup over (`x0`, `y0`)–(`x1`, `y1`): rounded corners and a 135° hook at the top left.
    fn stirrup(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        let r = mm(1.5).min((x1 - x0) / 3.0).min((y1 - y0) / 3.0).max(0.1);
        let mut pts = Vec::new();
        let corner = |cx: f32, cy: f32, a0: f32, pts: &mut Vec<[f32; 2]>| {
            for k in 0..=6 {
                let a = a0 + std::f32::consts::FRAC_PI_2 * k as f32 / 6.0;
                pts.push([cx + r * a.cos(), cy + r * a.sin()]);
            }
        };
        use std::f32::consts::PI;
        corner(x0 + r, y0 + r, PI, &mut pts);
        corner(x1 - r, y0 + r, 1.5 * PI, &mut pts);
        corner(x1 - r, y1 - r, 0.0, &mut pts);
        corner(x0 + r, y1 - r, 0.5 * PI, &mut pts);
        self.outline(&pts);
        // The hook: two ends bent in at 135°, side by side.
        let l = mm(3.5).min((x1 - x0) / 2.0);
        let (hx, hy) = (x0 + r * 0.3, y0 + r * 0.3);
        self.line(&[[hx, hy + mm(0.6)], [hx + l * 0.7, hy + mm(0.6) + l * 0.7]]);
        self.line(&[[hx + mm(0.6), hy], [hx + mm(0.6) + l * 0.7, hy + l * 0.7]]);
    }
    /// Short 45° strokes on the soil side of a channel's bed, drawn from its left bank to its right.
    fn soil_along(&mut self, bed: &[[f32; 2]]) {
        let (step, len) = (mm(2.0), mm(1.6));
        let mut carry = 0.0;
        for seg in bed.windows(2) {
            let ([x0, y0], [x1, y1]) = (seg[0], seg[1]);
            let (dx, dy) = (x1 - x0, y1 - y0);
            let l = (dx * dx + dy * dy).sqrt();
            if l < 0.01 {
                continue;
            }
            let (ux, uy) = (dx / l, dy / l);
            // Outward (the soil): to the left of the way along, on the page.
            let (nx, ny) = (-uy, ux);
            let (sx, sy) = ((nx - ux) * std::f32::consts::FRAC_1_SQRT_2, (ny - uy) * std::f32::consts::FRAC_1_SQRT_2);
            let mut d = carry;
            while d <= l {
                let (x, y) = (x0 + ux * d, y0 + uy * d);
                self.line(&[[x, y], [x + sx * len, y + sy * len]]);
                d += step;
            }
            carry = d - l;
        }
    }
    /// The water's surface across `x0`..`x1` at `y`, marked with ▽ above its middle and two short
    /// lines under it.
    fn water(&mut self, x0: f32, x1: f32, y: f32) {
        self.line(&[[x0, y], [x1, y]]);
        self.water_mark((x0 + x1) / 2.0, y);
    }
    /// The water-level mark on a surface at (`x`, `y`): a triangle pointing down onto it, and two
    /// short lines under it.
    fn water_mark(&mut self, x: f32, y: f32) {
        let (hw, ht) = (mm(1.4), mm(2.2));
        self.outline(&[[x, y], [x - hw, y - ht], [x + hw, y - ht]]);
        self.line(&[[x - mm(1.6), y + mm(0.9)], [x + mm(1.6), y + mm(0.9)]]);
        self.line(&[[x - mm(0.8), y + mm(1.8)], [x + mm(0.8), y + mm(1.8)]]);
    }
    /// An arrow from (`x0`, `y0`) with its filled head at (`x1`, `y1`).
    pub(super) fn arrow(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 0.01 {
            return;
        }
        let (ux, uy) = (dx / len, dy / len);
        let (l, hw) = (mm(2.2).min(len), mm(0.7));
        self.line(&[[x0, y0], [x1 - ux * l * 0.5, y1 - uy * l * 0.5]]);
        self.filled(&[[x1, y1], [x1 - ux * l - uy * hw, y1 - uy * l + ux * hw], [x1 - ux * l + uy * hw, y1 - uy * l - ux * hw]]);
    }
}

/// The usual sizes of a section, mm: a web's and a flange's thickness (or a wall's), the cover,
/// the bars along the top and the bottom, a bar's diameter.
pub fn usual(kind: SymbolKind) -> SymbolParams {
    use SymbolKind::*;
    match kind {
        SectionI => SymbolParams { t1: Some(1.2), t2: Some(1.8), ..Default::default() },
        SectionChannel => SymbolParams { t1: Some(1.4), t2: Some(1.8), ..Default::default() },
        SectionAngle => SymbolParams { t1: Some(1.8), ..Default::default() },
        SectionPipe => SymbolParams { t1: Some(1.4), ..Default::default() },
        SectionRebar => SymbolParams { cover: Some(2.5), top: Some(3), bottom: Some(3), bar: Some(1.6), ..Default::default() },
        ChannelRect | ChannelTriangle | ChannelParabolic | ChannelCulvert => SymbolParams { water: Some(60.0), ..Default::default() },
        ChannelTrapezoid | ChannelCompound => SymbolParams { water: Some(60.0), slope: Some(1.0), ..Default::default() },
        _ => SymbolParams::default(),
    }
}

/// The geometry of symbol `kind` with sizes `params` (unset: the usual) in a `w` × `h` frame.
pub fn geometry(kind: SymbolKind, w: f32, h: f32, params: &SymbolParams) -> Freeform {
    let u = usual(kind);
    let t1 = mm(params.t1.or(u.t1).unwrap_or(1.0));
    let t2 = mm(params.t2.or(u.t2).unwrap_or(1.0));
    use SymbolKind::*;
    let mut p = Pen(Vec::new());
    let (w, h) = (w.max(1.0), h.max(1.0));
    let cx = w / 2.0;
    match kind {
        SupportPin => {
            let r = mm(0.8);
            let base = (h - mm(2.2)).max(r * 2.0);
            let half = (w / 2.0).min(mm(4.0));
            p.outline(&[[cx, r], [cx - half, base], [cx + half, base]]);
            p.circle(cx, r, r);
            p.ground(0.0, w, base, mm(2.0).min(h - base), mm(2.0));
        }
        SupportRoller => {
            let wheel = mm(1.2);
            let tri = (h - mm(2.2) - 2.0 * wheel).max(mm(1.0));
            let half = (w / 2.0).min(mm(4.0));
            p.outline(&[[cx, 0.0], [cx - half, tri], [cx + half, tri]]);
            let gap = half * 0.55;
            p.circle(cx - gap, tri + wheel, wheel);
            p.circle(cx + gap, tri + wheel, wheel);
            p.ground(0.0, w, tri + 2.0 * wheel, mm(2.0).min(h - tri - 2.0 * wheel), mm(2.0));
        }
        SupportFixed => {
            p.line(&[[w, 0.0], [w, h]]);
            let mut y = 0.0;
            let d = w.min(mm(2.0));
            while y + d <= h + 0.01 {
                p.line(&[[w, y], [w - d, y + d]]);
                y += mm(2.0);
            }
        }
        SupportHinge => p.circle(cx, h / 2.0, (w.min(h) / 2.0).max(1.0)),
        SupportSpring => {
            let (top, bottom) = (mm(2.0), (h - mm(4.0)).max(mm(3.0)));
            let half = (w / 2.0 - mm(1.0)).clamp(mm(0.5), mm(1.8));
            let mut pts = vec![[cx, 0.0], [cx, top]];
            let turns = 6;
            for k in 0..turns {
                let y = top + (bottom - top) * (k as f32 + 0.5) / turns as f32;
                pts.push([if k % 2 == 0 { cx - half } else { cx + half }, y]);
            }
            pts.push([cx, bottom]);
            pts.push([cx, h - mm(2.2)]);
            p.line(&pts);
            p.ground(0.0, w, h - mm(2.2), mm(2.0), mm(2.0));
        }
        MemberBeam => p.line(&[[0.0, h / 2.0], [w, h / 2.0]]),
        MemberColumn => p.line(&[[cx, 0.0], [cx, h]]),
        MemberTruss => {
            // Pratt: verticals at the inner joints, diagonals sloping down to the middle.
            let n = ((w / mm(10.0)).round() as usize).clamp(2, 40);
            let x = |i: usize| w * i as f32 / n as f32;
            p.line(&[[0.0, h], [w, h]]);
            p.line(&[[x(1), 0.0], [x(n - 1), 0.0]]);
            p.line(&[[0.0, h], [x(1), 0.0]]);
            p.line(&[[w, h], [x(n - 1), 0.0]]);
            for i in 1..n {
                p.line(&[[x(i), 0.0], [x(i), h]]);
                let to = if 2 * i < n {
                    i + 1
                } else if 2 * i > n {
                    i - 1
                } else {
                    i
                };
                if to != i && (1..n).contains(&i) && to > 0 && to < n {
                    p.line(&[[x(i), 0.0], [x(to), h]]);
                }
            }
            let r = mm(0.7);
            for i in 0..=n {
                p.dot(x(i), h, r);
                if (1..n).contains(&i) {
                    p.dot(x(i), 0.0, r);
                }
            }
        }
        LoadPoint => p.arrow(cx, 0.0, cx, h),
        LoadUniform | LoadTriangular | LoadTrapezoidal => {
            // The top of the load at `x`: level, rising from nothing, or from 40 %.
            let top = |x: f32| match kind {
                LoadUniform => 0.0,
                LoadTriangular => h * (1.0 - x / w),
                _ => h * 0.6 * (1.0 - x / w),
            };
            p.line(&[[0.0, top(0.0)], [w, top(w)]]);
            let n = ((w / mm(5.0)).round() as usize).clamp(2, 200);
            for i in 0..=n {
                let x = w * i as f32 / n as f32;
                if h - top(x) > mm(1.0) {
                    p.arrow(x, top(x), x, h);
                }
            }
        }
        LoadMoment => {
            let (cy, r) = (h / 2.0, (w.min(h) / 2.0 - mm(1.0)).max(mm(1.0)));
            // Three quarters of a turn, clockwise on the page, its head at the end.
            let (a0, a1) = (0.75 * std::f32::consts::PI, 2.25 * std::f32::consts::PI);
            let steps = 24;
            let pts: Vec<[f32; 2]> =
                (0..=steps).map(|k| a0 + (a1 - a0) * k as f32 / steps as f32).map(|a| [cx + r * a.cos(), cy + r * a.sin()]).collect();
            p.line(&pts);
            let (ex, ey) = (cx + r * a1.cos(), cy + r * a1.sin());
            // Along the turn at its end.
            let (tx, ty) = (-a1.sin(), a1.cos());
            p.arrow(ex - tx * mm(2.2), ey - ty * mm(2.2), ex + tx * mm(0.4), ey + ty * mm(0.4));
            p.dot(cx, cy, mm(0.5));
        }
        AxisGrid => {
            let r = w / 2.0;
            p.circle(cx, r, (r - 0.5).max(1.0));
            p.dash_dot(cx, 2.0 * r, cx, h);
        }
        AxisCenter => p.dash_dot(0.0, h / 2.0, w, h / 2.0),
        SectionRect => p.outline(&[[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]),
        SectionI => {
            let (tw, tf) = (t1.min(w), t2.min(h / 2.0));
            let (a, b) = (cx - tw / 2.0, cx + tw / 2.0);
            p.filled(&[
                [0.0, 0.0],
                [w, 0.0],
                [w, tf],
                [b, tf],
                [b, h - tf],
                [w, h - tf],
                [w, h],
                [0.0, h],
                [0.0, h - tf],
                [a, h - tf],
                [a, tf],
                [0.0, tf],
            ]);
        }
        SectionChannel => {
            let (tw, tf) = (t1.min(w), t2.min(h / 2.0));
            p.filled(&[[0.0, 0.0], [w, 0.0], [w, tf], [tw, tf], [tw, h - tf], [w, h - tf], [w, h], [0.0, h]]);
        }
        SectionAngle => {
            let t = t1.min(w).min(h);
            p.filled(&[[0.0, 0.0], [t, 0.0], [t, h - t], [w, h - t], [w, h], [0.0, h]]);
        }
        SectionPipe => {
            // One ring: round the outside, across, back round the inside.
            let (r0, cy) = (w.min(h) / 2.0, h / 2.0);
            let r1 = (r0 - t1).max(0.0);
            let n = 48;
            let mut pts: Vec<[f32; 2]> = (0..=n).map(|k| k as f32 * TAU / n as f32).map(|a| [cx + r0 * a.cos(), cy + r0 * a.sin()]).collect();
            pts.extend((0..=n).rev().map(|k| k as f32 * TAU / n as f32).map(|a| [cx + r1 * a.cos(), cy + r1 * a.sin()]));
            p.filled(&pts);
        }
        SectionBar => p.dot(cx, h / 2.0, w.min(h) / 2.0),
        SectionStirrup => p.stirrup(0.0, 0.0, w, h),
        SectionRebar => {
            p.outline(&[[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]);
            let c = mm(params.cover.or(u.cover).unwrap_or(2.5)).min(w / 3.0).min(h / 3.0);
            p.stirrup(c, c, w - c, h - c);
            let r = (mm(params.bar.or(u.bar).unwrap_or(1.6)) / 2.0).min((w - 2.0 * c) / 4.0).max(0.5);
            // Bars inside the stirrup, touching it, spread across.
            let inset = c + mm(0.4) + r;
            for (count, y) in [(params.top.or(u.top).unwrap_or(3), inset), (params.bottom.or(u.bottom).unwrap_or(3), h - inset)] {
                let n = count.min(SymbolParams::MAX_BARS) as usize;
                for k in 0..n {
                    let x = if n == 1 { cx } else { inset + (w - 2.0 * inset) * k as f32 / (n - 1) as f32 };
                    p.dot(x, y, r);
                }
            }
        }
        ChannelRect | ChannelTrapezoid | ChannelTriangle | ChannelCompound | ChannelParabolic => {
            let m = params.slope.or(u.slope).unwrap_or(1.0).clamp(0.0, SymbolParams::MAX_SLOPE);
            let bed: Vec<[f32; 2]> = match kind {
                ChannelRect => vec![[0.0, 0.0], [0.0, h], [w, h], [w, 0.0]],
                ChannelTriangle => vec![[0.0, 0.0], [cx, h], [w, 0.0]],
                ChannelTrapezoid => {
                    // Its bed at least a fifth of its top width.
                    let run = (m * h).min(w * 0.4);
                    vec![[0.0, 0.0], [run, h], [w - run, h], [w, 0.0]]
                }
                ChannelCompound => {
                    // A main channel half the depth deep and two fifths of the width wide,
                    // between two flood plains (berms), every bank at 1 : m.
                    let berm = h * 0.5;
                    let bank = (m * berm).min(w * 0.12);
                    let (m0, m1) = (cx - w * 0.2, cx + w * 0.2);
                    let inner = (m * (h - berm)).min(w * 0.08);
                    vec![[0.0, 0.0], [bank, berm], [m0, berm], [m0 + inner, h], [m1 - inner, h], [m1, berm], [w - bank, berm], [w, 0.0]]
                }
                _ => (0..=24)
                    .map(|k| {
                        let x = w * k as f32 / 24.0;
                        let u = (x - cx) / cx.max(0.01);
                        [x, h * (1.0 - u * u)]
                    })
                    .collect(),
            };
            p.line(&bed);
            p.soil_along(&bed);
            let level = h * (1.0 - params.water.or(u.water).unwrap_or(60.0).clamp(0.0, 100.0) / 100.0);
            if let Some((x0, x1)) = crossing(&bed, level) {
                p.water(x0, x1, level);
            }
        }
        ChannelCulvert => {
            let (r, cy) = (w.min(h) / 2.0, h / 2.0);
            p.circle(cx, cy, r);
            let level = h * (1.0 - params.water.or(u.water).unwrap_or(60.0).clamp(0.0, 100.0) / 100.0);
            let half = (r * r - (level - cy) * (level - cy)).max(0.0).sqrt();
            if half > 0.01 {
                p.water(cx - half, cx + half, level);
            }
        }
        WaterLevel => p.water_mark(cx, mm(2.2)),
        HatchGround => p.ground(0.0, w, 0.0, h.min(mm(2.5)), mm(2.5)),
        HatchSoil => {
            p.line(&[[0.0, 0.0], [w, 0.0]]);
            let (s, l) = (mm(1.2), mm(1.5));
            let mut row = 0;
            let mut y = mm(3.0);
            while y + l <= h + 0.01 {
                let mut x = if row % 2 == 0 { mm(1.0) } else { mm(5.0) };
                while x + 2.0 * s + l <= w + 0.01 {
                    for k in 0..3 {
                        let x0 = x + k as f32 * s;
                        p.line(&[[x0, y + l], [x0 + l, y]]);
                    }
                    x += mm(8.0);
                }
                y += mm(5.0);
                row += 1;
            }
        }
        electrical => super::electrical::draw(&mut p, electrical, w, h),
    }
    Freeform { w, h, paths: p.0, ..Default::default() }.sanitized()
}

/// Where the level `y` meets a channel's bed, leftmost and rightmost (`None`: above its banks or
/// below its bed).
fn crossing(bed: &[[f32; 2]], y: f32) -> Option<(f32, f32)> {
    let mut xs = Vec::new();
    for seg in bed.windows(2) {
        let ([x0, y0], [x1, y1]) = (seg[0], seg[1]);
        if (y0 - y1).abs() < 1e-4 {
            if (y0 - y).abs() < 1e-4 {
                xs.extend([x0, x1]);
            }
            continue;
        }
        let t = (y - y0) / (y1 - y0);
        if (0.0..=1.0).contains(&t) {
            xs.push(x0 + (x1 - x0) * t);
        }
    }
    let lo = xs.iter().copied().fold(f32::MAX, f32::min);
    let hi = xs.iter().copied().fold(f32::MIN, f32::max);
    (hi - lo > 0.01).then_some((lo, hi))
}

/// Draw every symbol again for its frame.
pub(super) fn refresh(children: &mut [GroupChild]) {
    for c in children {
        if let InlineObject::Shape { w, h, freeform, extra: ShapeExtra { symbol: Some(kind), symbol_params, .. }, .. } = &mut c.obj {
            let g = geometry(*kind, *w, *h, &symbol_params.as_deref().copied().unwrap_or_default());
            if freeform.as_deref() != Some(&g) {
                *freeform = Some(Arc::new(g));
            }
        }
    }
}

/// The symbol member `o` is, if one.
pub(super) fn symbol_of(o: &InlineObject) -> Option<SymbolKind> {
    match o {
        InlineObject::Shape { extra: ShapeExtra { symbol: Some(kind), .. }, .. } => Some(*kind),
        _ => None,
    }
}

/// A symbol moved to (`x`, `y`) in its canvas: its anchor on the nearest snap point (mirrored
/// with the symbol; a turned symbol snaps its frame as any shape does). `None`: not a symbol.
pub(super) fn snapped_move(o: &InlineObject, g: &wordcraft_doc::para::CanvasGrid, x: f32, y: f32) -> Option<(f32, f32)> {
    let kind = symbol_of(o)?;
    let (w, h, f) = o.frame()?;
    if f.rot != 0.0 || !g.snap {
        return None;
    }
    let (mut ax, mut ay) = anchor(kind, w, h);
    if f.flip_h {
        ax = w - ax;
    }
    if f.flip_v {
        ay = h - ay;
    }
    Some((snap(g, x + ax) - ax, snap(g, y + ay) - ay))
}

/// `canvas.symbol`: symbol `kind` on the selected canvas: placed with its anchor at page point
/// (`x`, `y`) at its usual size, or drawn over (`x`, `y`, `width`, `height`); then picked, with its
/// usual label (`label` to give another, empty for none).
pub(super) fn symbol(s: &mut Session, v: &Value) -> CmdResult {
    let code = p::str(v, "kind").unwrap_or("");
    let kind = SymbolKind::parse(code).ok_or_else(|| {
        let all: Vec<&str> = SymbolKind::ALL.iter().map(|k| k.code()).collect();
        CmdError::Params(format!("`kind`: one of {}", all.join(", ")))
    })?;
    let (Some(px), Some(py)) = (p::f32(v, "x").filter(|x| x.is_finite()), p::f32(v, "y").filter(|y| y.is_finite())) else {
        return Err(CmdError::Params("a symbol goes at `x`, `y` on the canvas's page".into()));
    };
    let (pos, canvas, g) = selected_paper(s).ok_or_else(|| CmdError::Disabled("select a canvas first (Insert › Canvas)".into()))?;
    if matches!(canvas, InlineObject::Group { children, .. } if children.len() >= MAX_GROUP_CHILDREN) {
        return Err(CmdError::Failed("the canvas is full".into()));
    }
    let page = p::u64(v, "page").map_or(s.page_hint, |n| usize::try_from(n).unwrap_or(usize::MAX));
    let r = s
        .layout()
        .object(&pos, page)
        .filter(|h| h.page == page)
        .map(|h| h.rect)
        .ok_or_else(|| CmdError::Failed("the canvas isn't on that page".into()))?;
    let (lx, ly) = (px - r.x, py - r.y);
    let drawn = p::f32(v, "width").zip(p::f32(v, "height")).filter(|(w, h)| w.is_finite() && h.is_finite() && *w >= mm(1.0) && *h >= mm(1.0));
    let [x, y, w, h] = match drawn {
        Some((dw, dh)) => {
            let (x0, y0) = (snap(&g, lx), snap(&g, ly));
            let (x1, y1) = (snap(&g, lx + dw), snap(&g, ly + dh));
            [x0, y0, (x1 - x0).max(mm(1.0)), (y1 - y0).max(mm(1.0))]
        }
        None => {
            let (dw, dh) = default_size(kind);
            let (w, h) = (mm(dw), mm(dh));
            let (ax, ay) = anchor(kind, w, h);
            [snap(&g, lx) - ax, snap(&g, ly) - ay, w, h]
        }
    };
    let obj = InlineObject::Shape {
        kind: ShapeKind::Freeform,
        w,
        h,
        fill: Some(wordcraft_doc::fill::Fill::solid(INK)),
        stroke: Some(INK),
        stroke_width: stroke_width(kind),
        float: Float::default(),
        story: None,
        freeform: Some(Arc::new(geometry(kind, w, h, &SymbolParams::default()))),
        effects: Default::default(),
        extra: ShapeExtra { symbol: Some(kind), ..Default::default() },
    };
    let mut index = 0;
    edit_canvas(s, &pos, |_, _, children| {
        index = children.len();
        children.push(GroupChild { x: x.clamp(-MAX_SIDE, MAX_SIDE), y: y.clamp(-MAX_SIDE, MAX_SIDE), obj });
    })?;
    s.member = Some(CanvasMember { sel: s.sel.clone(), index, also: Vec::new() });
    let label = match (p::str(v, "label"), default_label(kind)) {
        (Some(text), Some((_, pos))) => Some((text.to_string(), pos)),
        (Some(text), None) => Some((text.to_string(), LabelPos::Center)),
        (None, Some((text, pos))) => Some((text.to_string(), pos)),
        (None, None) => None,
    };
    if let Some((text, pos)) = label.filter(|(t, _)| !t.trim().is_empty()) {
        super::label::label(s, &json!({"text": text, "position": pos.name()}))?;
    }
    Ok(json!({"index": index, "kind": kind.code()}))
}

/// Whether `kind` is an open channel (or a culvert), with a water level.
pub fn is_channel(kind: SymbolKind) -> bool {
    use SymbolKind::*;
    matches!(kind, ChannelRect | ChannelTrapezoid | ChannelTriangle | ChannelCompound | ChannelParabolic | ChannelCulvert)
}

/// The section picked in the canvas, its sizes with the usual ones filled in.
pub fn picked_section(s: &Session) -> Option<(SymbolKind, SymbolParams)> {
    let (_, _, obj) = super::selected_member(s)?;
    let InlineObject::Shape { extra: e @ ShapeExtra { symbol: Some(kind), .. }, .. } = obj else { return None };
    let u = usual(*kind);
    if u.is_empty() {
        return None;
    }
    let p = e.params();
    Some((
        *kind,
        SymbolParams {
            t1: p.t1.or(u.t1),
            t2: p.t2.or(u.t2),
            cover: p.cover.or(u.cover),
            top: p.top.or(u.top),
            bottom: p.bottom.or(u.bottom),
            bar: p.bar.or(u.bar),
            water: p.water.or(u.water),
            slope: p.slope.or(u.slope),
        },
    ))
}

pub(super) fn no_section(s: &Session) -> Option<&'static str> {
    if picked_section(s).is_some() { None } else { Some("pick a section or an open channel in the canvas first") }
}

/// `canvas.section`: the picked section's sizes, mm on the page: `web` and `flange` (I, channel),
/// `wall` (angle, pipe), `cover`, `top`, `bottom` and `bar` (reinforced section). Its width and
/// height are its frame's.
pub(super) fn section(s: &mut Session, v: &Value) -> CmdResult {
    let (kind, _) = picked_section(s).ok_or_else(|| CmdError::Disabled("pick a section or an open channel in the canvas first".into()))?;
    let (pos, index, _) = super::selected_member(s).ok_or_else(|| CmdError::Disabled("pick a section first".into()))?;
    let size = |k: &str| -> Result<Option<f32>, CmdError> {
        match p::f32(v, k) {
            Some(x) if x.is_finite() && x > 0.0 => Ok(Some(x.clamp(0.1, 100.0))),
            Some(_) => Err(CmdError::Params(format!("`{k}`: millimetres, more than 0"))),
            None => Ok(None),
        }
    };
    let count = |k: &str| p::u64(v, k).map(|n| n.min(u64::from(SymbolParams::MAX_BARS)) as u8);
    let (web, flange, wall, cover, bar) = (size("web")?, size("flange")?, size("wall")?, size("cover")?, size("bar")?);
    let (top, bottom) = (count("top"), count("bottom"));
    let ratio = |k: &str, hi: f32| -> Result<Option<f32>, CmdError> {
        match p::f32(v, k) {
            Some(x) if x.is_finite() && x >= 0.0 => Ok(Some(x.min(hi))),
            Some(_) => Err(CmdError::Params(format!("`{k}`: 0 or more"))),
            None => Ok(None),
        }
    };
    let (water, slope) = (ratio("water", 100.0)?, ratio("slope", SymbolParams::MAX_SLOPE)?);
    edit_canvas(s, &pos, |_, _, children| {
        let Some(InlineObject::Shape { extra, .. }) = children.get_mut(index).map(|c| &mut c.obj) else { return };
        let p = extra.symbol_params.get_or_insert_with(Default::default);
        match kind {
            SymbolKind::SectionI | SymbolKind::SectionChannel => {
                p.t1 = web.or(p.t1);
                p.t2 = flange.or(p.t2);
            }
            SymbolKind::SectionAngle | SymbolKind::SectionPipe => p.t1 = wall.or(p.t1),
            k if is_channel(k) => {
                p.water = water.or(p.water);
                p.slope = slope.or(p.slope);
            }
            _ => {
                p.cover = cover.or(p.cover);
                p.bar = bar.or(p.bar);
                p.top = top.or(p.top);
                p.bottom = bottom.or(p.bottom);
            }
        }
    })?;
    let (_, now) = picked_section(s).ok_or_else(|| CmdError::Failed("the section is gone".into()))?;
    Ok(
        json!({"kind": kind.code(), "web": now.t1, "flange": now.t2, "cover": now.cover, "top": now.top, "bottom": now.bottom, "bar": now.bar, "water": now.water, "slope": now.slope}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const MM: f32 = 72.0 / 25.4;

    fn canvas() -> (Session, wordcraft_geom::Rect) {
        let mut s = Session::new(wordcraft_doc::Document::new());
        s.run("insert.canvasBlock", &json!({"height": 190})).unwrap();
        let (pos, _, _) = selected_paper(&s).unwrap();
        let f = s.layout().object(&pos, 0).unwrap().rect;
        (s, f)
    }

    fn members(s: &Session) -> Vec<GroupChild> {
        let (_, c, _) = selected_paper(s).unwrap();
        let InlineObject::Group { children, .. } = c else { panic!() };
        children.clone()
    }

    /// The anchor of member `c` in the canvas, mm.
    fn anchored(c: &GroupChild) -> (f32, f32) {
        let kind = symbol_of(&c.obj).unwrap();
        let (w, h, _) = c.obj.frame().unwrap();
        let (ax, ay) = anchor(kind, w, h);
        (((c.x + ax) / MM * 100.0).round() / 100.0, ((c.y + ay) / MM * 100.0).round() / 100.0)
    }

    /// Every symbol, placed with a click: its anchor on the nearest snap point, at its usual
    /// size, with its usual label; drawn finite, within reach of its frame.
    #[test]
    fn every_symbol_is_placed_by_its_anchor() {
        let (mut s, f) = canvas();
        for (i, kind) in SymbolKind::ALL.into_iter().enumerate() {
            let (x, y) = (10.0 + (i % 5) as f32 * 30.0, 15.0 + (i / 5) as f32 * 25.0);
            s.run("canvas.symbol", &json!({"kind": kind.code(), "x": f.x + (x + 0.3) * MM, "y": f.y + (y - 0.4) * MM, "page": 0})).unwrap();
            let m = members(&s);
            let c = m.iter().rev().find(|c| symbol_of(&c.obj) == Some(kind)).unwrap();
            assert_eq!(anchored(c), (x, y), "{}", kind.code());
            let (w, h, _) = c.obj.frame().unwrap();
            let (dw, dh) = default_size(kind);
            assert!(((w / MM) - dw).abs() < 0.01 && ((h / MM) - dh).abs() < 0.01, "{} {} {} vs {dw} {dh}", kind.code(), w / MM, h / MM);
            let InlineObject::Shape { freeform: Some(ff), .. } = &c.obj else { panic!() };
            assert!(!ff.paths.is_empty(), "{}", kind.code());
            for pt in ff.paths.iter().flat_map(|p| p.pts.iter()) {
                assert!(pt[0] > -MM * 3.0 && pt[0] < w + MM * 3.0 && pt[1] > -MM * 3.0 && pt[1] < h + MM * 3.0, "{}: {pt:?}", kind.code());
            }
            let want = default_label(kind).map(|(t, p)| (t.to_string(), p));
            assert_eq!(crate::cmd::canvas::picked_label(&s), want, "{}", kind.code());
        }
        assert!(s.run("canvas.symbol", &json!({"kind": "support.wheel", "x": f.x, "y": f.y, "page": 0})).is_err());
        // The command's help names every symbol.
        let registry = crate::cmd::registry();
        let spec = registry.get("canvas.symbol").unwrap();
        for kind in SymbolKind::ALL {
            assert!(spec.params.contains(kind.code()), "{} missing from canvas.symbol's params", kind.code());
        }
    }

    /// The electrical symbols: each has a code of its own that reads back, is drawn inside its
    /// frame at any size, and those on a wire have their terminals on the frame's sides at the
    /// level of their anchor, so a connector meets them.
    #[test]
    fn electrical_symbols_are_drawn_in_their_frames() {
        let electrical: Vec<SymbolKind> = SymbolKind::ALL.into_iter().filter(|k| k.is_electrical()).collect();
        assert_eq!(electrical.len(), 46);
        for kind in electrical {
            assert_eq!(SymbolKind::parse(kind.code()), Some(kind));
            let (dw, dh) = default_size(kind);
            for scale in [1.0, 3.0] {
                let (w, h) = (dw * MM * scale, dh * MM * scale);
                let g = geometry(kind, w, h, &SymbolParams::default());
                assert!(!g.paths.is_empty(), "{}", kind.code());
                for pt in g.paths.iter().flat_map(|p| p.pts.iter()) {
                    assert!(pt[0].is_finite() && pt[1].is_finite(), "{}", kind.code());
                    assert!(
                        pt[0] > -0.6 && pt[0] < w + 0.6 && pt[1] > -0.6 && pt[1] < h + 0.6,
                        "{} at ×{scale}: {pt:?} outside {w}×{h}",
                        kind.code()
                    );
                }
                let (ax, ay) = anchor(kind, w, h);
                assert!((0.0..=w).contains(&ax) && (0.0..=h).contains(&ay), "{}", kind.code());
            }
        }
        // A component on a wire: something is drawn at its anchor (the left terminal) and at the
        // same level on the right side.
        for code in ["elec.resistor", "elec.capacitor", "elec.inductor", "elec.diode", "elec.led", "elec.switch", "elec.fuse", "elec.battery"] {
            let kind = SymbolKind::parse(code).unwrap();
            let (dw, dh) = default_size(kind);
            let (w, h) = (dw * MM, dh * MM);
            let (ax, ay) = anchor(kind, w, h);
            let g = geometry(kind, w, h, &SymbolParams::default());
            let touches = |x: f32| g.paths.iter().flat_map(|p| p.pts.iter()).any(|pt| (pt[0] - x).abs() < 0.05 && (pt[1] - ay).abs() < 0.05);
            assert_eq!(ax, 0.0, "{code}");
            assert!(touches(0.0) && touches(w), "{code}: its terminals are not on its sides");
        }
    }

    /// Made larger, its small parts keep their size: a longer truss gets more panels, a wider
    /// uniform load more arrows; the arrowheads stay as they were.
    #[test]
    fn a_symbol_keeps_its_parts_when_stretched() {
        let (mut s, f) = canvas();
        s.run("canvas.symbol", &json!({"kind": "member.truss", "x": f.x + 10.0 * MM, "y": f.y + 30.0 * MM, "page": 0})).unwrap();
        s.run("canvas.symbol", &json!({"kind": "load.uniform", "x": f.x + 10.0 * MM, "y": f.y + 60.0 * MM, "page": 0, "label": ""})).unwrap();
        let paths = |s: &Session, i: usize| {
            let InlineObject::Shape { freeform: Some(ff), .. } = &members(s)[i].obj else { panic!() };
            ff.paths.clone()
        };
        let joints = |s: &Session| paths(s, 0).iter().filter(|p| p.closed).count();
        assert_eq!(joints(&s), 5 + 3, "4 panels: 5 joints below, 3 above");
        let head = |s: &Session| {
            let p = paths(s, 1).into_iter().find(|p| p.closed).unwrap();
            (p.pts[1][0] - p.pts[2][0]).abs()
        };
        let (heads, before) = (paths(&s, 1).iter().filter(|p| p.closed).count(), head(&s));
        for (i, wider) in [(0, 80.0), (1, 80.0)] {
            s.run("select.member", &json!({"index": i})).unwrap();
            let (_, _, o) = crate::cmd::canvas::selected_member(&s).unwrap();
            let (_, h, _) = o.frame().unwrap();
            let c = &members(&s)[i];
            s.run("arrange.bounds", &json!({"page": 0, "x": f.x + c.x, "y": f.y + c.y, "width": wider * MM, "height": h})).unwrap();
        }
        assert_eq!(joints(&s), 9 + 7, "8 panels");
        assert_eq!(paths(&s, 1).iter().filter(|p| p.closed).count(), heads * 2 - 1, "twice the arrows");
        assert!((head(&s) - before).abs() < 0.01, "the arrowheads keep their size");
    }

    /// Moved, a symbol's anchor goes to the nearest snap point.
    #[test]
    fn a_symbol_moves_by_its_anchor() {
        let (mut s, f) = canvas();
        s.run("canvas.grid", &json!({"snapStep": 5})).unwrap();
        s.run("canvas.symbol", &json!({"kind": "support.pin", "x": f.x + 20.0 * MM, "y": f.y + 20.0 * MM, "page": 0})).unwrap();
        assert_eq!(anchored(&members(&s)[0]), (20.0, 20.0));
        s.run("select.member", &json!({"index": 0})).unwrap();
        let c = &members(&s)[0];
        s.run("arrange.bounds", &json!({"page": 0, "x": f.x + c.x + 12.0 * MM, "y": f.y + c.y + 6.0 * MM})).unwrap();
        assert_eq!(anchored(&members(&s)[0]), (30.0, 25.0));
    }

    /// Canvas › Rotate 90° and Flip turn and mirror the picked symbol (a fixed support on the
    /// other side, a load from below), not the canvas.
    #[test]
    fn a_picked_symbol_turns_and_flips() {
        let (mut s, f) = canvas();
        s.run("canvas.symbol", &json!({"kind": "support.fixed", "x": f.x + 20.0 * MM, "y": f.y + 20.0 * MM, "page": 0})).unwrap();
        s.run("arrange.rotate", &json!({"direction": "right"})).unwrap();
        s.run("arrange.rotate", &json!({"direction": "flipH"})).unwrap();
        let (_, canvas, _) = selected_paper(&s).unwrap();
        assert_eq!(canvas.frame().map(|f| (f.2.rot, f.2.flip_h)), Some((0.0, false)), "the canvas stays");
        let m = members(&s);
        let (_, _, f2) = m[0].obj.frame().unwrap();
        assert_eq!((f2.rot, f2.flip_h), (270.0, true));
    }

    /// A grid axis's name sits in its bubble, also when the axis is turned to run across.
    #[test]
    fn a_grid_axis_is_named_in_its_bubble() {
        let (mut s, f) = canvas();
        s.run("canvas.symbol", &json!({"kind": "axis.grid", "x": f.x + 30.0 * MM, "y": f.y + 20.0 * MM, "page": 0})).unwrap();
        let centre = |s: &Session| {
            let m = members(s);
            let l = m.iter().find(|c| crate::cmd::canvas::is_label(c).is_some()).unwrap();
            let (w, h, _) = l.obj.frame().unwrap();
            (((l.x + w / 2.0) / MM * 100.0).round() / 100.0, ((l.y + h / 2.0) / MM * 100.0).round() / 100.0)
        };
        assert_eq!(centre(&s), (30.0, 20.0), "the bubble is its anchor");
        s.run("canvas.label", &json!({"text": "B"})).unwrap();
        assert_eq!(crate::cmd::canvas::picked_label(&s), Some(("B".into(), LabelPos::Center)));
        // Turned a quarter right: the bubble goes to the right-hand end of the line.
        s.run("arrange.rotate", &json!({"direction": "right"})).unwrap();
        let c = &members(&s)[0];
        let (w, h, _) = c.obj.frame().unwrap();
        let want = (((c.x + w / 2.0 + (h / 2.0 - w / 2.0)) / MM * 100.0).round() / 100.0, ((c.y + h / 2.0) / MM * 100.0).round() / 100.0);
        assert_eq!(centre(&s), want);
    }

    /// Canvas › Section: a steel section's thicknesses and a reinforced section's cover and bars
    /// change its drawing, and come back from a file.
    #[test]
    fn a_section_has_its_sizes() {
        let (mut s, f) = canvas();
        s.run("canvas.symbol", &json!({"kind": "section.rebar", "x": f.x + 30.0 * MM, "y": f.y + 30.0 * MM, "page": 0})).unwrap();
        let bars = |s: &Session| {
            let InlineObject::Shape { freeform: Some(ff), .. } = &members(s)[0].obj else { panic!() };
            ff.paths.iter().filter(|p| p.closed).count()
        };
        assert_eq!(bars(&s), 6, "three along the top, three along the bottom");
        let r = s.run("canvas.section", &json!({"top": 2, "bottom": 4, "cover": 3})).unwrap();
        assert_eq!((r["top"].clone(), r["bottom"].clone(), r["cover"].clone()), (json!(2), json!(4), json!(3.0)));
        assert_eq!(bars(&s), 6);
        s.run("canvas.section", &json!({"bottom": 99})).unwrap();
        assert_eq!(bars(&s), 2 + SymbolParams::MAX_BARS as usize, "at most 20 in a row");
        assert!(s.run("canvas.section", &json!({"cover": -1})).is_err());
        // A steel I: its web.
        s.run("canvas.symbol", &json!({"kind": "section.i", "x": f.x + 80.0 * MM, "y": f.y + 30.0 * MM, "page": 0})).unwrap();
        s.run("canvas.section", &json!({"web": 3, "flange": 4})).unwrap();
        let web = |s: &Session| {
            let m = members(s);
            let c = m.iter().find(|c| symbol_of(&c.obj) == Some(SymbolKind::SectionI)).unwrap();
            let InlineObject::Shape { freeform: Some(ff), .. } = &c.obj else { panic!() };
            ((ff.paths[0].pts[3][0] - ff.paths[0].pts[10][0]) / MM * 100.0).round() / 100.0
        };
        assert_eq!(web(&s), 3.0);
        // Saved and read: the same sizes.
        let bytes = wordcraft_docx::write(&s.doc).unwrap();
        let doc = wordcraft_docx::read(&bytes).unwrap();
        let canvas = doc.para(wordcraft_doc::StoryRef::Body, &wordcraft_doc::Path::top(0)).and_then(|p| p.objects.first().cloned()).unwrap();
        let InlineObject::Group { children, .. } = canvas else { panic!() };
        let params: Vec<SymbolParams> = children
            .iter()
            .filter_map(|c| match &c.obj {
                InlineObject::Shape { extra: e @ ShapeExtra { symbol: Some(_), .. }, .. } => Some(e.params()),
                _ => None,
            })
            .collect();
        assert_eq!(params[0], SymbolParams { cover: Some(3.0), top: Some(2), bottom: Some(SymbolParams::MAX_BARS), ..Default::default() });
        assert_eq!(params[1], SymbolParams { t1: Some(3.0), t2: Some(4.0), ..Default::default() });
    }

    /// An open channel: its bed with soil strokes outside it, and the water's surface across it
    /// at the depth set (percent), marked ▽; a trapezoid's banks follow its side slope.
    #[test]
    fn an_open_channel_has_its_water_and_banks() {
        let (mut s, f) = canvas();
        s.run("canvas.symbol", &json!({"kind": "channel.trapezoid", "x": f.x + 50.0 * MM, "y": f.y + 40.0 * MM, "page": 0})).unwrap();
        assert_eq!(anchored(&members(&s)[0]), (50.0, 40.0), "its invert where it was put");
        // The surface: the longest straight line across, at 60 % of 15 mm deep, banks at 1 : 1.
        let surface = |s: &Session| {
            let InlineObject::Shape { freeform: Some(ff), .. } = &members(s)[0].obj else { panic!() };
            let mut best = (0.0f32, 0.0f32, 0.0f32);
            for p in &ff.paths {
                if let [a, b] = p.pts.as_slice()
                    && (a[1] - b[1]).abs() < 0.01
                    && (b[0] - a[0]).abs() > best.1 - best.0
                {
                    best = (a[0].min(b[0]), a[0].max(b[0]), a[1]);
                }
            }
            let r = |v: f32| (v / MM * 100.0).round() / 100.0;
            (r(best.0), r(best.1), r(best.2))
        };
        // 40 mm wide at the top, 15 mm deep, 1 : 1: the water 9 mm deep, 6 mm below the top.
        assert_eq!(surface(&s), (6.0, 34.0, 6.0));
        s.run("select.member", &json!({"index": 0})).unwrap();
        let r = s.run("canvas.section", &json!({"water": 100, "slope": 0.5})).unwrap();
        assert_eq!((r["water"].clone(), r["slope"].clone()), (json!(100.0), json!(0.5)));
        assert_eq!(surface(&s), (0.0, 40.0, 0.0), "full to the brim: right across the top");
        s.run("canvas.section", &json!({"water": 40})).unwrap();
        // Banks at 1 : 0.5: 7.5 mm in at the bed, 6 mm deep water 9 mm below the top.
        assert_eq!(surface(&s), (4.5, 35.5, 9.0));
        assert!(s.run("canvas.section", &json!({"water": -5})).is_err());
        // Saved and read back.
        let bytes = wordcraft_docx::write(&s.doc).unwrap();
        let doc = wordcraft_docx::read(&bytes).unwrap();
        let canvas = doc.para(wordcraft_doc::StoryRef::Body, &wordcraft_doc::Path::top(0)).and_then(|p| p.objects.first().cloned()).unwrap();
        let InlineObject::Group { children, .. } = canvas else { panic!() };
        let InlineObject::Shape { extra, .. } = &children[0].obj else { panic!() };
        assert_eq!((extra.symbol, extra.params().water, extra.params().slope), (Some(SymbolKind::ChannelTrapezoid), Some(40.0), Some(0.5)));
    }

    /// A culvert's water is a chord across it; a compound channel's water fills the main channel
    /// up onto the flood plains.
    #[test]
    fn culverts_and_compound_channels_hold_water() {
        assert!(crossing(&[[0.0, 0.0], [10.0, 10.0], [20.0, 0.0]], 5.0) == Some((5.0, 15.0)));
        assert!(crossing(&[[0.0, 0.0], [10.0, 10.0], [20.0, 0.0]], 12.0).is_none(), "below the bed");
        let g = geometry(SymbolKind::ChannelCulvert, 20.0 * MM, 20.0 * MM, &SymbolParams { water: Some(50.0), ..Default::default() });
        let chord = g.paths.iter().find(|p| p.pts.len() == 2 && (p.pts[1][0] - p.pts[0][0]).abs() > 19.0 * MM).map(|p| p.pts[0][1] / MM);
        assert!(chord.is_some_and(|y| (y - 10.0).abs() < 0.01), "half full: across the middle {chord:?}");
        // Water at 75 %: above the berms (half the depth), across both flood plains to the outer
        // banks (1 : 1, but at most 12 % of the width, 7.2 mm, in: 3.6 mm in at 4 mm down).
        let g = geometry(SymbolKind::ChannelCompound, 60.0 * MM, 16.0 * MM, &SymbolParams { water: Some(75.0), ..Default::default() });
        let widest = g
            .paths
            .iter()
            .filter(|p| p.pts.len() == 2 && (p.pts[0][1] - p.pts[1][1]).abs() < 0.01 && p.pts[0][1] > 0.1)
            .map(|p| (p.pts[1][0] - p.pts[0][0]).abs() / MM)
            .fold(0.0f32, f32::max);
        assert!((widest - (60.0 - 2.0 * 3.6)).abs() < 0.05, "{widest}");
    }

    /// Saved as DOCX: a freeform named "Symbol <code>", read back as the same symbol.
    #[test]
    fn a_symbol_round_trips_through_docx() {
        let (mut s, f) = canvas();
        s.run("canvas.symbol", &json!({"kind": "support.roller", "x": f.x + 20.0 * MM, "y": f.y + 20.0 * MM, "page": 0})).unwrap();
        let bytes = wordcraft_docx::write(&s.doc).unwrap();
        let doc = wordcraft_docx::read(&bytes).unwrap();
        let canvas = doc.para(wordcraft_doc::StoryRef::Body, &wordcraft_doc::Path::top(0)).and_then(|p| p.objects.first().cloned()).unwrap();
        let InlineObject::Group { children, .. } = canvas else { panic!() };
        assert_eq!(symbol_of(&children[0].obj), Some(SymbolKind::SupportRoller));
    }

    /// The electrical symbols too: each comes back from a DOCX as itself, drawn as before.
    #[test]
    fn electrical_symbols_round_trip_through_docx() {
        let (mut s, f) = canvas();
        let electrical: Vec<SymbolKind> = SymbolKind::ALL.into_iter().filter(|k| k.is_electrical()).collect();
        for (i, kind) in electrical.iter().enumerate() {
            let (x, y) = (10.0 + (i % 8) as f32 * 18.0, 15.0 + (i / 8) as f32 * 20.0);
            s.run("canvas.symbol", &json!({"kind": kind.code(), "x": f.x + x * MM, "y": f.y + y * MM, "page": 0})).unwrap();
        }
        let before = members(&s);
        assert_eq!(before.len(), electrical.len());
        let bytes = wordcraft_docx::write(&s.doc).unwrap();
        let doc = wordcraft_docx::read(&bytes).unwrap();
        let canvas = doc.para(wordcraft_doc::StoryRef::Body, &wordcraft_doc::Path::top(0)).and_then(|p| p.objects.first().cloned()).unwrap();
        let InlineObject::Group { children, .. } = canvas else { panic!() };
        assert_eq!(children.len(), electrical.len());
        for ((kind, was), now) in electrical.iter().zip(&before).zip(&children) {
            assert_eq!(symbol_of(&now.obj), Some(*kind), "{}", kind.code());
            let (InlineObject::Shape { freeform: Some(a), .. }, InlineObject::Shape { freeform: Some(b), .. }) = (&was.obj, &now.obj) else {
                panic!()
            };
            assert_eq!(a.paths.len(), b.paths.len(), "{}", kind.code());
        }
    }
}
