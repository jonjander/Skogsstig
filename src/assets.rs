//! Downloads the CC0 assets: one binary with every model, texture layers as
//! WebP images, and footstep samples. See ASSETS.md for sources.

use crate::assets_gen::{BARK, GROUND, LEAF, MODEL_NAMES, SOUNDS};
use glam::Vec3;
use js_sys::{ArrayBuffer, Uint8Array};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{HtmlImageElement, Response};

const VERSION: &str = "r7";

pub struct Lod {
    pub nverts: u32,
    pub nidx: u32,
    pub voff: u32,
    pub ioff: u32,
}

pub struct Model {
    pub name: String,
    pub impostor: bool,
    pub lods: Vec<Lod>,
    pub min: Vec3,
    pub max: Vec3,
    /// Largest horizontal distance from the model's axis.
    pub reach: f32,
}

pub struct Loaded {
    pub models: Vec<Model>,
    pub data: Vec<u8>,
    pub ground: (Vec<HtmlImageElement>, Vec<HtmlImageElement>),
    pub bark: (Vec<HtmlImageElement>, Vec<HtmlImageElement>),
    pub leaf: (Vec<HtmlImageElement>, Vec<HtmlImageElement>),
    pub sounds: Vec<(String, ArrayBuffer)>,
}

fn url(rel: &str) -> String {
    format!("assets/{rel}?v={VERSION}")
}

async fn fetch_bytes(path: &str) -> Result<ArrayBuffer, JsValue> {
    let window = web_sys::window().ok_or_else(|| JsValue::from_str("window"))?;
    let resp: Response = JsFuture::from(window.fetch_with_str(&url(path))).await?.dyn_into()?;
    if !resp.ok() {
        return Err(JsValue::from_str(&format!("{path}: {}", resp.status())));
    }
    let buf = JsFuture::from(resp.array_buffer()?).await?;
    buf.dyn_into()
}

fn image(path: &str) -> Result<HtmlImageElement, JsValue> {
    let img = HtmlImageElement::new()?;
    img.set_cross_origin(Some("anonymous"));
    img.set_src(&url(path));
    Ok(img)
}

pub async fn load(progress: &dyn Fn(f32)) -> Result<Loaded, JsValue> {
    let mut imgs = Vec::new();
    for set in [&GROUND[..], &BARK[..], &LEAF[..]] {
        let mut c = Vec::new();
        let mut n = Vec::new();
        for (a, b) in set {
            c.push(image(a)?);
            n.push(image(b)?);
        }
        imgs.push((c, n));
    }
    let model_future = JsFuture::from(fetch_promise("models.bin")?);
    let total = (GROUND.len() + BARK.len() + LEAF.len()) * 2 + SOUNDS.len() + 6;
    let mut done = 0usize;
    let mut tick = |k: usize| {
        done += k;
        progress(done as f32 / total as f32);
    };
    for (c, n) in &imgs {
        for img in c.iter().chain(n.iter()) {
            JsFuture::from(img.decode()).await?;
            tick(1);
        }
    }
    let resp: Response = model_future.await?.dyn_into()?;
    let buf: ArrayBuffer = JsFuture::from(resp.array_buffer()?).await?.dyn_into()?;
    tick(6);
    let bytes = Uint8Array::new(&buf).to_vec();
    let (models, data) = parse_models(&bytes)?;
    let mut sounds = Vec::new();
    for s in SOUNDS {
        match fetch_bytes(s).await {
            Ok(b) => sounds.push((s.to_string(), b)),
            Err(e) => web_sys::console::warn_1(&e),
        }
        tick(1);
    }
    let mut it = imgs.into_iter();
    let ground = it.next().unwrap_or_default();
    let bark = it.next().unwrap_or_default();
    let leaf = it.next().unwrap_or_default();
    Ok(Loaded { models, data, ground, bark, leaf, sounds })
}

fn fetch_promise(path: &str) -> Result<js_sys::Promise, JsValue> {
    let window = web_sys::window().ok_or_else(|| JsValue::from_str("window"))?;
    Ok(window.fetch_with_str(&url(path)))
}

fn rd_u32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn rd_f32(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn parse_models(b: &[u8]) -> Result<(Vec<Model>, Vec<u8>), JsValue> {
    let bad = || JsValue::from_str("models.bin is damaged");
    if b.len() < 12 {
        return Err(bad());
    }
    let hl = rd_u32(b, 0) as usize;
    let h = &b[4..4 + hl];
    if &h[0..4] != b"SKG2" {
        return Err(bad());
    }
    let data = b[4 + hl..].to_vec();
    let n = rd_u32(h, 4) as usize;
    let mut o = 8;
    let mut models = Vec::with_capacity(n);
    for _ in 0..n {
        let l = h[o] as usize;
        let name = String::from_utf8_lossy(&h[o + 1..o + 1 + l]).to_string();
        o += 1 + l;
        let impostor = rd_f32(h, o + 8) > 0.5;
        o += 12;
        let nl = rd_u32(h, o) as usize;
        o += 4;
        let mut lods = Vec::with_capacity(nl);
        for _ in 0..nl {
            lods.push(Lod {
                nverts: rd_u32(h, o),
                nidx: rd_u32(h, o + 4),
                voff: rd_u32(h, o + 8),
                ioff: rd_u32(h, o + 12),
            });
            o += 16;
        }
        let mut min = Vec3::splat(f32::MAX);
        let mut max = Vec3::splat(f32::MIN);
        let mut reach: f32 = 0.0;
        if let Some(l0) = lods.first() {
            for v in 0..l0.nverts as usize {
                let p = l0.voff as usize + v * 24;
                let q = Vec3::new(rd_f32(&data, p), rd_f32(&data, p + 4), rd_f32(&data, p + 8));
                min = min.min(q);
                max = max.max(q);
                reach = reach.max((q.x * q.x + q.z * q.z).sqrt());
            }
        }
        models.push(Model { name, impostor, lods, min, max, reach });
    }
    for (i, m) in models.iter().enumerate() {
        if MODEL_NAMES.get(i) != Some(&m.name.as_str()) {
            return Err(JsValue::from_str("models.bin does not match the build"));
        }
    }
    Ok((models, data))
}
