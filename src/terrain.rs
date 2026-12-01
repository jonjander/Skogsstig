//! Geography, the path, and the slow way the forest stops adding up.
//!
//! The country road runs east-west and keeps going through the crossing.
//! The forest path leaves it toward the north. The path only gives way once
//! the player is deep among the trees and has actually left it. Landmarks stay
//! put; the worn ground and the trees behind you do not.

use glam::Vec2;

/// One day in seconds. Long days, short nights.
pub const CYCLE: f32 = 2400.0;
pub const ARM_Z: f32 = 700.0;
pub const WATER_Y: f32 = 4.4;
/// Asphalt half-width of the country road. The road lies on z = 0 and runs along x.
pub const ROAD_HALF: f32 = 3.45;
/// A rocky knob east of the path. Its top sits above the canopy.
pub const KNOB_Z: f32 = 214.0;

pub fn knob_pos() -> Vec2 {
    Vec2::new(spine_x(KNOB_Z) + 58.0, KNOB_Z)
}

#[derive(Clone, Copy, Debug)]
pub struct Marks {
    pub tower: Vec2,
    pub lake: Vec2,
    pub lake_r: f32,
    pub cabin: Vec2,
    pub fire: Vec2,
    pub vista: Vec2,
    pub vista_yaw: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub salt: i32,
    pub z0: f32,
    pub z1: f32,
    pub marks: Marks,
    pub cabin_y: f32,
    pub fire_y: f32,
    pub vista_y: f32,
    pub tower_y: f32,
}

impl Shape {
    pub fn make(salt: i32, z0: f32, z1: f32) -> Self {
        let marks = marks();
        let mut s = Self {
            salt,
            z0,
            z1,
            marks,
            cabin_y: 0.0,
            fire_y: 0.0,
            vista_y: 0.0,
            tower_y: 0.0,
        };
        s.cabin_y = relief(marks.cabin.x, marks.cabin.y, salt, marks);
        s.fire_y = relief(marks.fire.x, marks.fire.y, salt, marks);
        s.vista_y = spine_height(marks.vista.y, &s);
        s.tower_y = relief(marks.tower.x, marks.tower.y, salt, marks);
        s
    }
}

pub fn marks() -> Marks {
    let tz = 1220.0;
    let (rx, rz) = spine_right(tz);
    let tower = Vec2::new(spine_x(tz) + rx * 150.0, tz + rz * 150.0);
    let lake = Vec2::new(tower.x + rx * 230.0, tower.y + rz * 230.0);
    let cz = 1080.0;
    let (crx, crz) = spine_right(cz);
    let cabin = Vec2::new(spine_x(cz) - crx * 58.0, cz - crz * 58.0);
    let fz = 1560.0;
    let (frx, frz) = spine_right(fz);
    let fire = Vec2::new(spine_x(fz) - frx * 70.0, fz - frz * 70.0);
    let vz = 1360.0;
    let (vrx, vrz) = spine_right(vz);
    let vista = Vec2::new(spine_x(vz) + vrx * 34.0, vz + vrz * 34.0);
    let look = Vec2::new(vrx, vrz);
    Marks {
        tower,
        lake,
        lake_r: 86.0,
        cabin,
        fire,
        vista,
        vista_yaw: yaw_of(look),
    }
}

pub fn spine_x(z: f32) -> f32 {
    let mut x = (z * 0.011).sin() * 7.0;
    if z >= 280.0 {
        let t = z - 280.0;
        x += (t * 0.0065).sin() * 18.0 + (t * 0.017).sin() * 6.0;
    }
    x
}

pub fn spine_tangent(z: f32) -> Vec2 {
    let e = 2.5;
    let dx = spine_x(z + e) - spine_x(z - e);
    Vec2::new(dx, e * 2.0).normalize_or_zero()
}

pub fn spine_right(z: f32) -> (f32, f32) {
    let t = spine_tangent(z);
    (t.y, -t.x)
}

pub fn yaw_of(dir: Vec2) -> f32 {
    dir.x.atan2(dir.y)
}

pub fn angle_diff(a: f32, b: f32) -> f32 {
    let mut d = (a - b) % std::f32::consts::TAU;
    if d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    }
    if d < -std::f32::consts::PI {
        d += std::f32::consts::TAU;
    }
    d
}

fn hash_n(ix: i32, iz: i32) -> f32 {
    let mut n = ix.wrapping_mul(374761393).wrapping_add(iz.wrapping_mul(668265263));
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    ((n ^ (n >> 16)) as u32) as f32 / u32::MAX as f32
}

fn vnoise(x: f32, z: f32, salt: i32) -> f32 {
    let x0 = x.floor() as i32;
    let z0 = z.floor() as i32;
    let fx = {
        let t = x - x0 as f32;
        t * t * (3.0 - 2.0 * t)
    };
    let fz = {
        let t = z - z0 as f32;
        t * t * (3.0 - 2.0 * t)
    };
    let sx = salt.wrapping_mul(1013);
    let sz = salt.wrapping_mul(9176);
    let h = |ix: i32, iz: i32| hash_n(ix.wrapping_add(sx), iz.wrapping_add(sz));
    let a = h(x0, z0);
    let b = h(x0 + 1, z0);
    let c = h(x0, z0 + 1);
    let d = h(x0 + 1, z0 + 1);
    lerp(lerp(a, b, fx), lerp(c, d, fx), fz)
}

/// Fractal noise in 0..1 (median about 0.5).
pub fn fbm01(x: f32, z: f32, freq: f32, oct: i32, salt: i32) -> f32 {
    (fbm(x, z, freq, oct, salt) * 2.0).clamp(0.0, 1.0)
}

/// Fractal noise in 0..0.5. The land was shaped with this range, so it stays.
pub fn fbm(x: f32, z: f32, freq: f32, oct: i32, salt: i32) -> f32 {
    let mut a = 0.0;
    let mut amp = 0.5;
    let mut f = freq;
    let mut s = salt;
    let mut sum = 0.0;
    for _ in 0..oct {
        a += vnoise(x * f, z * f, s) * amp;
        sum += amp;
        f *= 2.03;
        amp *= 0.5;
        s = s.wrapping_add(17);
    }
    a / sum.max(0.0001)
}

pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn gauss(x: f32, z: f32, cx: f32, cz: f32, r: f32) -> f32 {
    let dx = x - cx;
    let dz = z - cz;
    (-(dx * dx + dz * dz) / (r * r)).exp()
}

pub fn dist_to_segment(px: f32, pz: f32, ax: f32, az: f32, bx: f32, bz: f32) -> f32 {
    let abx = bx - ax;
    let abz = bz - az;
    let apx = px - ax;
    let apz = pz - az;
    let ab2 = abx * abx + abz * abz;
    let t = if ab2 < 1e-5 {
        0.0
    } else {
        ((apx * abx + apz * abz) / ab2).clamp(0.0, 1.0)
    };
    let dx = px - (ax + abx * t);
    let dz = pz - (az + abz * t);
    (dx * dx + dz * dz).sqrt()
}

/// Large landform. Salt only touches the fine grit, so ridges stay put.
pub fn relief(x: f32, z: f32, salt: i32, marks: Marks) -> f32 {
    let broad = fbm(x, z, 0.00135, 4, 0);
    let ridge_n = fbm(x + 30.0, z - 18.0, 0.0025, 4, 0);
    let ridge = 1.0 - (ridge_n * 2.0 - 1.0).abs();
    let mid = fbm(x, z, 0.0075, 4, 0);
    let detail = fbm(x + salt as f32 * 3.0, z - salt as f32 * 2.0, 0.028, 3, salt);
    let mut y = broad * 16.0 + ridge * 28.0 + (mid - 0.5) * 12.0 + (detail - 0.5) * 2.4;

    // A shoulder east of the path, so the walk climbs beside a real hill.
    let across = x - spine_x(z);
    let shoulder = (-(across - 42.0) * (across - 42.0) / (50.0 * 50.0)).exp();
    let along = smoothstep(48.0, 150.0, z) * smoothstep(480.0, 250.0, z);
    y += shoulder * along * 18.0;
    let hollow = (-(across + 36.0) * (across + 36.0) / (28.0 * 28.0)).exp();
    y -= hollow * along * 6.0;
    let knob = knob_pos();
    y += gauss(x, z, knob.x, knob.y, 18.0) * 28.0;

    // Broad valleys sink below the water line and become lakes, away from the path and road.
    let basin = fbm01(x - 400.0, z + 900.0, 0.0011, 3, 5);
    let carve = smoothstep(0.52, 0.7, basin) * 34.0 + smoothstep(0.64, 0.78, basin) * 10.0;
    let keep = keep_dry(x, z, marks);
    y -= carve * (1.0 - keep);

    // Open country only along the road. The forest itself has ridges and hollows.
    let field = smoothstep(100.0, 18.0, z.abs());
    y = lerp(y, y * 0.16 + 2.7, field);

    y += gauss(x, z, marks.tower.x, marks.tower.y, 58.0) * 32.0;
    y = lerp(y, y.max(WATER_Y + 1.6), keep);

    let ld = Vec2::new(x, z).distance(marks.lake);
    let shore = marks.lake_r;
    if ld < shore + 48.0 {
        let basin = smoothstep(shore + 46.0, shore * 0.62, ld);
        y = lerp(y, WATER_Y - 2.4, basin);
        let ring = smoothstep(10.0, 0.0, (ld - shore).abs());
        y = lerp(y, WATER_Y + 0.25, ring * 0.85);
    }

    // Beyond the lake, seen from the tower, the land stays low and empty.
    let beyond = dist_to_segment(
        x,
        z,
        marks.tower.x,
        marks.tower.y,
        marks.lake.x + (marks.lake.x - marks.tower.x) * 0.85,
        marks.lake.y + (marks.lake.y - marks.tower.y) * 0.85,
    );
    if ld > shore {
        let open = smoothstep(70.0, 12.0, beyond) * smoothstep(shore, shore + 220.0, ld);
        y = lerp(y, y * 0.45 + 3.0, open * 0.75);
    }
    y
}

/// 1 where the land must stay above water: the path corridor, the road and the places.
fn keep_dry(x: f32, z: f32, marks: Marks) -> f32 {
    let path = smoothstep(170.0, 75.0, (x - spine_x(z)).abs()) * smoothstep(-30.0, 10.0, z);
    let road = smoothstep(150.0, 60.0, z);
    let p = Vec2::new(x, z);
    let mut k = path.max(road);
    for c in [marks.cabin, marks.fire, marks.vista, marks.tower] {
        k = k.max(smoothstep(160.0, 70.0, p.distance(c)));
    }
    k
}

/// Integer hash shared bit-for-bit with the terrain shader (`uhash` in GLSL).
pub fn uhash(x: i32, y: i32) -> u32 {
    let mut h = (x as u32).wrapping_mul(1597334677) ^ (y as u32).wrapping_mul(3812015801);
    h = (h ^ (h >> 16)).wrapping_mul(2246822519);
    h ^= h >> 13;
    h = h.wrapping_mul(3266489917);
    h ^ (h >> 16)
}

fn uhash01(x: i32, y: i32) -> f32 {
    (uhash(x, y) >> 8) as f32 / 16777216.0
}

fn unoise(x: f32, z: f32) -> f32 {
    let ix = x.floor();
    let iz = z.floor();
    let fx = x - ix;
    let fz = z - iz;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let (ix, iz) = (ix as i32, iz as i32);
    let a = uhash01(ix, iz);
    let b = uhash01(ix + 1, iz);
    let c = uhash01(ix, iz + 1);
    let d = uhash01(ix + 1, iz + 1);
    lerp(lerp(a, b, ux), lerp(c, d, ux), uz)
}

/// The field whose contour lines are the old forest trails.
pub fn trail_field(x: f32, z: f32) -> f32 {
    unoise(x / 230.0, z / 230.0) * 0.72 + unoise(x / 97.0 + 17.0, z / 97.0 - 5.0) * 0.28
}

/// Where trails exist at all. They break off now and then, like real ones.
pub fn trail_mask(x: f32, z: f32) -> f32 {
    let m = unoise(x / 420.0 + 40.0, z / 420.0 - 12.0);
    smoothstep(0.3, 0.42, m) * smoothstep(70.0, 130.0, z)
}

/// Approximate distance in metres to the nearest trail centre line.
pub fn trail_dist(x: f32, z: f32) -> f32 {
    const K: f32 = 2.6;
    let n = trail_field(x, z);
    let gx = trail_field(x + 1.0, z) - trail_field(x - 1.0, z);
    let gz = trail_field(x, z + 1.0) - trail_field(x, z - 1.0);
    let g = (gx * gx + gz * gz).sqrt() * 0.5;
    let f = (n * K + 0.5).fract() - 0.5;
    f.abs() / (K * g).max(1e-4)
}

/// 1 on a trail, fading out at its edges.
pub fn trail_weight(x: f32, z: f32) -> f32 {
    let mask = trail_mask(x, z);
    if mask <= 0.0 {
        return 0.0;
    }
    mask * (1.0 - smoothstep(0.45, 1.05, trail_dist(x, z)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    Asphalt,
    Gravel,
    Path,
    Forest,
}

/// What the feet are on, for footsteps.
pub fn ground_at(x: f32, z: f32, shape: &Shape) -> Ground {
    if on_asphalt(x, z) {
        return Ground::Asphalt;
    }
    if z.abs() < 5.6 && x.abs() < 700.0 {
        return Ground::Gravel;
    }
    let main = z > 3.5 && z > shape.z0 && z < shape.z1 && dist_to_spine(x, z) < 1.9;
    if main || trail_weight(x, z) > 0.5 {
        return Ground::Path;
    }
    Ground::Forest
}

fn spine_height(z: f32, shape: &Shape) -> f32 {
    let mut acc = 0.0;
    for dz in [-8.0, 0.0, 8.0] {
        let zz = z + dz;
        acc += relief(spine_x(zz), zz, shape.salt, shape.marks);
    }
    acc / 3.0
}

pub fn sample_height(x: f32, z: f32, shape: &Shape) -> f32 {
    let mut y = relief(x, z, shape.salt, shape.marks);
    y = flatten_disc(y, x, z, shape.marks.cabin, 14.0, shape.cabin_y);
    y = flatten_disc(y, x, z, shape.marks.fire, 16.0, shape.fire_y);
    y = flatten_disc(y, x, z, shape.marks.tower, 12.0, shape.tower_y);
    // A quiet clearing where a shape can line up later. Flat, not frightening by itself.
    y = flatten_disc(y, x, z, shape.marks.vista, 12.0, shape.vista_y);
    let look = Vec2::new(shape.marks.vista_yaw.sin(), shape.marks.vista_yaw.cos());
    let cluster = shape.marks.vista + look * 22.0;
    y = flatten_disc(y, x, z, cluster, 16.0, shape.vista_y);
    y = flatten_road(y, x, z, shape);
    y = flatten_path(y, x, z, shape);
    y
}

fn road_height(x: f32, shape: &Shape) -> f32 {
    let mut acc = 0.0;
    for dx in [-18.0, 0.0, 18.0] {
        acc += relief(x + dx, 0.0, shape.salt, shape.marks);
    }
    acc / 3.0
}

fn flatten_road(y: f32, x: f32, z: f32, shape: &Shape) -> f32 {
    if x.abs() > 760.0 {
        return y;
    }
    let dz = z.abs();
    if dz > 16.0 {
        return y;
    }
    let t = smoothstep(16.0, 3.2, dz) * smoothstep(760.0, 680.0, x.abs());
    lerp(y, road_height(x, shape), t)
}

fn flatten_disc(y: f32, x: f32, z: f32, c: Vec2, r: f32, target: f32) -> f32 {
    let d = Vec2::new(x, z).distance(c);
    let t = smoothstep(r, r * 0.4, d);
    lerp(y, target, t)
}

fn flatten_path(y: f32, x: f32, z: f32, shape: &Shape) -> f32 {
    // The dirt path leaves the road toward the north. It is not the road.
    if z < 4.0 || z <= shape.z0 || z >= shape.z1 {
        return y;
    }
    let sx = spine_x(z);
    let d = (x - sx).abs();
    let half = 3.4;
    if d > half {
        return y;
    }
    let t = smoothstep(half, half * 0.32, d);
    let mut target = spine_height(z, shape);
    let meet = smoothstep(40.0, 6.0, z);
    target = lerp(target, road_height(sx, shape), meet);
    lerp(y, target, t)
}

pub fn dist_to_spine(x: f32, z: f32) -> f32 {
    let mut best = f32::MAX;
    let mut s = z - 20.0;
    for _ in 0..21 {
        let sx = spine_x(s);
        let dx = x - sx;
        let dz = z - s;
        let d = (dx * dx + dz * dz).sqrt();
        if d < best {
            best = d;
        }
        s += 2.0;
    }
    best
}

pub fn on_path(x: f32, z: f32) -> bool {
    z > 4.0 && dist_to_spine(x, z) < 2.3
}

pub fn on_asphalt(x: f32, z: f32) -> bool {
    z.abs() < ROAD_HALF && x.abs() < 700.0
}

/// 0 in the fields, 1 in closed forest. Clearings stay open around places.
pub fn forest_mask(x: f32, z: f32, shape: &Shape) -> f32 {
    let m = shape.marks;
    // Open country along the road. The forest stands on the north side, where the path goes.
    let north = smoothstep(8.0, 18.0, z);
    let depth = smoothstep(14.0, 130.0, z);
    let mut mask = north * (0.78 + 0.22 * depth);
    mask *= 0.22 + 0.78 * smoothstep(0.28, 0.62, fbm01(x, z, 0.01, 3, 2));
    mask *= smoothstep(7.0, 20.0, Vec2::new(x, z).distance(m.fire));
    mask *= smoothstep(16.0, 30.0, Vec2::new(x, z).distance(m.cabin));
    mask *= smoothstep(6.0, 18.0, Vec2::new(x, z).distance(m.tower));
    mask *= smoothstep(m.lake_r - 2.0, m.lake_r + 16.0, Vec2::new(x, z).distance(m.lake));
    let look = Vec2::new(m.vista_yaw.sin(), m.vista_yaw.cos());
    let cluster = m.vista + look * 22.0;
    mask *= smoothstep(4.0, 18.0, Vec2::new(x, z).distance(cluster));
    // Keep a sightline from the path toward the ordinary landmarks.
    mask *= corridor(x, z, spine_x(m.cabin.y), m.cabin.y, m.cabin.x, m.cabin.y, 8.0);
    mask *= corridor(x, z, spine_x(m.tower.y), m.tower.y, m.tower.x, m.tower.y, 10.0);
    // The far side of the lake stays almost treeless so the water reads.
    let beyond = dist_to_segment(
        x,
        z,
        m.tower.x,
        m.tower.y,
        m.lake.x + (m.lake.x - m.tower.x),
        m.lake.y + (m.lake.y - m.tower.y),
    );
    if Vec2::new(x, z).distance(m.lake) > m.lake_r {
        let open = smoothstep(80.0, 18.0, beyond);
        mask *= 1.0 - open * 0.85;
    }
    mask.clamp(0.0, 1.0)
}

fn corridor(x: f32, z: f32, ax: f32, az: f32, bx: f32, bz: f32, width: f32) -> f32 {
    let d = dist_to_segment(x, z, ax, az, bx, bz);
    lerp(0.22, 1.0, smoothstep(width, width * 2.6, d))
}

pub fn sun_dir(time: f32) -> glam::Vec3 {
    let u = (time / CYCLE).rem_euclid(1.0);
    let elev = sun_elev(u);
    let az = u * std::f32::consts::TAU + 0.8;
    let h = (1.0 - elev * elev).max(0.08).sqrt();
    glam::Vec3::new(h * az.sin(), elev, h * az.cos()).normalize()
}

fn sun_elev(u: f32) -> f32 {
    const K: [(f32, f32); 6] = [
        (0.00, 0.42),
        (0.34, 0.16),
        (0.48, -0.20),
        (0.60, 0.06),
        (0.78, 0.62),
        (1.00, 0.42),
    ];
    if u <= K[0].0 {
        return K[0].1;
    }
    for w in K.windows(2) {
        let (u0, e0) = w[0];
        let (u1, e1) = w[1];
        if u <= u1 {
            let t = smoothstep(u0, u1, u);
            return lerp(e0, e1, t);
        }
    }
    K[5].1
}

/// How wrong the place has become.
/// 0 ordinary, 1 the way back is gone, 2 the way ahead is gone too.
#[derive(Clone, Debug)]
pub struct Fate {
    pub stage: u8,
    pub off_time: f32,
    pub armed: bool,
    pub leave_z: f32,
    pub heading_leave: f32,
    pub heading_mark: f32,
    pub lost_time: f32,
    pub z0: f32,
    pub z1: f32,
}

impl Fate {
    pub fn new() -> Self {
        Self {
            stage: 0,
            off_time: 0.0,
            armed: false,
            leave_z: 0.0,
            heading_leave: 0.0,
            heading_mark: 0.0,
            lost_time: 0.0,
            z0: -140.0,
            z1: 9000.0,
        }
    }

    #[allow(dead_code)]
    pub fn force_ahead_gone(&mut self) {
        if self.stage < 1 {
            self.stage = 1;
            self.z0 = self.leave_z;
        }
        self.stage = 2;
        self.z1 = if self.leave_z == 0.0 { self.z0 } else { self.leave_z };
        if self.z1 < self.z0 {
            self.z1 = self.z0;
        }
    }
}

impl Default for Fate {
    fn default() -> Self {
        Self::new()
    }
}

/// Step off the road at the start and nothing happens.
/// Deep in the trees, leaving the path and turning is how the way back goes.
pub fn update_fate(f: &mut Fate, x: f32, z: f32, yaw: f32, dt: f32) {
    if f.stage >= 2 {
        return;
    }
    let dist = dist_to_spine(x, z);
    let deep = z > ARM_Z;
    if f.stage == 0 {
        let off = deep && dist > 9.0;
        if off {
            f.off_time += dt;
            if f.off_time > 4.5 && !f.armed {
                f.armed = true;
                f.heading_leave = yaw;
                f.leave_z = z;
            }
        } else if dist < 3.6 || !deep {
            f.off_time = 0.0;
            f.armed = false;
        }
        if f.armed {
            let turned = angle_diff(yaw, f.heading_leave).abs() > 1.85;
            let far = dist > 26.0;
            let long = f.off_time > 24.0;
            if turned || far || long {
                f.stage = 1;
                f.z0 = f.leave_z;
                f.heading_mark = yaw;
                f.lost_time = 0.0;
            }
        }
        return;
    }
    f.lost_time += dt;
    let turned = angle_diff(yaw, f.heading_mark).abs() > 1.9;
    if (turned && f.lost_time > 16.0) || f.lost_time > 48.0 {
        f.stage = 2;
        f.z1 = f.leave_z;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_does_not_kink() {
        let a = spine_x(280.0 - 0.01);
        let b = spine_x(280.0 + 0.01);
        assert!((a - b).abs() < 0.05, "{a} vs {b}");
    }

    #[test]
    fn the_country_road_continues_through_the_crossing() {
        let shape = Shape::make(1, -140.0, 9000.0);
        for x in [-160.0_f32, 0.0, 210.0] {
            let y0 = sample_height(x, 0.0, &shape);
            let y1 = sample_height(x, 2.3, &shape);
            assert!((y0 - y1).abs() < 0.4, "road camber at {x}: {y0} {y1}");
            assert!((0.5..12.0).contains(&y0), "road height {y0}");
            assert!(on_asphalt(x, 0.2));
        }
        let z = 90.0;
        let px = spine_x(z);
        let a = sample_height(px, z, &shape);
        let b = sample_height(px + 1.3, z, &shape);
        assert!((a - b).abs() < 0.45, "path camber {a} {b}");
        assert!(on_path(px, z));
        assert!(!on_asphalt(px, z));
        assert!(!on_path(40.0, 0.2));
        let mut f = Fate::new();
        for _ in 0..400 {
            update_fate(&mut f, 180.0, 0.3, 1.5, 0.1);
        }
        assert_eq!(f.stage, 0);
        assert!(!f.armed);
    }

    #[test]
    fn the_lake_sits_under_the_tower() {
        let shape = Shape::make(1, -140.0, 9000.0);
        let th = sample_height(shape.marks.tower.x, shape.marks.tower.y, &shape);
        let lh = sample_height(shape.marks.lake.x, shape.marks.lake.y, &shape);
        assert!(th > lh + 12.0, "tower {th} lake {lh}");
        assert!(lh < WATER_Y + 0.6, "lake surface {lh}");
    }

    #[test]
    fn stepping_off_the_road_does_nothing() {
        let mut f = Fate::new();
        for _ in 0..400 {
            update_fate(&mut f, spine_x(80.0) + 40.0, 80.0, 1.2, 0.1);
        }
        assert_eq!(f.stage, 0);
        assert!(!f.armed);
    }

    #[test]
    fn the_early_forest_still_lets_you_wander_back() {
        let mut f = Fate::new();
        for _ in 0..300 {
            update_fate(&mut f, spine_x(420.0) + 30.0, 420.0, 2.4, 0.1);
        }
        assert_eq!(f.stage, 0, "early forest should stay ordinary");
    }

    #[test]
    fn a_short_step_off_the_deep_path_is_forgiven() {
        let mut f = Fate::new();
        let z = 860.0;
        for _ in 0..30 {
            update_fate(&mut f, spine_x(z) + 12.0, z, 0.4, 0.1);
        }
        assert!(f.off_time > 0.0 && f.off_time < 4.5);
        assert_eq!(f.stage, 0);
        update_fate(&mut f, spine_x(z), z, 0.2, 0.2);
        assert_eq!(f.off_time, 0.0);
        assert!(!f.armed);
    }

    #[test]
    fn turning_after_leaving_the_deep_path_takes_the_way_back() {
        let mut f = Fate::new();
        let z = 880.0;
        let x = spine_x(z) + 14.0;
        for _ in 0..50 {
            update_fate(&mut f, x, z, 0.3, 0.1);
        }
        assert!(f.armed);
        assert_eq!(f.stage, 0);
        update_fate(&mut f, x, z, 0.3 + 2.2, 0.1);
        assert_eq!(f.stage, 1);
        assert!((f.z0 - z).abs() < 0.1);
    }

    #[test]
    fn the_way_ahead_does_not_vanish_in_the_same_glance() {
        let mut f = Fate::new();
        let z = 900.0;
        let x = spine_x(z) + 16.0;
        for _ in 0..50 {
            update_fate(&mut f, x, z, 0.2, 0.1);
        }
        update_fate(&mut f, x, z, 2.4, 0.1);
        assert_eq!(f.stage, 1);
        update_fate(&mut f, x, z, 2.4 + 2.3, 0.1);
        assert_eq!(f.stage, 1, "the second loss waits");
        for _ in 0..520 {
            update_fate(&mut f, x, z, 2.4, 0.1);
        }
        assert_eq!(f.stage, 2);
        assert!((f.z1 - z).abs() < 0.1);
    }

    #[test]
    fn a_hill_rises_beside_the_path() {
        let shape = Shape::make(1, -140.0, 9000.0);
        let z = 220.0;
        let path = sample_height(spine_x(z), z, &shape);
        let hill = sample_height(spine_x(z) + 34.0, z + 12.0, &shape);
        assert!(hill > path + 3.5, "hill {hill} path {path}");
    }

    #[test]
    fn there_are_trails_to_stumble_back_onto() {
        // Walking straight in any direction from deep in the forest crosses a trail within a few hundred metres.
        let start = Vec2::new(spine_x(1000.0) + 120.0, 1000.0);
        for k in 0..8 {
            let a = k as f32 / 8.0 * std::f32::consts::TAU;
            let dir = Vec2::new(a.sin(), a.cos());
            let mut found = false;
            for s in 0..700 {
                let p = start + dir * s as f32;
                if trail_weight(p.x, p.y) > 0.5 || dist_to_spine(p.x, p.y) < 2.0 {
                    found = true;
                    break;
                }
            }
            assert!(found, "no trail heading {a}");
        }
    }

    #[test]
    fn valleys_hold_lakes_but_the_path_stays_dry() {
        let shape = Shape::make(1, -140.0, 9000.0);
        let mut wet = 0;
        let mut n = 0;
        for iz in 0..60 {
            for ix in 0..60 {
                let x = -1500.0 + ix as f32 * 50.0;
                let z = 200.0 + iz as f32 * 40.0;
                n += 1;
                if sample_height(x, z, &shape) < WATER_Y {
                    wet += 1;
                }
            }
        }
        let frac = wet as f32 / n as f32;
        assert!(frac > 0.03 && frac < 0.3, "water fraction {frac}");
        for i in 0..200 {
            let z = 10.0 + i as f32 * 10.0;
            assert!(sample_height(spine_x(z), z, &shape) > WATER_Y + 0.8, "path under water at {z}");
        }
    }

    #[test]
    fn nights_are_short() {
        let mut night = 0;
        let n = 1200;
        for i in 0..n {
            let t = CYCLE * (i as f32) / n as f32;
            if sun_dir(t).y < 0.0 {
                night += 1;
            }
        }
        let frac = night as f32 / n as f32;
        assert!(frac < 0.2, "night fraction {frac}");
        assert!(frac > 0.06, "night fraction {frac}");
        assert!(sun_dir(0.0).y > 0.2, "opening is still day-dusk");
    }
}
