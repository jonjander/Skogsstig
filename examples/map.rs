//! Writes a top-down map of the land to map.ppm: water, forest, path and trails.
use skogsstig::terrain::{self, Shape, WATER_Y};

fn main() {
    let shape = Shape::make(1, -140.0, 9000.0);
    let (w, h, px) = (750usize, 750usize, 4.0f32);
    let (x0, z0) = (-1500.0f32, -200.0f32);
    let mut out = format!("P6 {w} {h} 255\n").into_bytes();
    for j in (0..h).rev() {
        for i in 0..w {
            let x = x0 + i as f32 * px;
            let z = z0 + j as f32 * px;
            let y = terrain::sample_height(x, z, &shape);
            let m = terrain::forest_mask(x, z, &shape);
            let shade = ((y + 10.0) / 80.0).clamp(0.0, 1.0);
            let mut c = [0.3 + 0.5 * shade, 0.35 + 0.5 * shade - m * 0.25, 0.2 + 0.4 * shade];
            if y < WATER_Y {
                c = [0.1, 0.25, 0.5];
            }
            if terrain::trail_weight(x, z) > 0.4 {
                c = [0.9, 0.7, 0.3];
            }
            if terrain::on_path(x, z) {
                c = [1.0, 0.2, 0.1];
            }
            out.extend(c.iter().map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8));
        }
    }
    std::fs::write("map.ppm", out).unwrap();
    let k = terrain::knob_pos();
    println!("knob {} {}", k.x, k.y);
}
