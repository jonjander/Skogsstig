//! CPU meshes. Nothing here knows about GL.

use crate::terrain::{self, Shape};
use glam::Vec3;

#[derive(Clone)]
pub struct MeshData {
    pub verts: Vec<f32>,
    pub idx: Vec<u32>,
    /// Two floats per vertex. Foliage cards use a real range; everything else stays at 0.
    pub uv: Vec<f32>,
}

impl MeshData {
    fn new() -> Self {
        Self {
            verts: Vec::new(),
            idx: Vec::new(),
            uv: Vec::new(),
        }
    }

    fn push(&mut self, p: Vec3, n: Vec3, col: [f32; 3], mat: f32) -> u32 {
        let i = (self.verts.len() / 10) as u32;
        self.verts.extend_from_slice(&[
            p.x, p.y, p.z, n.x, n.y, n.z, col[0], col[1], col[2], mat,
        ]);
        self.uv.extend_from_slice(&[0.0, 0.0]);
        i
    }

    fn set_uv(&mut self, i: u32, uv: [f32; 2]) {
        let o = i as usize * 2;
        self.uv[o] = uv[0];
        self.uv[o + 1] = uv[1];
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

#[allow(dead_code)]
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

/// Spruce. `full` is the near mesh; the other is a coarser 3D crown, not a card.
pub fn spruce(full: bool) -> MeshData {
    conifer(full, false)
}

pub fn pine(full: bool) -> MeshData {
    conifer(full, true)
}

pub fn birch(full: bool) -> MeshData {
    birch_tree(full)
}

pub fn broadleaf(full: bool) -> MeshData {
    birch(full)
}

pub fn grass() -> MeshData {
    let mut m = MeshData::new();
    let uv = [0.5, 0.0, 1.0, 0.5];
    let color = [0.62, 0.78, 0.42];
    for k in 0..3 {
        let a = k as f32 * std::f32::consts::TAU / 3.0;
        let axis = Vec3::new(a.cos(), 0.0, a.sin());
        foliage_quad(&mut m, Vec3::ZERO, axis, 0.32, 0.78, uv, color);
    }
    m
}

pub fn fern() -> MeshData {
    let mut m = MeshData::new();
    let uv = [0.0, 0.0, 0.5, 0.5];
    let color = [0.45, 0.7, 0.32];
    for k in 0..5 {
        let a = k as f32 * std::f32::consts::TAU / 5.0;
        let dir = Vec3::new(a.cos() * 0.55, 0.72, a.sin() * 0.55).normalize();
        tuft(&mut m, Vec3::new(0.0, 0.05, 0.0), dir, 0.34, uv, color);
    }
    m
}

pub fn shrub() -> MeshData {
    let mut m = MeshData::new();
    let uv = [0.5, 0.5, 1.0, 1.0];
    let color = [0.28, 0.42, 0.2];
    for k in 0..7 {
        let a = k as f32 * 1.7;
        let y = 0.22 + (k % 3) as f32 * 0.12;
        let r = 0.12 + (k % 2) as f32 * 0.08;
        let dir = Vec3::new(a.cos() * 0.4, 0.85, a.sin() * 0.4).normalize();
        tuft(&mut m, Vec3::new(a.cos() * r, y, a.sin() * r), dir, 0.28, uv, color);
    }
    m
}

pub fn rock() -> MeshData {
    let mut m = MeshData::new();
    let color = [0.42, 0.4, 0.36];
    let sides = 6;
    let stacks = 4;
    for iy in 0..stacks {
        let v0 = iy as f32 / stacks as f32;
        let v1 = (iy + 1) as f32 / stacks as f32;
        let y0 = (v0 - 0.5) * 0.9;
        let y1 = (v1 - 0.5) * 0.9;
        let r0 = (1.0 - (v0 * 2.0 - 1.0).powi(2)).sqrt() * 0.72;
        let r1 = (1.0 - (v1 * 2.0 - 1.0).powi(2)).sqrt() * 0.72;
        for ix in 0..sides {
            let a0 = ix as f32 / sides as f32 * std::f32::consts::TAU;
            let a1 = (ix + 1) as f32 / sides as f32 * std::f32::consts::TAU;
            let puff = |a: f32, v: f32| 0.82 + texel_hash((a * 3.0) as i32, (v * 5.0) as i32) * 0.36;
            let p = |a: f32, y: f32, r: f32, v: f32| {
                let k = puff(a, v);
                Vec3::new(a.cos() * r * k, y * (0.7 + 0.3 * k) + 0.12, a.sin() * r * k * 0.86)
            };
            m.face(
                [p(a0, y0, r0, v0), p(a1, y0, r0, v0), p(a1, y1, r1, v1), p(a0, y1, r1, v1)],
                color,
                4.0,
            );
        }
    }
    m
}

pub fn fallen_log() -> MeshData {
    let mut m = MeshData::new();
    tube(
        &mut m,
        Vec3::new(-1.15, 0.22, 0.0),
        Vec3::new(1.2, 0.3, 0.15),
        0.2,
        0.16,
        6,
        [0.55, 0.4, 0.24],
    );
    m
}

pub fn stump() -> MeshData {
    let mut m = MeshData::new();
    tube(&mut m, Vec3::ZERO, Vec3::Y * 0.48, 0.28, 0.24, 6, [0.5, 0.36, 0.22]);
    m
}

/// Camera-facing card. The texture is a baked view of a 3D tree.
pub fn impostor_quad() -> MeshData {
    let mut m = MeshData::new();
    let color = [1.0, 1.0, 1.0];
    let bl = Vec3::new(-0.5, 0.0, 0.0);
    let br = Vec3::new(0.5, 0.0, 0.0);
    let tr = Vec3::new(0.5, 1.0, 0.0);
    let tl = Vec3::new(-0.5, 1.0, 0.0);
    let n = Vec3::Z;
    let i0 = m.push(bl, n, color, 5.0);
    let i1 = m.push(br, n, color, 5.0);
    let i2 = m.push(tr, n, color, 5.0);
    let i3 = m.push(tl, n, color, 5.0);
    m.set_uv(i0, [0.0, 0.0]);
    m.set_uv(i1, [1.0, 0.0]);
    m.set_uv(i2, [1.0, 1.0]);
    m.set_uv(i3, [0.0, 1.0]);
    m.tri(i0, i1, i2);
    m.tri(i0, i2, i3);
    m
}

fn conifer(full: bool, pine: bool) -> MeshData {
    let mut m = MeshData::new();
    let h = if pine { 11.5 } else { 13.6 };
    let r0 = if pine { 0.24 } else { 0.2 };
    tube(&mut m, Vec3::ZERO, Vec3::Y * h * 0.94, r0, 0.035, 8, [0.62, 0.46, 0.28]);
    let whorls = if full {
        if pine { 9 } else { 12 }
    } else if pine {
        7
    } else {
        9
    };
    let arms = if full { 6 } else { 5 };
    let uv = [0.0, 0.5, 0.5, 1.0];
    let color = if pine { [0.72, 0.78, 0.42] } else { [0.42, 0.58, 0.36] };
    let reach = if pine { 2.9 } else { 2.15 };
    for i in 0..whorls {
        let t = (i as f32 + 0.35) / whorls as f32;
        let y = 1.7 + t * (h - 2.4);
        let len = reach * (1.0 - t).powf(if pine { 0.5 } else { 0.7 }) + 0.28;
        let droop = if pine { -0.16 - 0.08 * (1.0 - t) } else { -0.46 + t * 0.22 };
        let spin = i as f32 * 0.85 + if pine { 0.3 } else { 0.15 };
        for k in 0..arms {
            let a = spin + k as f32 * std::f32::consts::TAU / arms as f32;
            let dir = Vec3::new(a.cos(), droop, a.sin()).normalize();
            let origin = Vec3::new(a.cos() * r0 * 0.4, y, a.sin() * r0 * 0.4);
            let end = origin + dir * len;
            tube(&mut m, origin, end, 0.032, 0.01, 3, [0.4, 0.28, 0.16]);
            let tufts = if full { 5 } else { 4 };
            for s in 0..tufts {
                let u = 0.22 + s as f32 * (0.62 / tufts as f32);
                tuft(&mut m, origin + dir * len * u, dir, if pine { 1.05 } else { 0.86 }, uv, color);
            }
        }
    }
    let extra = if full { 16 } else { 12 };
    for i in 0..extra {
        let t = (i as f32 + 0.5) / extra as f32;
        let y = 2.4 + t * (h - 3.2);
        let a = i as f32 * 2.399963;
        let len = reach * (1.0 - t).powf(0.62) * 0.92;
        let droop = if pine { -0.08 } else { -0.32 };
        let dir = Vec3::new(a.cos(), droop, a.sin()).normalize();
        let origin = Vec3::new(a.cos() * r0, y, a.sin() * r0);
        tuft(&mut m, origin + dir * len * 0.72, dir, if pine { 1.2 } else { 0.95 }, uv, color);
    }
    m
}

fn birch_tree(full: bool) -> MeshData {
    let mut m = MeshData::new();
    tube(&mut m, Vec3::ZERO, Vec3::Y * 7.4, 0.16, 0.05, 8, [0.78, 0.8, 0.72]);
    let uv = [0.5, 0.5, 1.0, 1.0];
    let color = [0.55, 0.7, 0.32];
    for k in 0..3 {
        let a = k as f32 * std::f32::consts::TAU / 3.0 + 0.4;
        let dir = Vec3::new(a.cos() * 0.42, 0.92, a.sin() * 0.42).normalize();
        let origin = Vec3::new(a.cos() * 0.05, 3.1, a.sin() * 0.05);
        tube(&mut m, origin, origin + dir * 3.8, 0.05, 0.02, 3, [0.88, 0.89, 0.8]);
    }
    let n = if full { 22 } else { 12 };
    for i in 0..n {
        let a = i as f32 * 2.399;
        let y = 4.4 + (i % 4) as f32 * 0.85;
        let r = 0.35 + (i % 3) as f32 * 0.28;
        let dir = Vec3::new(a.cos() * 0.35, 0.9, a.sin() * 0.35).normalize();
        tuft(&mut m, Vec3::new(a.cos() * r, y, a.sin() * r), dir, 0.46, uv, color);
    }
    m
}

fn tube(m: &mut MeshData, a: Vec3, b: Vec3, r0: f32, r1: f32, sides: i32, color: [f32; 3]) {
    let span = b - a;
    let len = span.length();
    if len < 1e-4 {
        return;
    }
    let dir = span / len;
    let mut side = dir.cross(Vec3::Y);
    if side.length_squared() < 1e-6 {
        side = dir.cross(Vec3::X);
    }
    side = side.normalize();
    let up = side.cross(dir).normalize();
    for i in 0..sides {
        let t0 = i as f32 / sides as f32 * std::f32::consts::TAU;
        let t1 = (i + 1) as f32 / sides as f32 * std::f32::consts::TAU;
        let (s0, c0) = t0.sin_cos();
        let (s1, c1) = t1.sin_cos();
        let n0 = side * c0 + up * s0;
        let n1 = side * c1 + up * s1;
        let p0 = a + n0 * r0;
        let p1 = a + n1 * r0;
        let p2 = b + n1 * r1;
        let p3 = b + n0 * r1;
        let u0 = i as f32 / sides as f32;
        let u1 = (i + 1) as f32 / sides as f32;
        let v1 = (len * 0.42).max(0.15);
        let i0 = m.push(p0, n0, color, 4.0);
        let i1 = m.push(p1, n1, color, 4.0);
        let i2 = m.push(p2, n1, color, 4.0);
        let i3 = m.push(p3, n0, color, 4.0);
        m.set_uv(i0, [u0, 0.0]);
        m.set_uv(i1, [u1, 0.0]);
        m.set_uv(i2, [u1, v1]);
        m.set_uv(i3, [u0, v1]);
        m.tri(i0, i1, i2);
        m.tri(i0, i2, i3);
    }
}

fn tuft(m: &mut MeshData, center: Vec3, dir: Vec3, size: f32, uv: [f32; 4], color: [f32; 3]) {
    let dir = if dir.length_squared() < 1e-6 { Vec3::Y } else { dir.normalize() };
    let mut side = dir.cross(Vec3::Y);
    if side.length_squared() < 1e-6 {
        side = Vec3::X;
    } else {
        side = side.normalize();
    }
    let up = side.cross(dir).normalize();
    // Three clumps facing out from the branch, so the crown is a mass rather than a cross.
    for i in 0..3 {
        let ang = i as f32 * std::f32::consts::TAU / 3.0 + 0.55;
        let (s, c) = ang.sin_cos();
        let radial = side * c + up * s;
        let tangent = up * c - side * s;
        let c0 = center + radial * size * 0.22;
        let hw = size * 0.5;
        let hl = size * 0.7;
        let bl = c0 - tangent * hw - dir * hl;
        let br = c0 + tangent * hw - dir * hl;
        let tr = c0 + tangent * hw * 0.78 + dir * hl;
        let tl = c0 - tangent * hw * 0.78 + dir * hl;
        let n = radial;
        let i0 = m.push(bl, n, color, 5.0);
        let i1 = m.push(br, n, color, 5.0);
        let i2 = m.push(tr, n, color, 5.0);
        let i3 = m.push(tl, n, color, 5.0);
        m.set_uv(i0, [uv[0], uv[1]]);
        m.set_uv(i1, [uv[2], uv[1]]);
        m.set_uv(i2, [uv[2], uv[3]]);
        m.set_uv(i3, [uv[0], uv[3]]);
        m.tri(i0, i1, i2);
        m.tri(i0, i2, i3);
    }
}

fn foliage_quad(m: &mut MeshData, origin: Vec3, axis: Vec3, half_w: f32, h: f32, uv: [f32; 4], color: [f32; 3]) {
    let bl = origin - axis * half_w;
    let br = origin + axis * half_w;
    let tr = br + Vec3::Y * h;
    let tl = bl + Vec3::Y * h;
    let n = (br - bl).cross(tr - bl).normalize_or_zero();
    let n = if n.length_squared() < 0.1 { Vec3::Z } else { n };
    let i0 = m.push(bl, n, color, 5.0);
    let i1 = m.push(br, n, color, 5.0);
    let i2 = m.push(tr, n, color, 5.0);
    let i3 = m.push(tl, n, color, 5.0);
    m.set_uv(i0, [uv[0], uv[1]]);
    m.set_uv(i1, [uv[2], uv[1]]);
    m.set_uv(i2, [uv[2], uv[3]]);
    m.set_uv(i3, [uv[0], uv[3]]);
    m.tri(i0, i1, i2);
    m.tri(i0, i2, i3);
}

pub const FOLIAGE_SIZE: i32 = 1024;
pub const GROUND_LAYER: i32 = 512;

/// Bottom-left fern, bottom-right grass, top-left needles, top-right leaves.
/// Row 0 is the bottom of the texture.
pub fn foliage_rgba() -> Vec<u8> {
    let n = FOLIAGE_SIZE;
    let mut img = vec![0u8; (n * n * 4) as usize];
    let half = n / 2;
    for y in 0..n {
        for x in 0..n {
            let px = if y < half && x < half {
                fern_frond(x, y, half, half)
            } else if y < half {
                grass_tuft(x - half, y, half, half)
            } else if x < half {
                needle_tuft(x, y - half, half, half)
            } else {
                leaf_cluster(x - half, y - half, half, half)
            };
            let i = ((y * n + x) * 4) as usize;
            img[i] = px[0];
            img[i + 1] = px[1];
            img[i + 2] = px[2];
            img[i + 3] = px[3];
        }
    }
    img
}

/// 0 grass, 1 needle duff, 2 dirt, 3 asphalt, 4 moss, 5 rock. Alpha is height.
pub fn ground_layer(kind: u8) -> Vec<u8> {
    let n = GROUND_LAYER;
    let mut img = vec![0u8; (n * n * 4) as usize];
    for y in 0..n {
        for x in 0..n {
            let px = match kind {
                0 => grass_mat(x, y, n),
                1 => duff_mat(x, y, n),
                2 => dirt_mat(x, y, n),
                4 => moss_mat(x, y, n),
                5 => rock_mat(x, y, n),
                _ => asphalt_mat(x, y, n),
            };
            let i = ((y * n + x) * 4) as usize;
            img[i] = px[0];
            img[i + 1] = px[1];
            img[i + 2] = px[2];
            img[i + 3] = px[3];
        }
    }
    img
}

fn rgba(r: f32, g: f32, b: f32, a: f32) -> [u8; 4] {
    let c = |v: f32| v.clamp(0.0, 255.0) as u8;
    [c(r), c(g), c(b), c(a.clamp(0.0, 1.0) * 255.0)]
}

fn texel_hash(ix: i32, iy: i32) -> f32 {
    let mut n = ix.wrapping_mul(374761393) ^ iy.wrapping_mul(668265263);
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    (n as u32 as f32) * (1.0 / u32::MAX as f32)
}

fn needle_tuft(x: i32, y: i32, w: i32, h: i32) -> [u8; 4] {
    let u = x as f32 / (w - 1) as f32;
    let v = y as f32 / (h - 1) as f32;
    let bleed = [8, 14, 8, 0];
    let dx = (u - 0.5) * 1.15;
    let dy = v - 0.46;
    let radial = (dx * dx + dy * dy).sqrt();
    let mut alpha = (1.0 - terrain::smoothstep(0.06, 0.34, radial)) * 0.92;
    let mut light = 0.55 + (0.2 - dy).clamp(0.0, 0.4);
    for i in 0..40 {
        let ang = i as f32 * 0.157 + texel_hash(i, 2) * 0.15;
        let len = 0.16 + texel_hash(i, 4) * 0.28;
        let along = dx * ang.cos() + dy * ang.sin();
        let across = -dx * ang.sin() + dy * ang.cos();
        let halfw = 0.018 + texel_hash(i, 6) * 0.016;
        let in_w = 1.0 - terrain::smoothstep(halfw * 0.25, halfw, across.abs());
        let in_l = terrain::smoothstep(-0.03, 0.02, along) * (1.0 - terrain::smoothstep(len * 0.55, len, along));
        let a = in_w * in_l;
        if a > alpha {
            alpha = a;
            light = 0.4 + along / len.max(0.05) * 0.6;
        }
    }
    if alpha < 0.08 {
        return bleed;
    }
    let shade = 0.45 + 0.55 * light;
    rgba((12.0 + light * 22.0) * shade, (32.0 + light * 48.0) * shade, (16.0 + light * 14.0) * shade, alpha)
}

fn fern_frond(x: i32, y: i32, w: i32, h: i32) -> [u8; 4] {
    let u = x as f32 / (w - 1) as f32;
    let v = y as f32 / (h - 1) as f32;
    let bleed = [10, 18, 8, 0];
    let stem = 1.0 - terrain::smoothstep(0.012, 0.028, (u - 0.5).abs());
    let stem_h = terrain::smoothstep(0.02, 0.08, v);
    let mut alpha = stem * stem_h * 0.9;
    let mut light = 0.45 + v * 0.4;
    for i in 0..9 {
        let y0 = 0.12 + i as f32 * 0.09;
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let tip = Vec2n { x: 0.5 + side * 0.28, y: y0 + 0.08 };
        let base = Vec2n { x: 0.5, y: y0 };
        let abx = tip.x - base.x;
        let aby = tip.y - base.y;
        let apx = u - base.x;
        let apy = v - base.y;
        let ab2 = abx * abx + aby * aby;
        let t = if ab2 < 1e-5 { 0.0 } else { ((apx * abx + apy * aby) / ab2).clamp(0.0, 1.0) };
        let dx = u - (base.x + abx * t);
        let dy = v - (base.y + aby * t);
        let d = (dx * dx + dy * dy).sqrt();
        let halfw = 0.035 * (1.0 - t * 0.65);
        let a = (1.0 - terrain::smoothstep(halfw * 0.3, halfw, d)) * terrain::smoothstep(0.0, 0.05, t) * (1.0 - terrain::smoothstep(0.85, 1.0, t));
        if a > alpha {
            alpha = a;
            light = 0.4 + t * 0.55;
        }
    }
    if alpha < 0.06 {
        return bleed;
    }
    rgba(18.0 + light * 20.0, 40.0 + light * 50.0, 16.0 + light * 12.0, alpha)
}

struct Vec2n {
    x: f32,
    y: f32,
}

fn spruce_billboard(x: i32, y: i32, w: i32, h: i32) -> [u8; 4] {
    let u = x as f32 / (w - 1) as f32;
    let v = y as f32 / (h - 1) as f32;
    let bleed = [8, 16, 10, 0];
    if v < 0.16 && (u - 0.5).abs() < 0.018 {
        return rgba(34.0, 20.0, 11.0, 1.0);
    }
    if v < 0.06 {
        return bleed;
    }
    let vv = ((v - 0.06) / 0.94).clamp(0.0, 1.0);
    let nse = noise_tile(u * 1.6, vv * 2.4, 6);
    let fine = noise_tile(u * 5.0, vv * 8.0, 14);
    let half = ((1.0 - vv).powf(0.62) * 0.36 + 0.015) * (0.78 + 0.38 * nse);
    let dist = (u - 0.5).abs();
    let edge = half - dist;
    if edge <= 0.0 {
        return bleed;
    }
    let feather = (edge / 0.06).clamp(0.0, 1.0);
    let alpha = feather * (0.9 + 0.1 * fine);
    if alpha < 0.08 {
        return bleed;
    }
    let outness = (dist / half.max(0.02)).clamp(0.0, 1.0);
    let light = 0.18 + outness * 0.72 + fine * 0.16 + vv * 0.08;
    let shade = 0.42 + 0.58 * outness;
    rgba(
        (4.0 + light * 16.0) * shade,
        (8.0 + light * 42.0) * shade,
        (6.0 + light * 10.0) * shade,
        alpha,
    )
}

fn branch_fan(x: i32, y: i32, w: i32, h: i32) -> [u8; 4] {
    let u = x as f32 / (w - 1) as f32;
    let v = y as f32 / (h - 1) as f32;
    let bleed = [8, 16, 10, 0];
    let across = (v - 0.5).abs();
    let n1 = noise_tile(u * 2.4, v * 1.8, 7);
    let n2 = noise_tile(u * 6.0, v * 5.0, 15);
    let half = 0.46 * (1.0 - u * 0.78) * (0.72 + 0.45 * n1);
    let edge = half - across;
    if edge <= 0.0 || u < 0.02 || u > 0.97 {
        return bleed;
    }
    let feather = (edge / 0.09).clamp(0.0, 1.0);
    let streak = (v * 36.0 + n2 * 5.0).sin() * 0.5 + 0.5;
    let alpha = feather * (0.5 + 0.5 * streak) * (0.62 + 0.38 * n1);
    if alpha < 0.07 {
        return bleed;
    }
    let outer = (across / half.max(0.04)).clamp(0.0, 1.0);
    let light = 0.3 + u * 0.28 + (1.0 - outer) * 0.22 + streak * 0.16;
    rgba(7.0 + light * 20.0, 18.0 + light * 58.0, 10.0 + light * 14.0, alpha)
}

fn leaf_cluster(x: i32, y: i32, w: i32, h: i32) -> [u8; 4] {
    let u = x as f32 / (w - 1) as f32;
    let v = y as f32 / (h - 1) as f32;
    let bleed = [26, 44, 24, 0];
    let mut alpha = 0.0;
    let mut shade = 0.5;
    for i in 0..18 {
        let cx = 0.22 + texel_hash(i, 1) * 0.56;
        let cy = 0.16 + texel_hash(i, 2) * 0.66;
        let rx = 0.18 + texel_hash(i, 3) * 0.14;
        let ry = 0.16 + texel_hash(i, 4) * 0.16;
        let dx = (u - cx) / rx;
        let dy = (v - cy) / ry;
        let d = (dx * dx + dy * dy).sqrt();
        let a = 1.0 - terrain::smoothstep(0.62, 1.0, d);
        if a > alpha {
            alpha = a;
            shade = 0.42 + texel_hash(i, 6) * 0.5 + (1.0 - d).clamp(0.0, 1.0) * 0.12;
        }
    }
    if alpha < 0.05 {
        return bleed;
    }
    let vein = ((u * 28.0).sin() * (v * 22.0).cos()).abs();
    rgba(16.0 + shade * 26.0 + vein * 6.0, 32.0 + shade * 44.0, 14.0 + shade * 10.0, alpha)
}

fn grass_tuft(x: i32, y: i32, w: i32, h: i32) -> [u8; 4] {
    let u = x as f32 / (w - 1) as f32;
    let v = y as f32 / (h - 1) as f32;
    let bleed = [36, 64, 28, 0];
    let mut alpha = 0.0;
    let mut light = 0.5;
    for i in 0..7 {
        let cx = 0.1 + i as f32 * 0.125 + texel_hash(i, 3) * 0.03;
        let lean = (texel_hash(i, 9) - 0.5) * 0.22;
        let halfw = 0.03 + texel_hash(i, 4) * 0.018;
        let tip = 0.7 + texel_hash(i, 5) * 0.28;
        let cu = cx + lean * v;
        let in_w = 1.0 - terrain::smoothstep(halfw * 0.2, halfw, (u - cu).abs());
        let in_h = terrain::smoothstep(0.0, 0.06, v) * (1.0 - terrain::smoothstep(tip - 0.1, tip, v));
        let b = in_w * in_h;
        if b > alpha {
            alpha = b;
            light = 0.4 + v * 0.6;
        }
    }
    if alpha < 0.04 {
        return bleed;
    }
    rgba(36.0 + light * 55.0, 88.0 + light * 100.0, 28.0 + light * 22.0, alpha)
}

fn noise_tile(u: f32, v: f32, period: i32) -> f32 {
    let x = u * period as f32;
    let y = v * period as f32;
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let h = |ix: i32, iy: i32| texel_hash(ix.rem_euclid(period), iy.rem_euclid(period));
    let a = h(x0, y0);
    let b = h(x0 + 1, y0);
    let c = h(x0, y0 + 1);
    let d = h(x0 + 1, y0 + 1);
    a + (b - a) * sx + (c - a) * sy + (a - b - c + d) * sx * sy
}

fn grass_mat(x: i32, y: i32, n: i32) -> [u8; 4] {
    let u = x as f32 / n as f32;
    let v = y as f32 / n as f32;
    let soil = noise_tile(u, v, 11);
    let fine = noise_tile(u + 0.17, v + 0.11, 23);
    let blot = noise_tile(u * 1.3 + 0.3, v * 1.3, 7);
    let r = 28.0 + soil * 18.0 + blot * 10.0;
    let g = 42.0 + soil * 22.0 + blot * 14.0 + fine * 6.0;
    let b = 18.0 + soil * 8.0;
    let hgt = 0.35 + blot * 0.28 + fine * 0.08;
    rgba(r, g, b, hgt)
}

fn moss_mat(x: i32, y: i32, n: i32) -> [u8; 4] {
    let u = x as f32 / n as f32;
    let v = y as f32 / n as f32;
    let nse = noise_tile(u, v, 5);
    let fine = noise_tile(u, v, 15);
    let r = 22.0 + nse * 14.0;
    let g = 38.0 + nse * 26.0 + fine * 8.0;
    let b = 16.0 + nse * 8.0;
    rgba(r, g, b, 0.4 + nse * 0.25 + fine * 0.06)
}

fn rock_mat(x: i32, y: i32, n: i32) -> [u8; 4] {
    let u = x as f32 / n as f32;
    let v = y as f32 / n as f32;
    let nse = noise_tile(u, v, 4);
    let crack = noise_tile(u + 0.4, v * 1.3, 9);
    let shade = 62.0 + nse * 36.0 - terrain::smoothstep(0.72, 0.9, crack) * 22.0;
    let hgt = 0.3 + nse * 0.45 + crack * 0.12;
    rgba(shade, shade * 0.96, shade * 0.9, hgt)
}

pub fn bark_rgba() -> Vec<u8> {
    let n = 512;
    let mut img = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let u = x as f32 / n as f32;
            let v = y as f32 / n as f32;
            let ridge = noise_tile(u, v * 0.35, 8);
            let fine = noise_tile(u * 2.0, v, 18);
            let groove = terrain::smoothstep(0.18, 0.0, (noise_tile(u, v * 0.2, 6) - 0.5).abs());
            let shade = 78.0 + ridge * 40.0 + fine * 12.0 - groove * 30.0;
            let i = (y * n + x) * 4;
            img[i] = shade as u8;
            img[i + 1] = (shade * 0.72) as u8;
            img[i + 2] = (shade * 0.48) as u8;
            img[i + 3] = 255;
        }
    }
    img
}

fn duff_mat(x: i32, y: i32, n: i32) -> [u8; 4] {
    let u = x as f32 / n as f32;
    let v = y as f32 / n as f32;
    let nse = noise_tile(u, v, 7);
    let fine = noise_tile(u, v, 21);
    let mut r = 48.0 + nse * 22.0;
    let mut g = 36.0 + nse * 14.0;
    let mut b = 18.0 + nse * 8.0;
    let mut hgt = 0.42 + fine * 0.05;
    let needle = texel_hash(x.rem_euclid(96), y.rem_euclid(96)) > 0.78 && fine > 0.45;
    if needle {
        r *= 0.75;
        g *= 0.72;
        b *= 0.7;
        hgt += 0.05;
    }
    let moss = terrain::smoothstep(0.55, 0.8, noise_tile(u + 0.3, v, 4));
    r = terrain::lerp(r, 30.0, moss * 0.45);
    g = terrain::lerp(g, 52.0, moss * 0.5);
    rgba(r, g, b, hgt)
}

fn dirt_mat(x: i32, y: i32, n: i32) -> [u8; 4] {
    let u = x as f32 / n as f32;
    let v = y as f32 / n as f32;
    let nse = noise_tile(u, v, 6);
    let grit = noise_tile(u, v, 16);
    let mut r = 64.0 + nse * 16.0;
    let mut g = 52.0 + nse * 12.0;
    let mut b = 32.0 + nse * 8.0;
    let mut hgt = 0.44 + grit * 0.05;
    if grit > 0.74 {
        let chip = 0.45 + texel_hash(x.rem_euclid(64), y.rem_euclid(64)) * 0.3;
        r = terrain::lerp(r, 130.0 * chip, 0.4);
        g = terrain::lerp(g, 118.0 * chip, 0.4);
        b = terrain::lerp(b, 96.0 * chip, 0.4);
        hgt += 0.04;
    }
    rgba(r, g, b, hgt)
}

fn asphalt_mat(x: i32, y: i32, n: i32) -> [u8; 4] {
    let u = x as f32 / n as f32;
    let v = y as f32 / n as f32;
    let nse = noise_tile(u, v, 10);
    let grit = noise_tile(u, v, 28);
    let mut shade = 28.0 + nse * 10.0 + grit * 6.0;
    if grit > 0.84 {
        shade += 10.0 + texel_hash(x.rem_euclid(48), y.rem_euclid(48)) * 8.0;
    }
    shade += (u * 12.0 * std::f32::consts::TAU).sin() * 1.2;
    let _ = v;
    rgba(shade, shade * 1.01, shade * 1.03, 0.5 + nse * 0.03)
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
