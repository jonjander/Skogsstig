//! CPU meshes. Nothing here knows about GL.

use crate::terrain::{self, Shape};
use glam::Vec3;

#[derive(Clone)]
pub struct MeshData {
    pub verts: Vec<f32>,
    pub idx: Vec<u32>,
}

impl MeshData {
    fn new() -> Self {
        Self {
            verts: Vec::new(),
            idx: Vec::new(),
        }
    }

    fn push(&mut self, p: Vec3, n: Vec3, col: [f32; 3], mat: f32) -> u32 {
        let i = (self.verts.len() / 10) as u32;
        self.verts.extend_from_slice(&[
            p.x, p.y, p.z, n.x, n.y, n.z, col[0], col[1], col[2], mat,
        ]);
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

pub fn grid_terrain(heights: &[f32], normals: &[[f32; 3]], origin_x: f32, origin_z: f32, step: f32, res: i32) -> MeshData {
    let mut m = MeshData::new();
    let n = (res + 1) as usize;
    for iz in 0..=res {
        for ix in 0..=res {
            let i = (iz as usize) * n + ix as usize;
            let x = origin_x + ix as f32 * step;
            let z = origin_z + iz as f32 * step;
            let p = Vec3::new(x, heights[i], z);
            let nm = Vec3::from(normals[i]);
            m.push(p, nm, [1.0, 1.0, 1.0], 0.0);
        }
    }
    for iz in 0..res {
        for ix in 0..res {
            let row = (res + 1) as u32;
            let i = iz as u32 * row + ix as u32;
            m.tri(i, i + row, i + 1);
            m.tri(i + 1, i + row, i + row + 1);
        }
    }
    m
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

fn cylinder_y(m: &mut MeshData, c: Vec3, r: f32, h: f32, sides: i32, color: [f32; 3], mat: f32) {
    for i in 0..sides {
        let a0 = i as f32 / sides as f32 * std::f32::consts::TAU;
        let a1 = (i + 1) as f32 / sides as f32 * std::f32::consts::TAU;
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();
        let b0 = c + Vec3::new(s0 * r, 0.0, c0 * r);
        let b1 = c + Vec3::new(s1 * r, 0.0, c1 * r);
        m.face(
            [b0, b1, b1 + Vec3::Y * h, b0 + Vec3::Y * h],
            color,
            mat,
        );
    }
}

fn cone(m: &mut MeshData, c: Vec3, r: f32, h: f32, sides: i32, color: [f32; 3], mat: f32) {
    let apex = c + Vec3::Y * h;
    for i in 0..sides {
        let a0 = i as f32 / sides as f32 * std::f32::consts::TAU;
        let a1 = (i + 1) as f32 / sides as f32 * std::f32::consts::TAU;
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();
        let b0 = c + Vec3::new(s0 * r, 0.0, c0 * r);
        let b1 = c + Vec3::new(s1 * r, 0.0, c1 * r);
        let mid = ((b0 + b1) * 0.5 - c).normalize_or_zero();
        let mut n = (b1 - b0).cross(apex - b0).normalize_or_zero();
        if n.dot(mid) < 0.0 {
            n = -n;
        }
        let i0 = m.push(b0, n, color, mat);
        let i1 = m.push(b1, n, color, mat);
        let i2 = m.push(apex, n, color, mat);
        m.tri(i0, i1, i2);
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

pub fn spruce() -> MeshData {
    let mut m = MeshData::new();
    let trunk = [0.34, 0.26, 0.18];
    let leaf = [0.14, 0.24, 0.16];
    cylinder_y(&mut m, Vec3::ZERO, 0.16, 2.3, 6, trunk, 4.0);
    cone(&mut m, Vec3::new(0.0, 1.6, 0.0), 1.85, 2.8, 7, leaf, 4.0);
    cone(&mut m, Vec3::new(0.0, 3.2, 0.0), 1.45, 2.5, 7, [0.16, 0.28, 0.18], 4.0);
    cone(&mut m, Vec3::new(0.0, 4.7, 0.0), 1.05, 2.2, 6, [0.18, 0.30, 0.19], 4.0);
    cone(&mut m, Vec3::new(0.0, 6.1, 0.0), 0.62, 1.8, 6, [0.22, 0.34, 0.22], 4.0);
    m
}

pub fn broadleaf() -> MeshData {
    let mut m = MeshData::new();
    let trunk = [0.36, 0.27, 0.18];
    let leaf = [0.24, 0.36, 0.20];
    cylinder_y(&mut m, Vec3::ZERO, 0.18, 3.1, 6, trunk, 4.0);
    sphere(&mut m, Vec3::new(0.0, 4.3, 0.0), 1.7, 5, 7, leaf, 4.0);
    sphere(&mut m, Vec3::new(0.7, 3.7, 0.3), 1.15, 4, 6, [0.28, 0.40, 0.22], 4.0);
    sphere(&mut m, Vec3::new(-0.6, 3.8, -0.2), 1.05, 4, 6, [0.20, 0.34, 0.18], 4.0);
    m
}

pub fn car() -> MeshData {
    let mut m = MeshData::new();
    let body = [0.08, 0.10, 0.09];
    let glass = [0.16, 0.20, 0.22];
    let lamp = [1.0, 0.94, 0.78];
    let tail = [0.85, 0.08, 0.05];
    box_at(
        &mut m,
        Vec3::new(-0.86, 0.42, -2.15),
        Vec3::new(0.86, 1.05, 2.05),
        body,
        4.0,
    );
    box_at(
        &mut m,
        Vec3::new(-0.78, 1.02, -1.15),
        Vec3::new(0.78, 1.62, 0.85),
        glass,
        4.0,
    );
    box_at(
        &mut m,
        Vec3::new(-0.72, 0.72, 1.92),
        Vec3::new(-0.28, 0.92, 2.12),
        lamp,
        2.0,
    );
    box_at(
        &mut m,
        Vec3::new(0.28, 0.72, 1.92),
        Vec3::new(0.72, 0.92, 2.12),
        lamp,
        2.0,
    );
    box_at(
        &mut m,
        Vec3::new(-0.78, 0.62, -2.22),
        Vec3::new(-0.28, 0.84, -2.08),
        tail,
        2.0,
    );
    box_at(
        &mut m,
        Vec3::new(0.28, 0.62, -2.22),
        Vec3::new(0.78, 0.84, -2.08),
        tail,
        2.0,
    );
    let wheel = [0.05, 0.05, 0.055];
    for (x, z) in [(-0.78, 1.28), (0.78, 1.28), (-0.78, -1.22), (0.78, -1.22)] {
        box_at(
            &mut m,
            Vec3::new(x - 0.12, 0.08, z - 0.32),
            Vec3::new(x + 0.12, 0.62, z + 0.32),
            wheel,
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
    // Fence along the left shoulder, ordinary pasture.
    let mut z = 16.0;
    while z < 230.0 {
        let (rx, rz) = terrain::spine_right(z);
        let x = terrain::spine_x(z) - rx * 6.4;
        let zz = z - rz * 6.4;
        let y = y_at(shape, x, zz);
        beam(
            &mut m,
            Vec3::new(x, y, zz),
            Vec3::new(x, y + 0.95, zz),
            0.06,
            wood,
            4.0,
        );
        if z > 20.0 {
            let zp = z - 14.0;
            let (rx2, rz2) = terrain::spine_right(zp);
            let xp = terrain::spine_x(zp) - rx2 * 6.4;
            let zzp = zp - rz2 * 6.4;
            let yp = y_at(shape, xp, zzp);
            beam(
                &mut m,
                Vec3::new(xp, yp + 0.72, zzp),
                Vec3::new(x, y + 0.72, zz),
                0.035,
                wood,
                4.0,
            );
        }
        z += 14.0;
    }
    // A few power poles. Country road, not a warning.
    z = -10.0;
    while z < 210.0 {
        let (rx, rz) = terrain::spine_right(z);
        let x = terrain::spine_x(z) - rx * 8.5;
        let zz = z - rz * 8.5;
        let y = y_at(shape, x, zz);
        beam(
            &mut m,
            Vec3::new(x, y, zz),
            Vec3::new(x, y + 7.2, zz),
            0.09,
            pole,
            4.0,
        );
        beam(
            &mut m,
            Vec3::new(x - rx * 0.9, y + 6.5, zz - rz * 0.9),
            Vec3::new(x + rx * 0.9, y + 6.5, zz + rz * 0.9),
            0.05,
            pole,
            4.0,
        );
        z += 36.0;
    }
    // Mailbox, faded red, on the right.
    let mz = 62.0;
    let (rx, rz) = terrain::spine_right(mz);
    let mx = terrain::spine_x(mz) + rx * 5.3;
    let mzz = mz + rz * 5.3;
    let my = y_at(shape, mx, mzz);
    beam(
        &mut m,
        Vec3::new(mx, my, mzz),
        Vec3::new(mx, my + 1.05, mzz),
        0.05,
        wood,
        4.0,
    );
    box_at(
        &mut m,
        Vec3::new(mx - 0.22, my + 0.95, mzz - 0.16),
        Vec3::new(mx + 0.28, my + 1.28, mzz + 0.16),
        [0.45, 0.16, 0.13],
        4.0,
    );
    m
}

pub fn cabin(shape: &Shape) -> MeshData {
    let mut m = MeshData::new();
    let c = shape.marks.cabin;
    let y = y_at(shape, c.x, c.y);
    let o = Vec3::new(c.x, y, c.y);
    let falu = [0.42, 0.16, 0.13];
    let trim = [0.78, 0.76, 0.70];
    let roof = [0.22, 0.18, 0.16];
    let dark = [0.08, 0.07, 0.07];
    box_at(
        &mut m,
        o + Vec3::new(-2.5, 0.0, -2.0),
        o + Vec3::new(2.5, 2.45, 2.0),
        falu,
        4.0,
    );
    // Roof prism, ridge along Z.
    let eave = 2.35;
    let peak = 3.85;
    let hw = 2.85;
    let hd = 2.25;
    m.face(
        [
            o + Vec3::new(-hw, eave, -hd),
            o + Vec3::new(hw, eave, -hd),
            o + Vec3::new(hw, eave, hd),
            o + Vec3::new(-hw, eave, hd),
        ],
        roof,
        4.0,
    );
    m.face(
        [
            o + Vec3::new(-hw, eave, -hd),
            o + Vec3::new(0.0, peak, -hd),
            o + Vec3::new(0.0, peak, hd),
            o + Vec3::new(-hw, eave, hd),
        ],
        roof,
        4.0,
    );
    m.face(
        [
            o + Vec3::new(hw, eave, hd),
            o + Vec3::new(0.0, peak, hd),
            o + Vec3::new(0.0, peak, -hd),
            o + Vec3::new(hw, eave, -hd),
        ],
        roof,
        4.0,
    );
    // Door on the wall that faces the path. The cabin itself is axis-aligned.
    let (rx, rz) = terrain::spine_right(c.y);
    if rx.abs() >= rz.abs() {
        let x = o.x + rx.signum() * 2.55;
        box_at(
            &mut m,
            Vec3::new(x - 0.07, o.y + 0.04, o.z - 0.42),
            Vec3::new(x + 0.07, o.y + 1.95, o.z + 0.42),
            dark,
            4.0,
        );
    } else {
        let z = o.z + rz.signum() * 2.08;
        box_at(
            &mut m,
            Vec3::new(o.x - 0.42, o.y + 0.04, z - 0.07),
            Vec3::new(o.x + 0.42, o.y + 1.95, z + 0.07),
            dark,
            4.0,
        );
    }
    // Corner boards.
    for (sx, sz) in [(-2.5, -2.0), (2.5, -2.0), (-2.5, 2.0), (2.5, 2.0)] {
        box_at(
            &mut m,
            o + Vec3::new(sx - 0.08, 0.0, sz - 0.08),
            o + Vec3::new(sx + 0.08, 2.5, sz + 0.08),
            trim,
            4.0,
        );
    }
    // Chimney.
    box_at(
        &mut m,
        o + Vec3::new(0.7, 3.1, -0.4),
        o + Vec3::new(1.15, 4.3, 0.05),
        [0.32, 0.30, 0.28],
        4.0,
    );
    // Dark window on the path side. The light itself is a glow sprite.
    if rx.abs() >= rz.abs() {
        let x = o.x + rx.signum() * 2.55;
        let z = o.z + 1.15;
        box_at(
            &mut m,
            Vec3::new(x - 0.08, o.y + 1.15, z - 0.32),
            Vec3::new(x + 0.08, o.y + 1.75, z + 0.32),
            [0.12, 0.10, 0.08],
            4.0,
        );
    } else {
        let z = o.z + rz.signum() * 2.08;
        let x = o.x + 1.15;
        box_at(
            &mut m,
            Vec3::new(x - 0.32, o.y + 1.15, z - 0.08),
            Vec3::new(x + 0.32, o.y + 1.75, z + 0.08),
            [0.12, 0.10, 0.08],
            4.0,
        );
    }
    m
}

pub fn tower(shape: &Shape) -> MeshData {
    let mut m = MeshData::new();
    let t = shape.marks.tower;
    let y = y_at(shape, t.x, t.y);
    let o = Vec3::new(t.x, y, t.y);
    let steel = [0.45, 0.46, 0.48];
    let dark = [0.18, 0.19, 0.20];
    let h = 26.0;
    let base = 3.2;
    let top = 0.7;
    let legs_b = [
        Vec3::new(-base, 0.0, -base),
        Vec3::new(base, 0.0, -base),
        Vec3::new(base, 0.0, base),
        Vec3::new(-base, 0.0, base),
    ];
    let legs_t = [
        Vec3::new(-top, h, -top),
        Vec3::new(top, h, -top),
        Vec3::new(top, h, top),
        Vec3::new(-top, h, top),
    ];
    for i in 0..4 {
        beam(&mut m, o + legs_b[i], o + legs_t[i], 0.11, steel, 4.0);
    }
    let levels = 6;
    for level in 0..levels {
        let t0 = level as f32 / levels as f32;
        let t1 = (level as f32 + 0.55) / levels as f32;
        let w0 = lerp_w(base, top, t0);
        let w1 = lerp_w(base, top, t1);
        let y0 = h * t0;
        let y1 = h * t1.min(1.0);
        for i in 0..4 {
            let j = (i + 1) % 4;
            let a = corner(w0, i);
            let b = corner(w0, j);
            beam(
                &mut m,
                o + Vec3::new(a.0, y0, a.1),
                o + Vec3::new(b.0, y0, b.1),
                0.05,
                steel,
                4.0,
            );
            let c = corner(w1, j);
            beam(
                &mut m,
                o + Vec3::new(a.0, y0, a.1),
                o + Vec3::new(c.0, y1, c.1),
                0.035,
                dark,
                4.0,
            );
        }
    }
    beam(
        &mut m,
        o + Vec3::Y * h,
        o + Vec3::Y * (h + 3.2),
        0.06,
        steel,
        4.0,
    );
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

pub fn camp(shape: &Shape) -> (MeshData, MeshData) {
    let mut logs = MeshData::new();
    let mut people = MeshData::new();
    let f = shape.marks.fire;
    let y = y_at(shape, f.x, f.y);
    let o = Vec3::new(f.x, y, f.y);
    let wood = [0.28, 0.18, 0.12];
    // A ring of logs. Present only once the fire itself has grown in.
    for i in 0..5 {
        let a = i as f32 / 5.0 * std::f32::consts::TAU + 0.4;
        let (s, c) = a.sin_cos();
        let c0 = o + Vec3::new(s * 1.7, 0.18, c * 1.7);
        let dir = Vec3::new(c, 0.0, -s);
        beam(&mut logs, c0 - dir * 0.7, c0 + dir * 0.7, 0.12, wood, 4.0);
    }
    // Three people on the far side from the path, still, no performance.
    let angles = [2.5_f32, 3.6, 5.0];
    let coats = [
        [0.10, 0.11, 0.12],
        [0.16, 0.13, 0.11],
        [0.08, 0.09, 0.10],
    ];
    for (i, a) in angles.iter().enumerate() {
        let (s, c) = a.sin_cos();
        let pos = o + Vec3::new(s, 0.0, c) * 2.35;
        let yaw = (-s).atan2(-c);
        figure(&mut people, pos, yaw, 0.92 + i as f32 * 0.05, coats[i]);
    }
    (logs, people)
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

pub fn water(shape: &Shape) -> MeshData {
    let mut m = MeshData::new();
    let c = shape.marks.lake;
    let y = terrain::WATER_Y;
    let half = shape.marks.lake_r + 10.0;
    let n = 18i32;
    let step = half * 2.0 / n as f32;
    for iz in 0..=n {
        for ix in 0..=n {
            let x = c.x - half + ix as f32 * step;
            let z = c.y - half + iz as f32 * step;
            m.push(Vec3::new(x, y, z), Vec3::Y, [0.1, 0.2, 0.22], 3.0);
        }
    }
    for iz in 0..n {
        for ix in 0..n {
            let row = (n + 1) as u32;
            let i = iz as u32 * row + ix as u32;
            m.tri(i, i + row, i + 1);
            m.tri(i + 1, i + row, i + row + 1);
        }
    }
    m
}

pub fn heights_and_normals(origin_x: f32, origin_z: f32, step: f32, res: i32, shape: &Shape) -> (Vec<f32>, Vec<[f32; 3]>) {
    let n = (res + 1) as usize;
    let mut h = vec![0.0; n * n];
    for iz in 0..=res {
        for ix in 0..=res {
            let x = origin_x + ix as f32 * step;
            let z = origin_z + iz as f32 * step;
            h[(iz as usize) * n + ix as usize] = terrain::sample_height(x, z, shape);
        }
    }
    let mut normals = vec![[0.0, 1.0, 0.0]; n * n];
    for iz in 0..=res {
        for ix in 0..=res {
            let ixl = if ix == 0 { 0 } else { ix - 1 };
            let ixr = if ix == res { res } else { ix + 1 };
            let izd = if iz == 0 { 0 } else { iz - 1 };
            let izu = if iz == res { res } else { iz + 1 };
            let hl = h[(iz as usize) * n + ixl as usize];
            let hr = h[(iz as usize) * n + ixr as usize];
            let hd = h[(izd as usize) * n + ix as usize];
            let hu = h[(izu as usize) * n + ix as usize];
            let sx = (ixr - ixl) as f32 * step;
            let sz = (izu - izd) as f32 * step;
            let nm = Vec3::new(hl - hr, sx.max(0.001), hd - hu).normalize_or_zero();
            let _ = sz;
            normals[(iz as usize) * n + ix as usize] = [nm.x, nm.y, nm.z];
        }
    }
    (h, normals)
}
