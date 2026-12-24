//! Electrical-engineering symbols in a canvas (Canvas › Electrical Engineering): sources,
//! passive components, switches and protection, semiconductors, machines and meters,
//! installation symbols and wiring. They are symbols like the civil ones ([`super::symbol`]):
//! freeforms drawn for their frame, placed and snapped by an anchor (a terminal, or the middle
//! of a round symbol). The drawings are this project's own, of the shapes the public standards
//! describe (IEC 60617 and the common textbook forms); letters in meters and machines are
//! strokes, since a symbol is geometry only.

use std::f32::consts::{PI, TAU};

use wordcraft_doc::connector::SymbolKind;

use super::paper::mm;
use super::symbol::Pen;

/// A symbol's size when it is placed with a click, mm.
pub(super) fn size(kind: SymbolKind) -> (f32, f32) {
    use SymbolKind::*;
    match kind {
        ElecCell | ElecCapacitor | ElecCapacitorPolar => (8.0, 8.0),
        ElecBattery => (12.0, 8.0),
        ElecDcSource | ElecAcSource | ElecCurrentSource => (10.0, 10.0),
        ElecGround | ElecChassis => (8.0, 7.0),
        ElecResistor | ElecResistorZigzag | ElecInductor => (14.0, 5.0),
        ElecVariableResistor | ElecPotentiometer => (14.0, 9.0),
        ElecTransformer => (14.0, 14.0),
        ElecFuse => (12.0, 4.0),
        ElecLamp => (9.0, 9.0),
        ElecSwitch | ElecSwitchClosed | ElecBreaker | ElecIsolator => (12.0, 6.0),
        ElecSwitchTwoWay => (12.0, 9.0),
        ElecPushButton => (12.0, 8.0),
        ElecContactNo | ElecContactNc => (10.0, 8.0),
        ElecRelayCoil => (10.0, 10.0),
        ElecDiode | ElecZener => (10.0, 6.0),
        ElecLed => (10.0, 9.0),
        ElecThyristor => (10.0, 8.0),
        ElecNpn | ElecPnp => (10.0, 10.0),
        ElecOpamp => (14.0, 12.0),
        ElecMotor | ElecGenerator | ElecVoltmeter | ElecAmmeter | ElecWattmeter => (10.0, 10.0),
        ElecSocket => (8.0, 6.0),
        ElecWallSwitch => (8.0, 8.0),
        ElecDistributionBoard => (14.0, 8.0),
        ElecAntenna => (8.0, 10.0),
        ElecWire => (14.0, 2.0),
        ElecJunction => (2.0, 2.0),
        ElecCrossing => (8.0, 8.0),
        ElecTerminal => (2.4, 2.4),
        // Not an electrical symbol: the size of a small square.
        _ => (10.0, 10.0),
    }
}

/// How far down its frame a symbol's wire runs, as a part of the height.
fn wire_level(kind: SymbolKind) -> f32 {
    use SymbolKind::*;
    match kind {
        ElecPotentiometer => 0.7,
        ElecInductor => 0.8,
        ElecSwitch | ElecSwitchClosed | ElecBreaker | ElecIsolator | ElecPushButton => 0.8,
        ElecLed => 0.65,
        ElecThyristor => 0.4,
        _ => 0.5,
    }
}

/// The point that is placed and snapped: the left terminal of a component on a wire, the top of
/// an earth, a coil or an aerial's foot, the middle of a round symbol.
pub(super) fn anchor(kind: SymbolKind, w: f32, h: f32) -> (f32, f32) {
    use SymbolKind::*;
    match kind {
        ElecGround | ElecChassis | ElecRelayCoil => (w / 2.0, 0.0),
        ElecAntenna => (w / 2.0, h),
        ElecTransformer => (0.0, h * 0.1),
        ElecMotor
        | ElecGenerator
        | ElecVoltmeter
        | ElecAmmeter
        | ElecWattmeter
        | ElecLamp
        | ElecJunction
        | ElecTerminal
        | ElecCrossing
        | ElecWallSwitch
        | ElecDistributionBoard
        | ElecSocket => (w / 2.0, h / 2.0),
        _ => (0.0, h * wire_level(kind)),
    }
}

/// Points along an ellipse's arc from angle `a0` to `a1` (radians, clockwise on the page).
fn arc(cx: f32, cy: f32, rx: f32, ry: f32, a0: f32, a1: f32) -> Vec<[f32; 2]> {
    const STEPS: usize = 10;
    (0..=STEPS).map(|k| a0 + (a1 - a0) * k as f32 / STEPS as f32).map(|a| [cx + rx * a.cos(), cy + ry * a.sin()]).collect()
}

/// A full ellipse, as an outline.
fn ellipse(p: &mut Pen, cx: f32, cy: f32, rx: f32, ry: f32) {
    let pts: Vec<[f32; 2]> = (0..20).map(|k| k as f32 * TAU / 20.0).map(|a| [cx + rx * a.cos(), cy + ry * a.sin()]).collect();
    p.outline(&pts);
}

/// A letter of a meter or machine, as strokes in the box around (`cx`, `cy`) of half-size `s`.
fn letter(p: &mut Pen, ch: char, cx: f32, cy: f32, s: f32) {
    let at = |x: f32, y: f32| [cx + x * s, cy + y * s];
    match ch {
        'M' => p.line(&[at(-0.8, 1.0), at(-0.8, -1.0), at(0.0, 0.3), at(0.8, -1.0), at(0.8, 1.0)]),
        'V' => p.line(&[at(-0.8, -1.0), at(0.0, 1.0), at(0.8, -1.0)]),
        'W' => p.line(&[at(-1.0, -1.0), at(-0.5, 1.0), at(0.0, -0.2), at(0.5, 1.0), at(1.0, -1.0)]),
        'A' => {
            p.line(&[at(-0.8, 1.0), at(0.0, -1.0), at(0.8, 1.0)]);
            p.line(&[at(-0.48, 0.2), at(0.48, 0.2)]);
        }
        'G' => {
            let mut pts = arc(cx, cy, s * 0.85, s, -PI * 0.25, -PI * 1.75);
            pts.push(at(0.85, 0.1));
            pts.push(at(0.1, 0.1));
            p.line(&pts);
        }
        _ => {}
    }
}

/// A diode on the wire at `y`: its triangle from `x0` to `x1` and the bar at `x1`, with leads to
/// the frame's sides. Gives back the half-height of the bar.
fn diode(p: &mut Pen, w: f32, y: f32, half: f32) -> (f32, f32) {
    let (x0, x1) = (w * 0.3, w * 0.7);
    p.line(&[[0.0, y], [x0, y]]);
    p.line(&[[x1, y], [w, y]]);
    p.outline(&[[x0, y - half], [x1, y], [x0, y + half]]);
    (x0, x1)
}

/// A switch on the wire at `y`: leads, the two contacts and the blade to (`bx`, `by`). Gives
/// back the contacts' places.
fn switch(p: &mut Pen, w: f32, y: f32, bx: f32, by: f32) -> (f32, f32) {
    let (a, b) = (w * 0.25, w * 0.75);
    let r = mm(0.45);
    p.line(&[[0.0, y], [a - r, y]]);
    p.line(&[[b + r, y], [w, y]]);
    p.circle(a, y, r);
    p.circle(b, y, r);
    p.line(&[[a, y], [bx, by]]);
    (a, b)
}

/// The geometry of electrical symbol `kind` in a `w` × `h` frame.
#[allow(clippy::cognitive_complexity)] // One arm a symbol; the arms are short and independent.
pub(super) fn draw(p: &mut Pen, kind: SymbolKind, w: f32, h: f32) {
    use SymbolKind::*;
    let (cx, cy) = (w / 2.0, h / 2.0);
    let y = h * wire_level(kind);
    let r = cx.min(cy);
    match kind {
        ElecCell => {
            p.line(&[[0.0, y], [w * 0.4, y]]);
            p.line(&[[w * 0.6, y], [w, y]]);
            p.line(&[[w * 0.4, 0.0], [w * 0.4, h]]);
            p.line(&[[w * 0.6, h * 0.25], [w * 0.6, h * 0.75]]);
        }
        ElecBattery => {
            p.line(&[[0.0, y], [w * 0.3, y]]);
            p.line(&[[w * 0.7, y], [w, y]]);
            for (x, long) in [(0.3, true), (0.42, false), (0.58, true), (0.7, false)] {
                let half = if long { h * 0.5 } else { h * 0.25 };
                p.line(&[[w * x, cy - half], [w * x, cy + half]]);
            }
        }
        ElecDcSource => {
            ellipse(p, cx, cy, r, r);
            let s = r * 0.22;
            p.line(&[[cx - r * 0.5 - s, cy], [cx - r * 0.5 + s, cy]]);
            p.line(&[[cx - r * 0.5, cy - s], [cx - r * 0.5, cy + s]]);
            p.line(&[[cx + r * 0.5 - s, cy], [cx + r * 0.5 + s, cy]]);
        }
        ElecAcSource => {
            ellipse(p, cx, cy, r, r);
            let (a, half) = (r * 0.28, r * 0.6);
            let pts: Vec<[f32; 2]> = (0..=16).map(|k| k as f32 / 16.0).map(|t| [cx - half + 2.0 * half * t, cy - a * (t * TAU).sin()]).collect();
            p.line(&pts);
        }
        ElecCurrentSource => {
            ellipse(p, cx, cy, r, r);
            p.arrow(cx - r * 0.6, cy, cx + r * 0.6, cy);
        }
        ElecGround => {
            p.line(&[[cx, 0.0], [cx, h * 0.45]]);
            for (half, at) in [(0.5, 0.45), (0.32, 0.72), (0.14, 1.0)] {
                p.line(&[[cx - w * half, h * at], [cx + w * half, h * at]]);
            }
        }
        ElecChassis => {
            p.line(&[[cx, 0.0], [cx, h * 0.5]]);
            p.line(&[[0.0, h * 0.5], [w, h * 0.5]]);
            for x in [0.2, 0.5, 0.8] {
                p.line(&[[w * x, h * 0.5], [w * (x - 0.2), h]]);
            }
        }
        ElecResistor | ElecVariableResistor | ElecPotentiometer | ElecFuse => {
            let half = match kind {
                ElecResistor => h * 0.4,
                ElecFuse => h * 0.5,
                _ => mm(1.6).min(h * 0.3),
            };
            p.line(&[[0.0, y], [w * 0.2, y]]);
            p.line(&[[w * 0.8, y], [w, y]]);
            p.outline(&[[w * 0.2, y - half], [w * 0.8, y - half], [w * 0.8, y + half], [w * 0.2, y + half]]);
            match kind {
                ElecFuse => p.line(&[[w * 0.2, y], [w * 0.8, y]]),
                ElecVariableResistor => p.arrow(w * 0.25, h, w * 0.75, 0.0),
                ElecPotentiometer => p.arrow(cx, 0.0, cx, y - half),
                _ => {}
            }
        }
        ElecResistorZigzag => {
            let (x0, step) = (w * 0.2, w * 0.1);
            let mut pts = vec![[0.0, y], [x0, y]];
            for k in 0..6 {
                let up = if k % 2 == 0 { -1.0 } else { 1.0 };
                pts.push([x0 + step * (k as f32 + 0.5), y + up * h * 0.45]);
            }
            pts.push([w * 0.8, y]);
            pts.push([w, y]);
            p.line(&pts);
        }
        ElecCapacitor | ElecCapacitorPolar => {
            p.line(&[[0.0, y], [w * 0.4, y]]);
            p.line(&[[w * 0.4, 0.0], [w * 0.4, h]]);
            if kind == ElecCapacitorPolar {
                // The negative plate is curved, and the positive one is marked.
                p.line(&arc(w * 0.92, cy, w * 0.3, h * 0.6, PI * 0.69, PI * 1.31));
                p.line(&[[w * 0.62, y], [w, y]]);
                let s = mm(0.7);
                p.line(&[[w * 0.18 - s, h * 0.2], [w * 0.18 + s, h * 0.2]]);
                p.line(&[[w * 0.18, h * 0.2 - s], [w * 0.18, h * 0.2 + s]]);
            } else {
                p.line(&[[w * 0.6, 0.0], [w * 0.6, h]]);
                p.line(&[[w * 0.6, y], [w, y]]);
            }
        }
        ElecInductor => {
            let (x0, hump) = (w * 0.14, w * 0.18);
            let mut pts = vec![[0.0, y]];
            for k in 0..4 {
                pts.extend(arc(x0 + hump * (k as f32 + 0.5), y, hump / 2.0, y, PI, TAU));
            }
            pts.push([w, y]);
            p.line(&pts);
        }
        ElecTransformer => {
            let hump = h * 0.2;
            for (x, side, edge) in [(w * 0.3, 1.0, 0.0), (w * 0.7, -1.0, w)] {
                let mut pts = vec![[edge, h * 0.1]];
                for k in 0..4 {
                    let a = arc(x, h * 0.1 + hump * (k as f32 + 0.5), w * 0.11, hump / 2.0, -PI / 2.0, PI / 2.0);
                    pts.extend(a.into_iter().map(|q| [x + (q[0] - x) * side, q[1]]));
                }
                pts.push([edge, h * 0.9]);
                p.line(&pts);
            }
            p.line(&[[w * 0.47, h * 0.1], [w * 0.47, h * 0.9]]);
            p.line(&[[w * 0.53, h * 0.1], [w * 0.53, h * 0.9]]);
        }
        ElecLamp => {
            ellipse(p, cx, cy, r, r);
            let d = r * 0.707;
            p.line(&[[cx - d, cy - d], [cx + d, cy + d]]);
            p.line(&[[cx - d, cy + d], [cx + d, cy - d]]);
        }
        ElecSwitch => {
            switch(p, w, y, w * 0.72, h * 0.1);
        }
        ElecSwitchClosed => {
            switch(p, w, y, w * 0.75, y);
        }
        ElecBreaker => {
            let (_, b) = switch(p, w, y, w * 0.7, h * 0.1);
            let s = mm(0.9);
            p.line(&[[b - s, y - mm(1.2) - s], [b + s, y - mm(1.2) + s]]);
            p.line(&[[b - s, y - mm(1.2) + s], [b + s, y - mm(1.2) - s]]);
        }
        ElecIsolator => {
            let (_, b) = switch(p, w, y, w * 0.7, h * 0.1);
            p.line(&[[b, y - mm(2.4)], [b, y - mm(0.45)]]);
            p.line(&[[b - mm(1.0), y - mm(2.4)], [b + mm(1.0), y - mm(2.4)]]);
        }
        ElecSwitchTwoWay => {
            let rr = mm(0.45);
            let (a, b) = (w * 0.25, w * 0.75);
            p.line(&[[0.0, y], [a - rr, y]]);
            p.circle(a, y, rr);
            for at in [h * 0.12, h * 0.88] {
                p.circle(b, at, rr);
                p.line(&[[b + rr, at], [w, at]]);
            }
            p.line(&[[a, y], [b - rr, h * 0.12]]);
        }
        ElecPushButton => {
            let (a, b) = switch(p, w, y, w * 0.25, y);
            let bar = h * 0.5;
            p.line(&[[a - mm(0.6), bar], [b + mm(0.6), bar]]);
            p.line(&[[cx, bar], [cx, 0.0]]);
            p.line(&[[cx - mm(1.4), 0.0], [cx + mm(1.4), 0.0]]);
        }
        ElecContactNo | ElecContactNc => {
            p.line(&[[0.0, y], [w * 0.38, y]]);
            p.line(&[[w * 0.62, y], [w, y]]);
            p.line(&[[w * 0.38, h * 0.1], [w * 0.38, h * 0.9]]);
            p.line(&[[w * 0.62, h * 0.1], [w * 0.62, h * 0.9]]);
            if kind == ElecContactNc {
                p.line(&[[w * 0.26, h], [w * 0.74, 0.0]]);
            }
        }
        ElecRelayCoil => {
            p.line(&[[cx, 0.0], [cx, h * 0.25]]);
            p.line(&[[cx, h * 0.75], [cx, h]]);
            p.outline(&[[0.0, h * 0.25], [w, h * 0.25], [w, h * 0.75], [0.0, h * 0.75]]);
        }
        ElecDiode | ElecLed | ElecZener | ElecThyristor => {
            let half = mm(1.8).min(h * 0.45).min(y);
            let (x0, x1) = diode(p, w, y, half);
            match kind {
                ElecZener => {
                    let s = mm(0.8);
                    p.line(&[[x1 + s, y - half - s * 0.4], [x1, y - half], [x1, y + half], [x1 - s, y + half + s * 0.4]]);
                }
                _ => p.line(&[[x1, y - half], [x1, y + half]]),
            }
            if kind == ElecLed {
                // The light leaves it: two arrows up and away.
                let (len, mid) = (h * 0.32, (x0 + x1) / 2.0);
                for shift in [-0.12, 0.1] {
                    let ax = mid + w * shift;
                    p.arrow(ax, y - half - mm(0.3), ax + len * 0.75, (y - half - mm(0.3) - len).max(0.0));
                }
            }
            if kind == ElecThyristor {
                // The gate, from the cathode.
                p.line(&[[x1, y + half * 0.5], [w * 0.88, h * 0.82], [w * 0.88, h]]);
            }
        }
        ElecNpn | ElecPnp => {
            ellipse(p, cx, cy, r, r);
            let bar = w * 0.38;
            p.line(&[[0.0, cy], [bar, cy]]);
            p.line(&[[bar, h * 0.27], [bar, h * 0.73]]);
            let out = w * 0.7;
            p.line(&[[bar, h * 0.4], [out, h * 0.2], [out, 0.0]]);
            p.line(&[[out, h * 0.8], [out, h]]);
            if kind == ElecNpn {
                p.arrow(bar, h * 0.6, out, h * 0.8);
            } else {
                p.arrow(out, h * 0.8, bar, h * 0.6);
            }
        }
        ElecOpamp => {
            let (x0, x1) = (w * 0.18, w * 0.82);
            p.outline(&[[x0, 0.0], [x1, cy], [x0, h]]);
            p.line(&[[x1, cy], [w, cy]]);
            let s = mm(0.7);
            for (at, plus) in [(h * 0.28, false), (h * 0.72, true)] {
                p.line(&[[0.0, at], [x0, at]]);
                p.line(&[[x0 + s, at], [x0 + 3.0 * s, at]]);
                if plus {
                    p.line(&[[x0 + 2.0 * s, at - s], [x0 + 2.0 * s, at + s]]);
                }
            }
        }
        ElecMotor | ElecGenerator | ElecVoltmeter | ElecAmmeter | ElecWattmeter => {
            ellipse(p, cx, cy, r, r);
            let ch = match kind {
                ElecMotor => 'M',
                ElecGenerator => 'G',
                ElecVoltmeter => 'V',
                ElecAmmeter => 'A',
                _ => 'W',
            };
            letter(p, ch, cx, cy, r * 0.42);
        }
        ElecSocket => {
            // A half circle on its base, and the wire into its back.
            let base = h;
            let rr = (w / 2.0).min(h * 0.7);
            p.line(&arc(cx, base, rr, rr, PI, TAU));
            p.line(&[[cx - rr, base], [cx + rr, base]]);
            p.line(&[[cx, base - rr], [cx, 0.0]]);
        }
        ElecWallSwitch => {
            let rr = mm(1.0).min(r * 0.4);
            let (ox, oy) = (w * 0.25, h * 0.75);
            p.circle(ox, oy, rr);
            let (tx, ty) = (w * 0.8, h * 0.12);
            p.line(&[[ox + rr * 0.6, oy - rr * 0.8], [tx, ty], [tx + w * 0.16, ty + h * 0.13]]);
        }
        ElecDistributionBoard => {
            p.outline(&[[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]);
            p.filled(&[[0.0, h], [w, 0.0], [w, h]]);
        }
        ElecAntenna => {
            p.line(&[[cx, h], [cx, 0.0]]);
            p.line(&[[0.0, 0.0], [cx, h * 0.5], [w, 0.0]]);
        }
        ElecWire => p.line(&[[0.0, y], [w, y]]),
        ElecJunction => p.dot(cx, cy, r),
        ElecTerminal => ellipse(p, cx, cy, r, r),
        ElecCrossing => {
            // One wire hops over the other: they are not joined.
            p.line(&[[cx, 0.0], [cx, h]]);
            let hop = mm(1.2).min(r * 0.5);
            let mut pts = vec![[0.0, cy]];
            pts.extend(arc(cx, cy, hop, hop, PI, TAU));
            pts.push([w, cy]);
            p.line(&pts);
        }
        _ => {}
    }
}
