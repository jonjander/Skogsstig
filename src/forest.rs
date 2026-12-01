//! Where things grow. Pure placement, shared by the renderer and the tests.
//!
//! Trees stand in clumps with gaps between them. Spruce holds the low, damp
//! ground, pine the dry ridges, birch comes in patches and along edges. Dead
//! snags, saplings in the gaps, rocks in fields, logs, stumps and a dense
//! floor of bilberry, fern and grass close to the walker.

use crate::assets_gen::MODEL_NAMES;
use crate::terrain::{self, lerp, smoothstep, Shape, WATER_Y};

pub const CHUNK: f32 = 40.0;
/// Terrain cells per chunk side.
pub const RES: usize = 32;
const FIELD_N: usize = 8;
const TREE_CELLS: i32 = 13;
const COVER_CELLS: i32 = 56;

#[derive(Clone, Copy, Debug)]
pub struct Inst {
    pub model: u16,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub scale: f32,
    pub yaw: f32,
    /// Ground normal x/z. Zero for things that stand upright.
    pub nx: f32,
    pub nz: f32,
    pub seed: f32,
}

impl Inst {
    pub fn pack(&self, out: &mut Vec<f32>) {
        out.extend_from_slice(&[self.x, self.y, self.z, self.scale, self.yaw, self.nx, self.nz, self.seed]);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Full-size tree with an impostor.
    Tree,
    Young,
    /// Rocks, logs, stumps.
    Prop,
    /// Branches and roots.
    Litter,
    Fern,
    Grass,
    Bilberry,
}

pub fn kind_of(name: &str) -> Kind {
    if name.starts_with("spruce_young") || name.starts_with("pine_young") {
        Kind::Young
    } else if name.starts_with("spruce") || name.starts_with("pine_") || name.starts_with("birch") || name.starts_with("snag") {
        Kind::Tree
    } else if name.starts_with("dry_branches") || name.starts_with("pine_roots") {
        Kind::Litter
    } else if name.starts_with("fern") {
        Kind::Fern
    } else if name.starts_with("grass") {
        Kind::Grass
    } else if name.starts_with("bilberry") {
        Kind::Bilberry
    } else {
        Kind::Prop
    }
}

fn find(name: &str) -> u16 {
    MODEL_NAMES
        .iter()
        .position(|n| *n == name)
        .unwrap_or_else(|| panic!("model {name} missing")) as u16
}

fn find_all(prefix: &str) -> Vec<u16> {
    MODEL_NAMES
        .iter()
        .enumerate()
        .filter(|(_, n)| n.starts_with(prefix))
        .map(|(i, _)| i as u16)
        .collect()
}

pub struct Palette {
    pub spruce: Vec<u16>,
    pub pine: Vec<u16>,
    pub birch: Vec<u16>,
    pub snag: Vec<u16>,
    pub spruce_young: Vec<u16>,
    pub pine_young: Vec<u16>,
    pub log_thick: u16,
    pub log_thin: u16,
    pub stump: Vec<u16>,
    pub rock_big: Vec<u16>,
    pub rock_small: Vec<u16>,
    pub boulder: u16,
    pub branches: Vec<u16>,
    pub roots: Vec<u16>,
    pub fern_big: Vec<u16>,
    pub fern_small: Vec<u16>,
    pub grass: Vec<u16>,
    pub bilberry: Vec<u16>,
}

impl Palette {
    pub fn new() -> Self {
        Self {
            spruce: vec![find("spruce_a"), find("spruce_b"), find("spruce_c")],
            pine: vec![find("pine_a"), find("pine_b"), find("pine_c")],
            birch: find_all("birch_"),
            snag: find_all("snag_"),
            spruce_young: find_all("spruce_young"),
            pine_young: find_all("pine_young"),
            log_thick: find("log_thick"),
            log_thin: find("log_thin"),
            stump: find_all("tree_stump"),
            rock_big: find_all("rock_moss_set_01"),
            rock_small: find_all("rock_moss_set_02"),
            boulder: find("boulder_01"),
            branches: find_all("dry_branches"),
            roots: find_all("pine_roots"),
            fern_big: vec![find("fern_0"), find("fern_1")],
            fern_small: vec![find("fern_2"), find("fern_3")],
            grass: find_all("grass_"),
            bilberry: find_all("bilberry_"),
        }
    }
}

impl Default for Palette {
    fn default() -> Self {
        Self::new()
    }
}

fn rnd(a: i32, b: i32, c: i32, k: i32) -> f32 {
    let h = terrain::uhash(a.wrapping_mul(31).wrapping_add(k), b ^ c.wrapping_mul(0x5bd1e99));
    (h >> 8) as f32 / 16777216.0
}

fn pick(list: &[u16], r: f32) -> u16 {
    list[((r * list.len() as f32) as usize).min(list.len() - 1)]
}

/// Heights on a regular grid, (n + 1)² samples starting at the origin.
pub fn height_grid(shape: &Shape, ox: f32, oz: f32, step: f32, n: usize) -> Vec<f32> {
    let mut h = Vec::with_capacity((n + 1) * (n + 1));
    for iz in 0..=n {
        for ix in 0..=n {
            h.push(terrain::sample_height(ox + ix as f32 * step, oz + iz as f32 * step, shape));
        }
    }
    h
}

/// Coarse growth fields over one chunk, interpolated for every plant.
pub struct Fields {
    ox: f32,
    oz: f32,
    mask: Vec<f32>,
    clump: Vec<f32>,
    pine: Vec<f32>,
    birch: Vec<f32>,
    wet: Vec<f32>,
    rock: Vec<f32>,
    trail: Vec<f32>,
}

#[derive(Clone, Copy, Debug)]
pub struct Site {
    pub mask: f32,
    pub clump: f32,
    pub pine: f32,
    pub birch: f32,
    pub wet: f32,
    pub rock: f32,
    pub trail: f32,
}

impl Fields {
    pub fn new(shape: &Shape, cx: i32, cz: i32) -> Self {
        let ox = cx as f32 * CHUNK;
        let oz = cz as f32 * CHUNK;
        let n = FIELD_N + 1;
        let step = CHUNK / FIELD_N as f32;
        let mut f = Self {
            ox,
            oz,
            mask: Vec::with_capacity(n * n),
            clump: Vec::with_capacity(n * n),
            pine: Vec::with_capacity(n * n),
            birch: Vec::with_capacity(n * n),
            wet: Vec::with_capacity(n * n),
            rock: Vec::with_capacity(n * n),
            trail: Vec::with_capacity(n * n),
        };
        for iz in 0..n {
            for ix in 0..n {
                let x = ox + ix as f32 * step;
                let z = oz + iz as f32 * step;
                let h = terrain::sample_height(x, z, shape);
                let wet = (smoothstep(9.0, 1.5, h - WATER_Y)
                    + smoothstep(0.58, 0.75, terrain::fbm01(x, z, 1.0 / 60.0, 2, 51)) * 0.6)
                    .clamp(0.0, 1.0);
                let pine = (smoothstep(0.44, 0.7, terrain::fbm01(x, z, 1.0 / 260.0, 3, 21))
                    + smoothstep(22.0, 46.0, h) * 0.45
                    - wet * 0.45)
                    .clamp(0.0, 1.0);
                f.mask.push(terrain::forest_mask(x, z, shape));
                f.clump.push(smoothstep(0.3, 0.7, terrain::fbm01(x, z, 1.0 / 38.0, 3, 11)));
                f.pine.push(pine);
                f.birch.push(smoothstep(0.6, 0.78, terrain::fbm01(x, z, 1.0 / 140.0, 2, 31)));
                f.wet.push(wet);
                f.rock.push(smoothstep(0.56, 0.8, terrain::fbm01(x, z, 1.0 / 90.0, 3, 41)));
                let t = if terrain::trail_mask(x, z) > 0.0 {
                    terrain::trail_dist(x, z)
                } else {
                    99.0
                };
                f.trail.push(t);
            }
        }
        f
    }

    pub fn at(&self, x: f32, z: f32) -> Site {
        let step = CHUNK / FIELD_N as f32;
        let fx = ((x - self.ox) / step).clamp(0.0, FIELD_N as f32 - 0.0001);
        let fz = ((z - self.oz) / step).clamp(0.0, FIELD_N as f32 - 0.0001);
        let ix = fx as usize;
        let iz = fz as usize;
        let tx = fx - ix as f32;
        let tz = fz - iz as f32;
        let n = FIELD_N + 1;
        let i = iz * n + ix;
        let s = |v: &Vec<f32>| lerp(lerp(v[i], v[i + 1], tx), lerp(v[i + n], v[i + n + 1], tx), tz);
        Site {
            mask: s(&self.mask),
            clump: s(&self.clump),
            pine: s(&self.pine),
            birch: s(&self.birch),
            wet: s(&self.wet),
            rock: s(&self.rock),
            trail: s(&self.trail),
        }
    }
}

fn ground_normal(shape: &Shape, x: f32, z: f32) -> (f32, f32) {
    let e = 0.6;
    let hl = terrain::sample_height(x - e, z, shape);
    let hr = terrain::sample_height(x + e, z, shape);
    let hd = terrain::sample_height(x, z - e, shape);
    let hu = terrain::sample_height(x, z + e, shape);
    let n = glam::Vec3::new(hl - hr, 2.0 * e, hd - hu).normalize();
    (n.x, n.z)
}

fn path_clear(shape: &Shape, x: f32, z: f32, near_road: f32, deep: f32) -> bool {
    if z.abs() < near_road && x.abs() < 760.0 {
        return false;
    }
    let clearance = if z < 40.0 { deep + 2.8 } else { deep };
    if z > 2.0 && z > shape.z0 && z < shape.z1 && (x - terrain::spine_x(z)).abs() < clearance + 1.0 {
        if terrain::dist_to_spine(x, z) < clearance {
            return false;
        }
    }
    true
}

/// Summit and the view corridor off it stay clear, so a standing view sees the ridges.
pub fn blocks_knob_view(x: f32, z: f32) -> bool {
    let k = terrain::knob_pos();
    let dx = x - k.x;
    let dz = z - k.y;
    if dx * dx + dz * dz < 18.0 * 18.0 {
        return true;
    }
    let fx = -0.6442;
    let fz = 0.7648;
    let along = dx * fx + dz * fz;
    let side = dx * fz - dz * fx;
    along > 0.0 && along < 48.0 && side.abs() < 12.0 + along * 0.22
}

/// Trees of one chunk. Deterministic for a given salt, so a chunk seen from
/// far away and later walked into holds exactly the same trees.
pub fn trees(shape: &Shape, cx: i32, cz: i32, salt: i32, pal: &Palette, fields: &Fields) -> Vec<Inst> {
    let mut out = Vec::new();
    let cell = CHUNK / TREE_CELLS as f32;
    for j in 0..TREE_CELLS {
        for i in 0..TREE_CELLS {
            let gi = cx * TREE_CELLS + i;
            let gj = cz * TREE_CELLS + j;
            let r = |k: i32| rnd(gi, gj, salt, k);
            let x = cx as f32 * CHUNK + (i as f32 + 0.1 + 0.8 * r(0)) * cell;
            let z = cz as f32 * CHUNK + (j as f32 + 0.1 + 0.8 * r(1)) * cell;
            let s = fields.at(x, z);
            let edge_birch = z < 220.0 && z > 9.0 && r(2) < 0.05 && terrain::dist_to_spine(x, z) > 12.0;
            let p = s.mask * (0.34 + 0.66 * s.clump);
            let young_gap = s.mask > 0.35 && s.clump < 0.4 && r(9) < 0.045;
            if !(r(3) < p * 0.92 || edge_birch || young_gap) {
                continue;
            }
            if !path_clear(shape, x, z, 11.0, 3.4) || blocks_knob_view(x, z) {
                continue;
            }
            if s.trail < 2.6 && terrain::trail_mask(x, z) > 0.05 && terrain::trail_dist(x, z) < 1.8 {
                continue;
            }
            let y = terrain::sample_height(x, z, shape);
            if y < WATER_Y + 0.35 {
                continue;
            }
            let yaw = r(4) * std::f32::consts::TAU;
            let seed = r(5);
            if young_gap {
                let list = if s.pine > 0.5 { &pal.pine_young } else { &pal.spruce_young };
                out.push(Inst { model: pick(list, r(6)), x, y, z, scale: 1.6 + r(7) * 2.4, yaw, nx: 0.0, nz: 0.0, seed });
                continue;
            }
            let birch = edge_birch || r(6) < s.birch * 0.5 + (1.0 - s.mask) * 0.1;
            let pine = !birch && r(7) < s.pine;
            let snag = !birch && r(8) < 0.03 + 0.04 * s.clump * (1.0 - s.pine);
            let (model, scale) = if snag {
                (pick(&pal.snag, r(10)), 0.8 + r(11) * 0.45)
            } else if birch {
                (pick(&pal.birch, r(10)), 0.78 + r(11) * 0.4)
            } else if pine {
                (pick(&pal.pine, r(10)), 0.82 + r(11) * 0.42)
            } else {
                (pick(&pal.spruce, r(10)), 0.8 + r(11) * 0.6)
            };
            out.push(Inst { model, x, y, z, scale, yaw, nx: 0.0, nz: 0.0, seed });
            if !birch && !snag && scale > 1.0 && r(12) < 0.3 {
                out.push(Inst {
                    model: pick(&pal.roots, r(13)),
                    x,
                    y: y - 0.03,
                    z,
                    scale: scale * 1.15,
                    yaw: r(14) * std::f32::consts::TAU,
                    nx: 0.0,
                    nz: 0.0,
                    seed,
                });
            }
        }
    }
    out
}

/// Rocks, logs, stumps and fallen branches of one chunk.
pub fn props(shape: &Shape, cx: i32, cz: i32, salt: i32, pal: &Palette, fields: &Fields) -> Vec<Inst> {
    let mut out = Vec::new();
    let ox = cx as f32 * CHUNK;
    let oz = cz as f32 * CHUNK;
    let place = |k: i32, model: u16, scale: f32, sink: f32, tilt: bool, out: &mut Vec<Inst>| -> bool {
        let r = |q: i32| rnd(cx, cz, salt + 977, k * 16 + q);
        let x = ox + r(0) * CHUNK;
        let z = oz + r(1) * CHUNK;
        if !path_clear(shape, x, z, 7.5, 2.6) {
            return false;
        }
        if terrain::trail_mask(x, z) > 0.05 && terrain::trail_dist(x, z) < 1.5 {
            return false;
        }
        let y = terrain::sample_height(x, z, shape);
        if y < WATER_Y + 0.1 {
            return false;
        }
        let (nx, nz) = if tilt { ground_normal(shape, x, z) } else { (0.0, 0.0) };
        out.push(Inst { model, x, y: y - sink * scale, z, scale, yaw: r(2) * std::f32::consts::TAU, nx, nz, seed: r(3) });
        true
    };
    let r = |k: i32| rnd(cx, cz, salt + 31, k);
    let centre = fields.at(ox + CHUNK * 0.5, oz + CHUNK * 0.5);
    let forest = centre.mask;
    // Rock fields: big mossy boulders in clusters, small stones scattered.
    let rocky = centre.rock;
    let big = (rocky * 7.0 + forest * 1.2) as i32;
    for k in 0..big {
        if r(100 + k) < 0.75 {
            let m = pick(&pal.rock_big, r(120 + k));
            place(k, m, 0.7 + r(140 + k) * 1.5, 0.12, true, &mut out);
        }
    }
    let small = (rocky * 10.0 + forest * 5.0) as i32;
    for k in 0..small {
        let m = pick(&pal.rock_small, r(160 + k));
        place(20 + k, m, 0.45 + r(180 + k) * 1.1, 0.08, true, &mut out);
    }
    if r(5) < rocky * 0.8 {
        place(40, pal.boulder, 1.4 + r(6) * 2.2, 0.15, true, &mut out);
    }
    if forest > 0.2 {
        let logs = (forest * 3.4 * (0.4 + r(7))) as i32;
        for k in 0..logs {
            let m = if r(200 + k) < 0.55 { pal.log_thick } else { pal.log_thin };
            let s = if m == pal.log_thick { 0.65 + r(210 + k) * 0.6 } else { 1.0 + r(210 + k) * 0.9 };
            place(50 + k, m, s, 0.1, true, &mut out);
        }
        let stumps = (forest * 2.6 * r(8)) as i32 + 1;
        for k in 0..stumps {
            place(60 + k, pick(&pal.stump, r(220 + k)), 0.8 + r(230 + k) * 0.7, 0.04, true, &mut out);
        }
        let branches = (forest * 7.0) as i32;
        for k in 0..branches {
            place(70 + k, pick(&pal.branches, r(240 + k)), 1.0 + r(250 + k) * 1.3, 0.0, true, &mut out);
        }
    }
    out
}

/// The forest floor right around the walker: bilberry carpets, ferns in damp
/// hollows, grass in the open and along path edges.
pub fn cover(shape: &Shape, cx: i32, cz: i32, salt: i32, pal: &Palette, fields: &Fields, heights: &[f32]) -> Vec<Inst> {
    let mut out = Vec::new();
    let ox = cx as f32 * CHUNK;
    let oz = cz as f32 * CHUNK;
    let cell = CHUNK / COVER_CELLS as f32;
    let hstep = CHUNK / RES as f32;
    let hn = RES + 1;
    let height = |x: f32, z: f32| -> (f32, f32, f32) {
        let fx = ((x - ox) / hstep).clamp(0.0, RES as f32 - 0.0001);
        let fz = ((z - oz) / hstep).clamp(0.0, RES as f32 - 0.0001);
        let ix = fx as usize;
        let iz = fz as usize;
        let tx = fx - ix as f32;
        let tz = fz - iz as f32;
        let i = iz * hn + ix;
        let (a, b, c, d) = (heights[i], heights[i + 1], heights[i + hn], heights[i + hn + 1]);
        let y = lerp(lerp(a, b, tx), lerp(c, d, tx), tz);
        let n = glam::Vec3::new((a - b + c - d) * 0.5, hstep, (a - c + b - d) * 0.5).normalize();
        (y, n.x, n.z)
    };
    for j in 0..COVER_CELLS {
        for i in 0..COVER_CELLS {
            let gi = cx * COVER_CELLS + i;
            let gj = cz * COVER_CELLS + j;
            let r = |k: i32| rnd(gi, gj, salt + 501, k);
            let x = ox + (i as f32 + r(0)) * cell;
            let z = oz + (j as f32 + r(1)) * cell;
            // The road verge ends raggedly; a straight cut-off line reads as a trimmed hedge.
            let verge = 6.2 + terrain::fbm01(x, z, 1.0 / 7.0, 2, 83) * 5.0;
            if z.abs() < verge && x.abs() < 720.0 {
                continue;
            }
            let s = fields.at(x, z);
            let mut path_d = 99.0;
            if z > 3.0 && z > shape.z0 && z < shape.z1 {
                path_d = (x - terrain::spine_x(z)).abs();
            }
            if path_d < 1.25 {
                continue;
            }
            let mut trail = 99.0;
            if s.trail < 4.0 && terrain::trail_mask(x, z) > 0.05 {
                trail = terrain::trail_dist(x, z);
                if trail < 0.55 {
                    continue;
                }
            }
            let (y, nx, nz) = height(x, z);
            if y < WATER_Y + 0.15 {
                continue;
            }
            let edge = smoothstep(3.2, 1.4, path_d.min(trail));
            let patch_b = smoothstep(0.3, 0.62, terrain::fbm01(x, z, 1.0 / 9.0, 2, 61));
            let patch_f = smoothstep(0.42, 0.7, terrain::fbm01(x, z, 1.0 / 13.0, 2, 71));
            let bil = s.mask * (0.3 + 0.6 * s.pine) * (1.0 - s.wet * 0.6) * patch_b;
            let fern = s.mask * (0.12 + 0.88 * s.wet) * (1.0 - s.pine * 0.55) * patch_f * 0.55;
            let patch_g = smoothstep(0.32, 0.68, terrain::fbm01(x, z, 1.0 / 6.0, 2, 91));
            let grass = ((1.0 - s.mask) * 0.5 + edge * 0.45 + 0.04) * (0.2 + 0.8 * patch_g);
            let total = bil + fern + grass;
            let fill = (0.2 + total * 0.7).min(0.9);
            if r(2) > fill {
                continue;
            }
            let pickv = r(3) * total;
            let yaw = r(4) * std::f32::consts::TAU;
            let seed = r(5);
            let (model, scale, tilt) = if pickv < bil {
                (pick(&pal.bilberry, r(6)), 1.15 + r(7) * 0.9, 0.8)
            } else if pickv < bil + fern {
                if r(8) < 0.3 {
                    (pick(&pal.fern_big, r(6)), 1.5 + r(7) * 1.1, 0.5)
                } else {
                    (pick(&pal.fern_small, r(6)), 1.8 + r(7) * 1.4, 0.5)
                }
            } else {
                (pick(&pal.grass, r(6)), 0.45 + r(7) * r(7) * 1.1, 0.6)
            };
            out.push(Inst { model, x, y: y - 0.02, z, scale, yaw, nx: nx * tilt, nz: nz * tilt, seed });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_is_stable_and_respects_the_path() {
        let shape = Shape::make(1, -140.0, 9000.0);
        let pal = Palette::new();
        let mut count = 0;
        let mut kinds = std::collections::HashSet::new();
        for cz in 3..14 {
            for cx in -3..3 {
                let f = Fields::new(&shape, cx, cz);
                let a = trees(&shape, cx, cz, 1, &pal, &f);
                let b = trees(&shape, cx, cz, 1, &pal, &f);
                assert_eq!(a.len(), b.len());
                for t in &a {
                    assert!(!terrain::on_path(t.x, t.z), "tree on the path at {} {}", t.x, t.z);
                    assert!(t.y > WATER_Y, "tree in water");
                    kinds.insert(MODEL_NAMES[t.model as usize].split('_').next().unwrap().to_string());
                }
                count += a.len();
            }
        }
        let per_chunk = count as f32 / (11.0 * 6.0);
        assert!(per_chunk > 18.0 && per_chunk < 90.0, "trees per chunk {per_chunk}");
        for k in ["spruce", "pine", "birch", "snag"] {
            assert!(kinds.contains(k), "no {k} in the forest: {kinds:?}");
        }
    }

    #[test]
    fn the_forest_floor_is_dense_close_up() {
        let shape = Shape::make(1, -140.0, 9000.0);
        let pal = Palette::new();
        let (cx, cz) = (2, 12);
        let f = Fields::new(&shape, cx, cz);
        let h = height_grid(&shape, cx as f32 * CHUNK, cz as f32 * CHUNK, CHUNK / RES as f32, RES);
        let c = cover(&shape, cx, cz, 1, &pal, &f, &h);
        assert!(c.len() > 900, "cover {}", c.len());
    }
}
