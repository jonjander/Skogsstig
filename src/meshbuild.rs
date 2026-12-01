//! CPU meshes for built things. Nothing here knows about GL.
//!
//! Vertex: position, normal, sRGB colour, material (2 glowing, 4 painted, 5 wood, 6 stone).

use crate::terrain::{self, Shape};
use glam::Vec3;

pub struct MeshData {
    pub verts: Vec<f32>,
    pub idx: Vec<u32>,
}

impl MeshData {
    fn new() -> Self {
        Self { verts: Vec::new(), idx: Vec::new() }
    }

    fn push(&mut self, p: Vec3, n: Vec3, col: [f32; 3], mat: f32) -> u32 {
        let i = (self.verts.len() / 10) as u32;
        self.verts.extend_from_slice(&[p.x, p.y, p.z, n.x, n.y, n.z, col[0], col[1], col[2], mat]);
        i
    }

    fn tri(&mut self, a: u32, b: u32, c: u32) {
        self.idx.extend_from_slice(&[a, b, c]);
    }
    fn face(&mut self, pts: [Vec3; 4], color: [f32; 3], mat: f32) {
        let n = (pts[1] - pts[0]).cross(pts[2] - pts[0]).normalize_or_zero();
        let n = if n.length_squared() < 0.1 { Vec3::Y } else { n };
        let i0 = self.push(pts[0], n, color, mat);
        let i1 = self.push(pts[1], n, color, mat);
        let i2 = self.push(pts[2], n, color, mat);
        let i3 = self.push(pts[3], n, color, mat);
        self.tri(i0, i1, i2);
        self.tri(i0, i2, i3);
    }
}

fn beam(m: &mut MeshData, a: Vec3, b: Vec3, half: f32, color: [f32; 3], mat: f32) {
    let dir = (b - a).normalize_or_zero();
    if dir.length_squared() < 0.5 {
        return;
    }
    let helper = if dir.y.abs() > 0.85 { Vec3::X } else { Vec3::Y };
    let side = dir.cross(helper).normalize_or_zero() * half;
    let up = side.normalize_or_zero().cross(dir).normalize_or_zero() * half;
    if side.length_squared() < 1e-6 || up.length_squared() < 1e-6 {
        return;
    }
    let p = [
        a - side - up,
        a + side - up,
        a + side + up,
        a - side + up,
        b - side - up,
        b + side - up,
        b + side + up,
        b - side + up,
    ];
    let faces = [
        [0, 1, 2, 3],
        [4, 7, 6, 5],
        [0, 4, 5, 1],
        [1, 5, 6, 2],
        [2, 6, 7, 3],
        [3, 7, 4, 0],
    ];
    for f in faces {
        m.face([p[f[0]], p[f[1]], p[f[2]], p[f[3]]], color, mat);
    }
}

fn box_at(m: &mut MeshData, min: Vec3, max: Vec3, color: [f32; 3], mat: f32) {
    let p = [
        Vec3::new(min.x, min.y, min.z),
        Vec3::new(max.x, min.y, min.z),
        Vec3::new(max.x, max.y, min.z),
        Vec3::new(min.x, max.y, min.z),
        Vec3::new(min.x, min.y, max.z),
        Vec3::new(max.x, min.y, max.z),
        Vec3::new(max.x, max.y, max.z),
        Vec3::new(min.x, max.y, max.z),
    ];
    let faces = [
        [0, 1, 2, 3],
        [5, 4, 7, 6],
        [4, 0, 3, 7],
        [1, 5, 6, 2],
        [3, 2, 6, 7],
        [4, 5, 1, 0],
    ];
    for f in faces {
        m.face([p[f[0]], p[f[1]], p[f[2]], p[f[3]]], color, mat);
    }
}

fn sphere(m: &mut MeshData, c: Vec3, r: f32, stacks: i32, slices: i32, color: [f32; 3], mat: f32) {
    for iy in 0..stacks {
        let v0 = iy as f32 / stacks as f32;
        let v1 = (iy + 1) as f32 / stacks as f32;
        let p0 = (v0 * std::f32::consts::PI).cos();
        let p1 = (v1 * std::f32::consts::PI).cos();
        let s0 = (v0 * std::f32::consts::PI).sin();
        let s1 = (v1 * std::f32::consts::PI).sin();
        for ix in 0..slices {
            let u0 = ix as f32 / slices as f32 * std::f32::consts::TAU;
            let u1 = (ix + 1) as f32 / slices as f32 * std::f32::consts::TAU;
            let p = |su: f32, _cu: f32, sy: f32, cy: f32| {
                c + Vec3::new(su.cos() * sy, cy, su.sin() * sy) * r
            };
            let a = p(u0, 0.0, s0, p0);
            let b = p(u1, 0.0, s0, p0);
            let d = p(u1, 0.0, s1, p1);
            let e = p(u0, 0.0, s1, p1);
            m.face([a, b, d, e], color, mat);
        }
    }
}

pub fn car() -> MeshData {
    let mut m = MeshData::new();
    let body = [0.04, 0.07, 0.05];
    let glass = [0.10, 0.14, 0.16];
    let lamp = [1.0, 0.95, 0.82];
    let tail = [0.92, 0.08, 0.04];
    let trim = [0.015, 0.016, 0.015];
    let metal = [0.42, 0.43, 0.40];
    box_at(&mut m, Vec3::new(-0.86, 0.34, -2.22), Vec3::new(0.86, 0.70, 2.02), body, 4.0);
    box_at(&mut m, Vec3::new(-0.80, 0.66, -2.02), Vec3::new(0.80, 1.02, 1.35), body, 4.0);
    box_at(&mut m, Vec3::new(-0.72, 0.78, 0.72), Vec3::new(0.72, 0.98, 1.92), body, 4.0);
    box_at(&mut m, Vec3::new(-0.74, 0.98, -1.42), Vec3::new(0.74, 1.55, 0.48), glass, 4.0);
    box_at(&mut m, Vec3::new(-0.66, 1.50, -1.28), Vec3::new(0.66, 1.64, 0.36), body, 4.0);
    box_at(&mut m, Vec3::new(-0.84, 0.32, 1.92), Vec3::new(0.84, 0.50, 2.16), metal, 4.0);
    box_at(&mut m, Vec3::new(-0.84, 0.32, -2.34), Vec3::new(0.84, 0.50, -2.12), metal, 4.0);
    box_at(&mut m, Vec3::new(-0.38, 0.52, 2.02), Vec3::new(0.38, 0.76, 2.12), trim, 4.0);
    box_at(&mut m, Vec3::new(-0.72, 0.70, 1.94), Vec3::new(-0.28, 0.90, 2.12), lamp, 2.0);
    box_at(&mut m, Vec3::new(0.28, 0.70, 1.94), Vec3::new(0.72, 0.90, 2.12), lamp, 2.0);
    box_at(&mut m, Vec3::new(-0.80, 0.58, -2.28), Vec3::new(-0.22, 0.86, -2.12), tail, 2.0);
    box_at(&mut m, Vec3::new(0.22, 0.58, -2.28), Vec3::new(0.80, 0.86, -2.12), tail, 2.0);
    box_at(&mut m, Vec3::new(-0.92, 0.92, 0.15), Vec3::new(-0.78, 1.08, 0.42), trim, 4.0);
    box_at(&mut m, Vec3::new(0.78, 0.92, 0.15), Vec3::new(0.92, 1.08, 0.42), trim, 4.0);
    let wheel = [0.04, 0.04, 0.045];
    let hub = [0.35, 0.36, 0.34];
    for (x, z) in [(-0.78, 1.25), (0.78, 1.25), (-0.78, -1.28), (0.78, -1.28)] {
        box_at(
            &mut m,
            Vec3::new(x - 0.13, 0.06, z - 0.34),
            Vec3::new(x + 0.13, 0.64, z + 0.34),
            wheel,
            4.0,
        );
        box_at(
            &mut m,
            Vec3::new(x - 0.15, 0.22, z - 0.16),
            Vec3::new(x + 0.15, 0.50, z + 0.16),
            hub,
            4.0,
        );
    }
    m
}

fn y_at(shape: &Shape, x: f32, z: f32) -> f32 {
    terrain::sample_height(x, z, shape)
}

pub fn road_props(shape: &Shape) -> MeshData {
    let mut m = MeshData::new();
    let wood = [0.38, 0.30, 0.20];
    let pole = [0.25, 0.26, 0.27];
    let wire = [0.08, 0.08, 0.09];
    // Pasture fence on the south shoulder. The road runs east-west and does not stop.
    let z = -9.4;
    let mut x = -260.0;
    let mut prev: Option<(f32, f32)> = None;
    while x < 320.0 {
        let y = y_at(shape, x, z);
        beam(
            &mut m,
            Vec3::new(x, y, z),
            Vec3::new(x, y + 1.05, z),
            0.055,
            wood,
            4.0,
        );
        if let Some((px, py)) = prev {
            beam(
                &mut m,
                Vec3::new(px, py + 0.78, z),
                Vec3::new(x, y + 0.78, z),
                0.03,
                wood,
                4.0,
            );
        }
        prev = Some((x, y));
        x += 12.0;
    }
    // Power poles and a wire, south of the road, continuing through the crossing.
    x = -220.0;
    prev = None;
    let pz = -13.2;
    while x < 280.0 {
        let y = y_at(shape, x, pz);
        beam(
            &mut m,
            Vec3::new(x, y, pz),
            Vec3::new(x, y + 8.4, pz),
            0.09,
            pole,
            4.0,
        );
        beam(
            &mut m,
            Vec3::new(x, y + 7.7, pz - 0.85),
            Vec3::new(x, y + 7.7, pz + 0.85),
            0.045,
            pole,
            4.0,
        );
        if let Some((px, py)) = prev {
            beam(
                &mut m,
                Vec3::new(px, py + 7.55, pz),
                Vec3::new(x, y + 7.55, pz),
                0.015,
                wire,
                4.0,
            );
        }
        prev = Some((x, y));
        x += 48.0;
    }
    // Faded mailbox where the path leaves the road.
    let mx = 7.4;
    let mz = 6.6;
    let my = y_at(shape, mx, mz);
    beam(
        &mut m,
        Vec3::new(mx, my, mz),
        Vec3::new(mx, my + 1.15, mz),
        0.045,
        wood,
        4.0,
    );
    box_at(
        &mut m,
        Vec3::new(mx - 0.26, my + 1.0, mz - 0.16),
        Vec3::new(mx + 0.22, my + 1.36, mz + 0.16),
        [0.45, 0.16, 0.13],
        4.0,
    );
    m
}

/// Eight-sided log between two points, capped, so ends read as round wood.
fn log(m: &mut MeshData, a: Vec3, b: Vec3, r: f32, color: [f32; 3], mat: f32) {
    let dir = (b - a).normalize_or_zero();
    let helper = if dir.y.abs() > 0.85 { Vec3::X } else { Vec3::Y };
    let s = dir.cross(helper).normalize_or_zero();
    let u = s.cross(dir).normalize_or_zero();
    let sides = 8;
    let ring = |k: i32| {
        let t = k as f32 / sides as f32 * std::f32::consts::TAU;
        s * t.cos() + u * t.sin()
    };
    for k in 0..sides {
        let n0 = ring(k);
        let n1 = ring(k + 1);
        let i0 = m.push(a + n0 * r, n0, color, mat);
        let i1 = m.push(a + n1 * r, n1, color, mat);
        let i2 = m.push(b + n1 * r, n1, color, mat);
        let i3 = m.push(b + n0 * r, n0, color, mat);
        m.tri(i0, i1, i2);
        m.tri(i0, i2, i3);
    }
    for (c, n) in [(a, -dir), (b, dir)] {
        let ci = m.push(c, n, color, mat);
        for k in 0..sides {
            let i0 = m.push(c + ring(k) * r, n, color, mat);
            let i1 = m.push(c + ring(k + 1) * r, n, color, mat);
            m.tri(ci, i0, i1);
        }
    }
}

/// Closed six-sided solid from a bottom quad and a top quad.
fn slab(m: &mut MeshData, p: [Vec3; 8], color: [f32; 3], mat: f32) {
    let faces = [[0, 1, 2, 3], [4, 7, 6, 5], [0, 4, 5, 1], [1, 5, 6, 2], [2, 6, 7, 3], [3, 7, 4, 0]];
    for f in faces {
        m.face([p[f[0]], p[f[1]], p[f[2]], p[f[3]]], color, mat);
    }
}

fn gable(m: &mut MeshData, a: Vec3, b: Vec3, top: Vec3, color: [f32; 3], mat: f32) {
    let n = (b - a).cross(top - a).normalize_or_zero();
    let i0 = m.push(a, n, color, mat);
    let i1 = m.push(b, n, color, mat);
    let i2 = m.push(top, n, color, mat);
    m.tri(i0, i1, i2);
}

/// Falu-red log cabin: stone footing, notched log walls over a closed core,
/// boarded gables and a roof with real thickness. No face is missing from any side.
pub fn cabin(shape: &Shape) -> MeshData {
    let mut m = MeshData::new();
    let c = shape.marks.cabin;
    let mut ground = f32::MAX;
    for (dx, dz) in [(-2.7, -2.2), (2.7, -2.2), (2.7, 2.2), (-2.7, 2.2), (0.0, 0.0)] {
        ground = ground.min(y_at(shape, c.x + dx, c.y + dz));
    }
    let o = Vec3::new(c.x, ground + 0.32, c.y);
    let falu = [0.5, 0.24, 0.2];
    let trim = [0.86, 0.84, 0.78];
    let roof = [0.30, 0.28, 0.27];
    let stone = [0.62, 0.62, 0.60];
    let dark = [0.07, 0.06, 0.06];
    let hx = 2.5;
    let hz = 2.0;
    let eave = 2.45;
    let peak = 3.9;

    box_at(&mut m, o + Vec3::new(-hx - 0.12, -1.2, -hz - 0.12), o + Vec3::new(hx + 0.12, 0.05, hz + 0.12), stone, 6.0);
    box_at(&mut m, o + Vec3::new(-hx + 0.06, 0.0, -hz + 0.06), o + Vec3::new(hx - 0.06, eave, hz - 0.06), falu, 4.0);
    let r = 0.125;
    let mut y = r;
    let mut course = 0;
    while y < eave {
        let yy = y;
        if course % 2 == 0 {
            for z in [-hz, hz] {
                log(&mut m, o + Vec3::new(-hx - 0.3, yy, z), o + Vec3::new(hx + 0.3, yy, z), r, falu, 5.0);
            }
        } else {
            for x in [-hx, hx] {
                log(&mut m, o + Vec3::new(x, yy, -hz - 0.3), o + Vec3::new(x, yy, hz + 0.3), r, falu, 5.0);
            }
        }
        y += r;
        course += 1;
    }
    // Gables close the triangle under the roof at both ends.
    for z in [-hz, hz] {
        for off in [-0.06, 0.06] {
            gable(
                &mut m,
                o + Vec3::new(-hx, eave, z + off),
                o + Vec3::new(hx, eave, z + off),
                o + Vec3::new(0.0, peak, z + off),
                falu,
                5.0,
            );
        }
        // Vertical trim at the gable edges.
        let zz = z + z.signum() * 0.09;
        log(&mut m, o + Vec3::new(-hx - 0.1, eave - 0.05, zz), o + Vec3::new(0.0, peak + 0.05, zz), 0.05, trim, 4.0);
        log(&mut m, o + Vec3::new(hx + 0.1, eave - 0.05, zz), o + Vec3::new(0.0, peak + 0.05, zz), 0.05, trim, 4.0);
    }
    // Roof: two thick slabs with overhang, and a ridge board.
    let ox = 0.45;
    let oz = 0.42;
    let t = 0.16;
    let slope = (peak - eave) / hx;
    let ex = hx + ox;
    let ey = eave - ox * slope;
    for sgn in [-1.0f32, 1.0] {
        let lo = |z: f32, dy: f32| o + Vec3::new(sgn * ex, ey + dy, z);
        let hi = |z: f32, dy: f32| o + Vec3::new(0.0, peak + dy, z);
        slab(
            &mut m,
            [
                lo(-hz - oz, 0.0),
                lo(hz + oz, 0.0),
                hi(hz + oz, 0.0),
                hi(-hz - oz, 0.0),
                lo(-hz - oz, t),
                lo(hz + oz, t),
                hi(hz + oz, t),
                hi(-hz - oz, t),
            ],
            roof,
            4.0,
        );
    }
    box_at(&mut m, o + Vec3::new(-0.12, peak + 0.05, -hz - oz), o + Vec3::new(0.12, peak + 0.24, hz + oz), roof, 4.0);
    box_at(&mut m, o + Vec3::new(0.75, peak - 0.9, -0.45), o + Vec3::new(1.25, peak + 0.85, 0.05), [0.40, 0.36, 0.33], 6.0);

    // Door and window on the wall facing the path, with white frames.
    let (rx, rz) = terrain::spine_right(c.y);
    let along_x = rx.abs() >= rz.abs();
    let opening = |m: &mut MeshData, w0: f32, w1: f32, y0: f32, y1: f32, fill: [f32; 3]| {
        if along_x {
            let x = o.x + rx.signum() * (hx + r + 0.02);
            box_at(m, Vec3::new(x - 0.06, o.y + y0 - 0.08, o.z + w0 - 0.08), Vec3::new(x + 0.06, o.y + y1 + 0.08, o.z + w1 + 0.08), trim, 4.0);
            let x2 = x + rx.signum() * 0.04;
            box_at(m, Vec3::new(x2 - 0.05, o.y + y0, o.z + w0), Vec3::new(x2 + 0.05, o.y + y1, o.z + w1), fill, 4.0);
        } else {
            let z = o.z + rz.signum() * (hz + r + 0.02);
            box_at(m, Vec3::new(o.x + w0 - 0.08, o.y + y0 - 0.08, z - 0.06), Vec3::new(o.x + w1 + 0.08, o.y + y1 + 0.08, z + 0.06), trim, 4.0);
            let z2 = z + rz.signum() * 0.04;
            box_at(m, Vec3::new(o.x + w0, o.y + y0, z2 - 0.05), Vec3::new(o.x + w1, o.y + y1, z2 + 0.05), fill, 4.0);
        }
    };
    opening(&mut m, -0.42, 0.42, 0.05, 1.95, [0.24, 0.16, 0.10]);
    opening(&mut m, 0.85, 1.45, 1.05, 1.75, dark);
    opening(&mut m, -1.55, -1.0, 1.05, 1.75, dark);
    // Front step.
    if along_x {
        let x = o.x + rx.signum() * (hx + 0.55);
        box_at(&mut m, Vec3::new(x - 0.35, o.y - 0.5, o.z - 0.6), Vec3::new(x + 0.35, o.y - 0.05, o.z + 0.6), stone, 6.0);
    } else {
        let z = o.z + rz.signum() * (hz + 0.55);
        box_at(&mut m, Vec3::new(o.x - 0.6, o.y - 0.5, z - 0.35), Vec3::new(o.x + 0.6, o.y - 0.05, z + 0.35), stone, 6.0);
    }
    m
}

/// Where the lit cabin window sits, for the glow sprite.
pub fn cabin_window(shape: &Shape) -> Vec3 {
    let c = shape.marks.cabin;
    let mut ground = f32::MAX;
    for (dx, dz) in [(-2.7, -2.2), (2.7, -2.2), (2.7, 2.2), (-2.7, 2.2), (0.0, 0.0)] {
        ground = ground.min(y_at(shape, c.x + dx, c.y + dz));
    }
    let o = Vec3::new(c.x, ground + 0.32, c.y);
    let (rx, rz) = terrain::spine_right(c.y);
    if rx.abs() >= rz.abs() {
        Vec3::new(o.x + rx.signum() * 2.75, o.y + 1.4, o.z + 1.15)
    } else {
        Vec3::new(o.x + 1.15, o.y + 1.4, o.z + rz.signum() * 2.25)
    }
}

pub fn tower(shape: &Shape) -> MeshData {
    let mut m = MeshData::new();
    let t = shape.marks.tower;
    let y = y_at(shape, t.x, t.y);
    let o = Vec3::new(t.x, y, t.y);
    let steel = [0.45, 0.46, 0.48];
    let dark = [0.18, 0.19, 0.20];
    // A tapering steel lattice mast: X bracing on every face so the
    // silhouette reads as a truss, a platform with a railing, and an antenna.
    let h = 26.0;
    let base = 3.2;
    let top = 1.0;
    let at = |t: f32, i: usize| {
        let w = lerp_w(base, top, t);
        let (x, z) = corner(w, i);
        o + Vec3::new(x, h * t, z)
    };
    for i in 0..4 {
        beam(&mut m, at(0.0, i), at(1.0, i), 0.13, steel, 4.0);
    }
    let sections = 8;
    for k in 0..sections {
        let t0 = k as f32 / sections as f32;
        let t1 = (k + 1) as f32 / sections as f32;
        for i in 0..4 {
            let j = (i + 1) % 4;
            beam(&mut m, at(t0, i), at(t0, j), 0.06, steel, 4.0);
            beam(&mut m, at(t0, i), at(t1, j), 0.045, dark, 4.0);
            beam(&mut m, at(t0, j), at(t1, i), 0.045, dark, 4.0);
        }
    }
    let ph = o + Vec3::Y * h;
    box_at(&mut m, ph + Vec3::new(-1.6, -0.08, -1.6), ph + Vec3::new(1.6, 0.06, 1.6), dark, 4.0);
    for i in 0..4 {
        let j = (i + 1) % 4;
        let (ax, az) = corner(1.6, i);
        let (bx, bz) = corner(1.6, j);
        beam(&mut m, ph + Vec3::new(ax, 0.0, az), ph + Vec3::new(ax, 1.1, az), 0.04, steel, 4.0);
        beam(&mut m, ph + Vec3::new(ax, 1.1, az), ph + Vec3::new(bx, 1.1, bz), 0.035, steel, 4.0);
        beam(&mut m, ph + Vec3::new(ax, 0.55, az), ph + Vec3::new(bx, 0.55, bz), 0.025, steel, 4.0);
    }
    beam(&mut m, ph, ph + Vec3::Y * 6.5, 0.08, steel, 4.0);
    for (k, yy) in [2.2f32, 3.6].iter().enumerate() {
        let a = k as f32 * 2.1 + 0.4;
        let d = Vec3::new(a.sin(), 0.0, a.cos());
        let c = ph + Vec3::Y * *yy + d * 0.35;
        beam(&mut m, c - d * 0.12, c + d * 0.12, 0.38, [0.62, 0.63, 0.64], 4.0);
    }
    for k in 0..3 {
        let a = k as f32 * 2.094;
        let d = Vec3::new(a.sin(), 0.0, a.cos());
        beam(&mut m, ph + Vec3::Y * 5.0 + d * 0.1, ph + Vec3::Y * 6.2 + d * 0.1, 0.05, steel, 4.0);
    }
    // Equipment shed. Ordinary.
    box_at(
        &mut m,
        o + Vec3::new(3.4, 0.0, -1.2),
        o + Vec3::new(5.6, 2.2, 1.3),
        [0.30, 0.32, 0.30],
        4.0,
    );
    // A fence with a gap, not a puzzle.
    let fence_y = y;
    for i in 0..10 {
        let a = i as f32 / 10.0 * std::f32::consts::TAU;
        if (a - 0.4).abs() < 0.45 {
            continue;
        }
        let (s, c) = a.sin_cos();
        beam(
            &mut m,
            o + Vec3::new(s * 6.2, 0.0, c * 6.2),
            o + Vec3::new(s * 6.2, 1.3, c * 6.2),
            0.04,
            dark,
            4.0,
        );
        let _ = fence_y;
    }
    m
}

fn lerp_w(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn corner(w: f32, i: usize) -> (f32, f32) {
    match i {
        0 => (-w, -w),
        1 => (w, -w),
        2 => (w, w),
        _ => (-w, w),
    }
}

/// Three people on the far side of the fire from the path, still.
pub fn people(shape: &Shape) -> MeshData {
    let mut people = MeshData::new();
    let f = shape.marks.fire;
    let y = y_at(shape, f.x, f.y);
    let o = Vec3::new(f.x, y, f.y);
    let angles = [2.5_f32, 3.6, 5.0];
    let coats = [[0.10, 0.11, 0.12], [0.16, 0.13, 0.11], [0.08, 0.09, 0.10]];
    for (i, a) in angles.iter().enumerate() {
        let (s, c) = a.sin_cos();
        let pos = o + Vec3::new(s, 0.0, c) * 2.35;
        let yaw = (-s).atan2(-c);
        figure(&mut people, pos, yaw, 0.92 + i as f32 * 0.05, coats[i]);
    }
    people
}

fn figure(m: &mut MeshData, origin: Vec3, yaw: f32, scale: f32, coat: [f32; 3]) {
    let rot = |p: Vec3| {
        let (s, c) = yaw.sin_cos();
        let x = p.x * c + p.z * s;
        let z = -p.x * s + p.z * c;
        origin + Vec3::new(x, p.y, z) * scale
    };
    let skin = [0.42, 0.34, 0.28];
    let cloth = [0.07, 0.07, 0.08];
    beam(
        m,
        rot(Vec3::new(0.0, 0.5, 0.28)),
        rot(Vec3::new(0.0, 0.98, 0.02)),
        0.15 * scale,
        coat,
        4.0,
    );
    beam(
        m,
        rot(Vec3::new(-0.08, 0.5, 0.22)),
        rot(Vec3::new(-0.1, 0.28, 0.72)),
        0.07 * scale,
        cloth,
        4.0,
    );
    beam(
        m,
        rot(Vec3::new(0.08, 0.5, 0.22)),
        rot(Vec3::new(0.1, 0.28, 0.72)),
        0.07 * scale,
        cloth,
        4.0,
    );
    sphere(m, rot(Vec3::new(0.0, 1.16, 0.0)), 0.14 * scale, 4, 5, skin, 4.0);
}
