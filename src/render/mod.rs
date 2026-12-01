//! WebGL2 renderer. Single-threaded, no shared memory, so GitHub Pages can host it.
//!
//! The ground never has holes: a continuous far terrain of tiles always covers
//! out to the fog wall, and the detailed chunks near the walker lie on top of it.
//! Trees go from full mesh to a light mesh to relit impostors with a dithered
//! crossfade, and beyond that the far terrain grows a canopy.

pub mod gl;
mod shaders;

use crate::assets::Loaded;
use crate::forest::{self, Fields, Inst, Kind, Palette, CHUNK, RES};
use crate::meshbuild::{self, MeshData};
use crate::quality::Quality;
use crate::terrain::{self, Shape, WATER_Y};
use glam::{Mat4, Vec2, Vec3, Vec4};
use gl::{Mesh, Prog};
use shaders::*;
use std::collections::HashMap;
use wasm_bindgen::JsValue;
use web_sys::{
    WebGl2RenderingContext as Gl, WebGlBuffer, WebGlFramebuffer, WebGlRenderbuffer, WebGlTexture,
    WebGlVertexArrayObject,
};

const NEAR_R: i32 = 6;
const COVER_R: i32 = 2;
const MID_R: i32 = 16;
const TILE: f32 = 400.0;
const TILE_R: i32 = 9;
const SHADOW: i32 = 1536;
const FOG_FAR: f32 = 3500.0;
const IMP_W: i32 = 128;
const IMP_H: i32 = 256;
const LOD_IMP: usize = 2;
const NEVER: [f32; 2] = [1.0e6, 1.0e6 + 1.0];

pub struct Sprite {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub size: f32,
    pub color: [f32; 4],
}

pub struct ShadowQuad {
    pub pts: [[f32; 3]; 4],
    pub strength: f32,
    pub human: f32,
}

pub struct Frame {
    pub vp: Mat4,
    pub proj: Mat4,
    pub cam: Vec3,
    pub fwd: Vec3,
    pub fov: f32,
    pub near: f32,
    pub far: f32,
    pub sun: Vec3,
    pub light_dir: Vec3,
    pub light_col: [f32; 3],
    pub glow: [f32; 3],
    pub sky_amb: [f32; 3],
    pub ground_amb: [f32; 3],
    pub fog: [f32; 3],
    pub top: [f32; 3],
    pub horizon: [f32; 3],
    pub night: f32,
    pub fog_density: f32,
    pub exposure: f32,
    pub time: f32,
    pub z0: f32,
    pub z1: f32,
    pub fire_pos: Vec3,
    pub fire: f32,
    pub head_a: Vec3,
    pub head_b: Vec3,
    pub head_dir: Vec3,
    pub head: f32,
    pub car: Option<Mat4>,
    pub show_people: bool,
    pub show_road: bool,
    pub extras: Vec<Inst>,
    pub sprites: Vec<Sprite>,
    pub shadows: Vec<ShadowQuad>,
    pub focus: Vec2,
    pub yaw: f32,
    pub tree_salt: i32,
    pub no_shadow: bool,
    pub ao: bool,
    pub stats: bool,
    pub quality: Quality,
}

struct GpuLod {
    vao: WebGlVertexArrayObject,
    count: i32,
    ioff: i32,
}

struct GpuModel {
    kind: Kind,
    lods: Vec<GpuLod>,
    imp: Option<usize>,
}

struct Chunk {
    cx: i32,
    cz: i32,
    salt: i32,
    z0: f32,
    z1: f32,
    mesh: Mesh,
    heights: Vec<f32>,
    insts: Vec<Inst>,
    cover: Option<Vec<Inst>>,
    min: Vec3,
    max: Vec3,
}

struct MidCell {
    salt: i32,
    trees: Vec<Inst>,
}

struct Tile {
    res: usize,
    mesh: Mesh,
    min: Vec3,
    max: Vec3,
}

#[derive(Default)]
struct Draw {
    model: usize,
    lod: usize,
    start: i32,
    bins: [i32; 4],
}

struct Targets {
    w: i32,
    h: i32,
    samples: i32,
    msaa: WebGlFramebuffer,
    _msaa_color: WebGlRenderbuffer,
    _msaa_depth: WebGlRenderbuffer,
    resolve: WebGlFramebuffer,
    color: WebGlTexture,
    depth: WebGlTexture,
    half: WebGlFramebuffer,
    ao: WebGlTexture,
}

pub struct Renderer {
    gl: Gl,
    sky: Prog,
    terrain: Prog,
    model: Prog,
    impostor: Prog,
    stat: Prog,
    water: Prog,
    point: Prog,
    blob: Prog,
    ao_prog: Prog,
    composite: Prog,
    models: Vec<GpuModel>,
    model_vbo: WebGlBuffer,
    model_ibo: WebGlBuffer,
    inst_vbo: WebGlBuffer,
    imp_vao: WebGlVertexArrayObject,
    imp_info: Vec<f32>,
    ground_c: WebGlTexture,
    ground_n: WebGlTexture,
    bark_c: WebGlTexture,
    bark_n: WebGlTexture,
    leaf_c: WebGlTexture,
    leaf_n: WebGlTexture,
    imp_c: WebGlTexture,
    imp_n: WebGlTexture,
    shadow_tex: WebGlTexture,
    shadow_fb: WebGlFramebuffer,
    csm: [Mat4; 3],
    shadow_on: bool,
    targets: Option<Targets>,
    pal: Palette,
    chunks: HashMap<(i32, i32), Chunk>,
    mid: HashMap<(i32, i32), MidCell>,
    tiles: HashMap<(i32, i32), Tile>,
    road: Mesh,
    cabin: Mesh,
    tower: Mesh,
    car: Mesh,
    people: Mesh,
    water_vao: WebGlVertexArrayObject,
    point_vao: WebGlVertexArrayObject,
    point_vbo: WebGlBuffer,
    blob_vao: WebGlVertexArrayObject,
    blob_vbo: WebGlBuffer,
    empty_vao: WebGlVertexArrayObject,
    inst_data: Vec<f32>,
    draws: Vec<Draw>,
    imp_draw: Draw,
    wood_layer: f32,
    q: Quality,
    splits: [f32; 3],
}

fn prog(gl: &Gl, name: &str, vs: &str, fs: &str, light: bool) -> Result<Prog, JsValue> {
    let v = format!("{HEAD}{vs}");
    let f = if light { format!("{HEAD}{NOISE}{LIGHT}{fs}") } else { format!("{HEAD}{NOISE}{fs}") };
    Prog::new(gl, name, &v, &f)
}

impl Renderer {
    pub fn new(gl: Gl, shape: &Shape, focus: Vec2, salt: i32, assets: &Loaded) -> Result<Self, JsValue> {
        gl.enable(Gl::DEPTH_TEST);
        let _ = gl.get_extension("EXT_texture_filter_anisotropic");
        let sky = prog(&gl, "sky", SKY_VS, SKY_FS, true)?;
        let terrain_p = prog(&gl, "terrain", TERRAIN_VS, TERRAIN_FS, true)?;
        let model = prog(&gl, "model", MODEL_VS, MODEL_FS, true)?;
        let impostor = prog(&gl, "impostor", IMPOSTOR_VS, IMPOSTOR_FS, true)?;
        let stat = prog(&gl, "static", STATIC_VS, STATIC_FS, true)?;
        let water = prog(&gl, "water", WATER_VS, WATER_FS, true)?;
        let point = prog(&gl, "point", POINT_VS, POINT_FS, false)?;
        let blob = prog(&gl, "blob", BLOB_VS, BLOB_FS, false)?;
        let ao_prog = prog(&gl, "ao", FULL_VS, AO_FS, false)?;
        let composite = prog(&gl, "composite", FULL_VS, COMPOSITE_FS, false)?;

        let ground_c = gl::image_array(&gl, &assets.ground.0, true, 8.0)?;
        let ground_n = gl::image_array(&gl, &assets.ground.1, false, 8.0)?;
        let bark_c = gl::image_array(&gl, &assets.bark.0, true, 4.0)?;
        let bark_n = gl::image_array(&gl, &assets.bark.1, false, 4.0)?;
        let leaf_c = gl::image_array(&gl, &assets.leaf.0, true, 4.0)?;
        let leaf_n = gl::image_array(&gl, &assets.leaf.1, false, 4.0)?;
        let wood_layer = crate::assets_gen::BARK
            .iter()
            .position(|(c, _)| c.contains("dead_tree_trunk_02"))
            .unwrap_or(0) as f32;

        let model_vbo = gl.create_buffer().ok_or_else(|| JsValue::from_str("vbo"))?;
        let model_ibo = gl.create_buffer().ok_or_else(|| JsValue::from_str("ibo"))?;
        let inst_vbo = gl.create_buffer().ok_or_else(|| JsValue::from_str("inst"))?;
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&model_vbo));
        gl.buffer_data_with_u8_array(Gl::ARRAY_BUFFER, &assets.data, Gl::STATIC_DRAW);
        let mut models = Vec::new();
        let mut imp_info = Vec::new();
        let mut imp_count = 0;
        for m in &assets.models {
            let mut lods = Vec::new();
            for l in &m.lods {
                let vao = gl.create_vertex_array().ok_or_else(|| JsValue::from_str("vao"))?;
                gl.bind_vertex_array(Some(&vao));
                gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&model_vbo));
                let o = l.voff as i32;
                gl.enable_vertex_attrib_array(0);
                gl.vertex_attrib_pointer_with_i32(0, 3, Gl::FLOAT, false, 24, o);
                gl.enable_vertex_attrib_array(1);
                gl.vertex_attrib_pointer_with_i32(1, 4, Gl::BYTE, true, 24, o + 12);
                gl.enable_vertex_attrib_array(3);
                gl.vertex_attrib_pointer_with_i32(3, 2, Gl::HALF_FLOAT, false, 24, o + 16);
                gl.enable_vertex_attrib_array(6);
                gl.vertex_attrib_pointer_with_i32(6, 4, Gl::UNSIGNED_BYTE, false, 24, o + 20);
                gl.bind_buffer(Gl::ELEMENT_ARRAY_BUFFER, Some(&model_ibo));
                gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&inst_vbo));
                gl.enable_vertex_attrib_array(4);
                gl.enable_vertex_attrib_array(5);
                gl.vertex_attrib_divisor(4, 1);
                gl.vertex_attrib_divisor(5, 1);
                gl.vertex_attrib_pointer_with_i32(4, 4, Gl::FLOAT, false, 32, 0);
                gl.vertex_attrib_pointer_with_i32(5, 4, Gl::FLOAT, false, 32, 16);
                gl.bind_vertex_array(None);
                lods.push(GpuLod { vao, count: l.nidx as i32, ioff: l.ioff as i32 });
            }
            let imp = if m.impostor {
                imp_info.extend_from_slice(&[m.reach * 1.03, m.min.y, m.max.y + 0.2, 0.0]);
                imp_count += 1;
                Some(imp_count - 1)
            } else {
                None
            };
            models.push(GpuModel { kind: forest::kind_of(&m.name), lods, imp });
        }
        gl.bind_buffer(Gl::ELEMENT_ARRAY_BUFFER, Some(&model_ibo));
        gl.buffer_data_with_u8_array(Gl::ELEMENT_ARRAY_BUFFER, &assets.data, Gl::STATIC_DRAW);
        gl.bind_buffer(Gl::ELEMENT_ARRAY_BUFFER, None);

        let imp_vao = gl.create_vertex_array().ok_or_else(|| JsValue::from_str("vao"))?;
        {
            let vbo = gl.create_buffer().ok_or_else(|| JsValue::from_str("vbo"))?;
            let ibo = gl.create_buffer().ok_or_else(|| JsValue::from_str("ibo"))?;
            gl.bind_vertex_array(Some(&imp_vao));
            gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&vbo));
            let q: [f32; 12] = [-1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, -1.0, 1.0, 0.0];
            gl.buffer_data_with_u8_array(Gl::ARRAY_BUFFER, gl::f32_bytes(&q), Gl::STATIC_DRAW);
            gl::attrib(&gl, 0, 3, 12, 0);
            gl.bind_buffer(Gl::ELEMENT_ARRAY_BUFFER, Some(&ibo));
            let idx: [u32; 6] = [0, 1, 2, 0, 2, 3];
            gl.buffer_data_with_u8_array(Gl::ELEMENT_ARRAY_BUFFER, gl::u32_bytes(&idx), Gl::STATIC_DRAW);
            gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&inst_vbo));
            gl.enable_vertex_attrib_array(4);
            gl.enable_vertex_attrib_array(5);
            gl.vertex_attrib_divisor(4, 1);
            gl.vertex_attrib_divisor(5, 1);
            gl.vertex_attrib_pointer_with_i32(4, 4, Gl::FLOAT, false, 32, 0);
            gl.vertex_attrib_pointer_with_i32(5, 4, Gl::FLOAT, false, 32, 16);
            gl.bind_vertex_array(None);
        }

        let imp_c = gl::empty_array(&gl, IMP_W * 8, IMP_H, imp_count.max(1) as i32, Gl::RGBA8, true)?;
        let imp_n = gl::empty_array(&gl, IMP_W * 8, IMP_H, imp_count.max(1) as i32, Gl::RGBA8, true)?;

        let shadow_tex = gl.create_texture().ok_or_else(|| JsValue::from_str("shadow"))?;
        gl.bind_texture(Gl::TEXTURE_2D_ARRAY, Some(&shadow_tex));
        gl.tex_storage_3d(Gl::TEXTURE_2D_ARRAY, 1, Gl::DEPTH_COMPONENT24, SHADOW, SHADOW, 3);
        gl::tex_params(&gl, Gl::TEXTURE_2D_ARRAY, Gl::LINEAR, Gl::LINEAR, Gl::CLAMP_TO_EDGE);
        gl.tex_parameteri(Gl::TEXTURE_2D_ARRAY, Gl::TEXTURE_COMPARE_MODE, Gl::COMPARE_REF_TO_TEXTURE as i32);
        gl.tex_parameteri(Gl::TEXTURE_2D_ARRAY, Gl::TEXTURE_COMPARE_FUNC, Gl::LEQUAL as i32);
        let shadow_fb = gl::fbo(&gl)?;
        gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(&shadow_fb));
        gl.framebuffer_texture_layer(Gl::FRAMEBUFFER, Gl::DEPTH_ATTACHMENT, Some(&shadow_tex), 0, 0);
        gl::draw_buffers(&gl, &[Gl::NONE]);
        gl.read_buffer(Gl::NONE);
        let shadow_ok = gl.check_framebuffer_status(Gl::FRAMEBUFFER) == Gl::FRAMEBUFFER_COMPLETE;
        gl.bind_framebuffer(Gl::FRAMEBUFFER, None);

        let up = |m: &MeshData| gl::mesh10(&gl, &m.verts, &m.idx);
        let road = up(&meshbuild::road_props(shape))?;
        let cabin = up(&meshbuild::cabin(shape))?;
        let tower = up(&meshbuild::tower(shape))?;
        let car = up(&meshbuild::car())?;
        let people = up(&meshbuild::people(shape))?;

        let water_vao = gl.create_vertex_array().ok_or_else(|| JsValue::from_str("vao"))?;
        {
            let vbo = gl.create_buffer().ok_or_else(|| JsValue::from_str("vbo"))?;
            gl.bind_vertex_array(Some(&water_vao));
            gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&vbo));
            let s = FOG_FAR;
            let q: [f32; 18] = [-s, 0.0, -s, s, 0.0, -s, s, 0.0, s, -s, 0.0, -s, s, 0.0, s, -s, 0.0, s];
            gl.buffer_data_with_u8_array(Gl::ARRAY_BUFFER, gl::f32_bytes(&q), Gl::STATIC_DRAW);
            gl::attrib(&gl, 0, 3, 12, 0);
            gl.bind_vertex_array(None);
        }
        let point_vao = gl.create_vertex_array().ok_or_else(|| JsValue::from_str("vao"))?;
        let point_vbo = gl.create_buffer().ok_or_else(|| JsValue::from_str("vbo"))?;
        gl.bind_vertex_array(Some(&point_vao));
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&point_vbo));
        gl::attrib(&gl, 0, 3, 32, 0);
        gl::attrib(&gl, 1, 1, 32, 12);
        gl::attrib(&gl, 2, 4, 32, 16);
        let blob_vao = gl.create_vertex_array().ok_or_else(|| JsValue::from_str("vao"))?;
        let blob_vbo = gl.create_buffer().ok_or_else(|| JsValue::from_str("vbo"))?;
        gl.bind_vertex_array(Some(&blob_vao));
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&blob_vbo));
        gl::attrib(&gl, 0, 3, 20, 0);
        gl::attrib(&gl, 1, 2, 20, 12);
        gl.bind_vertex_array(None);
        let empty_vao = gl.create_vertex_array().ok_or_else(|| JsValue::from_str("vao"))?;

        let mut r = Self {
            gl,
            sky,
            terrain: terrain_p,
            model,
            impostor,
            stat,
            water,
            point,
            blob,
            ao_prog,
            composite,
            models,
            model_vbo,
            model_ibo,
            inst_vbo,
            imp_vao,
            imp_info,
            ground_c,
            ground_n,
            bark_c,
            bark_n,
            leaf_c,
            leaf_n,
            imp_c,
            imp_n,
            shadow_tex,
            shadow_fb,
            csm: [Mat4::IDENTITY; 3],
            shadow_on: shadow_ok,
            targets: None,
            pal: Palette::new(),
            chunks: HashMap::new(),
            mid: HashMap::new(),
            tiles: HashMap::new(),
            road,
            cabin,
            tower,
            car,
            people,
            water_vao,
            point_vao,
            point_vbo,
            blob_vao,
            blob_vbo,
            empty_vao,
            inst_data: Vec::new(),
            draws: Vec::new(),
            imp_draw: Draw::default(),
            wood_layer,
            q: crate::quality::LEVELS[crate::quality::TOP],
            splits: crate::quality::LEVELS[crate::quality::TOP].splits(),
        };
        r.bake_impostors(assets)?;
        let cam = Vec3::new(focus.x, terrain::sample_height(focus.x, focus.y, shape), focus.y);
        r.sync(shape, focus, 0.0, cam, salt, true)?;
        let _ = (&r.model_vbo, &r.model_ibo);
        Ok(r)
    }

    pub fn render(&mut self, shape: &Shape, f: &Frame, w: i32, h: i32) -> Result<(), JsValue> {
        self.q = f.quality;
        self.splits = self.q.splits();
        // Dynamic resolution: the scene renders smaller and the composite pass scales it up.
        let sw = ((w as f32 * self.q.scale).round() as i32).max(2);
        let sh = ((h as f32 * self.q.scale).round() as i32).max(2);
        self.sync(shape, f.focus, f.yaw, f.cam, f.tree_salt, false)?;
        self.ensure_targets(sw, sh)?;
        self.gather(f);
        self.upload_instances();
        if f.stats {
            self.log_stats();
        }
        let shadows = self.shadow_on && !f.no_shadow && self.q.cascades > 0 && f.light_dir.y > 0.04;
        if shadows {
            self.draw_shadow_maps(f, w as f32 / h.max(1) as f32);
        }
        let gl = self.gl.clone();
        let t = self.targets.as_ref().ok_or_else(|| JsValue::from_str("targets"))?;
        gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(&t.msaa));
        gl.viewport(0, 0, sw, sh);
        gl.depth_mask(true);
        gl.color_mask(true, true, true, true);
        gl.clear_color(0.0, 0.0, 0.0, 1.0);
        gl.clear(Gl::COLOR_BUFFER_BIT | Gl::DEPTH_BUFFER_BIT);
        gl.disable(Gl::BLEND);
        gl.enable(Gl::DEPTH_TEST);
        gl.depth_func(Gl::LEQUAL);

        // Sky.
        gl.depth_mask(false);
        gl.use_program(Some(&self.sky.p));
        self.light_uniforms(&self.sky, f, shadows);
        self.sky.m4(&gl, "u_invVP", &f.vp.inverse());
        gl.bind_vertex_array(Some(&self.empty_vao));
        gl.draw_arrays(Gl::TRIANGLES, 0, 3);
        gl.depth_mask(true);

        // Ground: near chunks, then the far tiles pushed behind them.
        let frustum = Frustum::new(&f.vp);
        gl.use_program(Some(&self.terrain.p));
        self.light_uniforms(&self.terrain, f, shadows);
        self.terrain.m4(&gl, "u_vp", &f.vp);
        self.terrain.f1(&gl, "u_z0", f.z0);
        self.terrain.f1(&gl, "u_z1", f.z1);
        self.terrain.f1(&gl, "u_nearR", NEAR_R as f32 * CHUNK);
        self.terrain.tex(&gl, "u_gc", Gl::TEXTURE_2D_ARRAY, &self.ground_c);
        self.terrain.tex(&gl, "u_gn", Gl::TEXTURE_2D_ARRAY, &self.ground_n);
        self.terrain.f1(&gl, "u_far", 0.0);
        for c in self.chunks.values() {
            if frustum.aabb(c.min, c.max) {
                c.mesh.draw(&gl);
            }
        }
        self.terrain.f1(&gl, "u_far", 1.0);
        gl.enable(Gl::POLYGON_OFFSET_FILL);
        gl.polygon_offset(1.0, 2.0);
        for t in self.tiles.values() {
            if frustum.aabb(t.min - Vec3::Y * 4.0, t.max + Vec3::Y * 16.0) {
                t.mesh.draw(&gl);
            }
        }
        gl.disable(Gl::POLYGON_OFFSET_FILL);

        // Built things.
        gl.use_program(Some(&self.stat.p));
        self.light_uniforms(&self.stat, f, shadows);
        self.stat.m4(&gl, "u_vp", &f.vp);
        self.stat.tex(&gl, "u_bc", Gl::TEXTURE_2D_ARRAY, &self.bark_c);
        self.stat.tex(&gl, "u_gc", Gl::TEXTURE_2D_ARRAY, &self.ground_c);
        self.stat.f1(&gl, "u_woodLayer", self.wood_layer);
        self.stat.m4(&gl, "u_model", &Mat4::IDENTITY);
        if f.show_road {
            self.road.draw(&gl);
        }
        self.cabin.draw(&gl);
        self.tower.draw(&gl);
        if f.show_people {
            self.people.draw(&gl);
        }
        if let Some(m) = &f.car {
            self.stat.m4(&gl, "u_model", m);
            self.car.draw(&gl);
        }

        // Plants, rocks, logs, then impostors.
        gl.enable(Gl::SAMPLE_ALPHA_TO_COVERAGE);
        gl.use_program(Some(&self.model.p));
        self.light_uniforms(&self.model, f, shadows);
        self.model_textures();
        self.model.m4(&gl, "u_vp", &f.vp);
        self.model.f1(&gl, "u_mode", 0.0);
        self.model.f1(&gl, "u_windAmp", 1.0);
        for d in &self.draws {
            let band = band_for(self.models[d.model].kind, d.lod, self.models[d.model].lods.len(), self.q.lod);
            self.model.f4(&gl, "u_band", band);
            self.draw_batch(d, d.bins[3]);
        }
        if self.imp_draw.bins[3] > 0 {
            gl.use_program(Some(&self.impostor.p));
            self.light_uniforms(&self.impostor, f, shadows);
            self.impostor.m4(&gl, "u_vp", &f.vp);
            self.impostor.f4v(&gl, "u_imp", &self.imp_info);
            self.impostor.tex(&gl, "u_ic", Gl::TEXTURE_2D_ARRAY, &self.imp_c);
            self.impostor.tex(&gl, "u_in", Gl::TEXTURE_2D_ARRAY, &self.imp_n);
            self.impostor.f4(&gl, "u_band", band_for(Kind::Tree, LOD_IMP, 2, self.q.lod));
            gl.bind_vertex_array(Some(&self.imp_vao));
            self.point_instances(self.imp_draw.start);
            gl.draw_elements_instanced_with_i32(Gl::TRIANGLES, 6, Gl::UNSIGNED_INT, 0, self.imp_draw.bins[3]);
        }
        gl.disable(Gl::SAMPLE_ALPHA_TO_COVERAGE);

        // Water.
        gl.enable(Gl::BLEND);
        gl.blend_func(Gl::SRC_ALPHA, Gl::ONE_MINUS_SRC_ALPHA);
        gl.depth_mask(false);
        gl.use_program(Some(&self.water.p));
        self.light_uniforms(&self.water, f, shadows);
        self.water.m4(&gl, "u_vp", &f.vp);
        self.water.f1(&gl, "u_level", WATER_Y);
        gl.bind_vertex_array(Some(&self.water_vao));
        gl.draw_arrays(Gl::TRIANGLES, 0, 6);
        gl.depth_mask(true);
        gl.disable(Gl::BLEND);
        self.draw_sprites(f);
        self.draw_blobs(f);

        self.post(f, sw, sh, w, h);
        Ok(())
    }

    fn model_textures(&self) {
        let gl = &self.gl;
        self.model.tex(gl, "u_bc", Gl::TEXTURE_2D_ARRAY, &self.bark_c);
        self.model.tex(gl, "u_bn", Gl::TEXTURE_2D_ARRAY, &self.bark_n);
        self.model.tex(gl, "u_lc", Gl::TEXTURE_2D_ARRAY, &self.leaf_c);
        self.model.tex(gl, "u_ln", Gl::TEXTURE_2D_ARRAY, &self.leaf_n);
        self.model.tex(gl, "u_gc", Gl::TEXTURE_2D_ARRAY, &self.ground_c);
    }

    fn light_uniforms(&self, p: &Prog, f: &Frame, shadows: bool) {
        let gl = &self.gl;
        p.f3(gl, "u_cam", f.cam);
        p.f3(gl, "u_viewFwd", f.fwd);
        p.f3(gl, "u_lightDir", f.light_dir);
        p.f3a(gl, "u_lightCol", f.light_col);
        p.f3(gl, "u_sunDir", f.sun);
        p.f3a(gl, "u_skyAmb", f.sky_amb);
        p.f3a(gl, "u_groundAmb", f.ground_amb);
        p.f3a(gl, "u_fogCol", f.fog);
        p.f3a(gl, "u_glowCol", f.glow);
        p.f3a(gl, "u_top", f.top);
        p.f3a(gl, "u_horizon", f.horizon);
        p.f1(gl, "u_fogDensity", f.fog_density);
        p.f1(gl, "u_fogFar", FOG_FAR);
        p.f1(gl, "u_time", f.time);
        p.f1(gl, "u_night", f.night);
        p.f1(gl, "u_exposure", f.exposure);
        p.m4v(gl, "u_csm", &self.csm);
        let s = self.splits;
        p.f4(gl, "u_split", [s[0], s[1], s[2], if shadows { 1.0 } else { 0.0 }]);
        p.tex(gl, "u_shadow", Gl::TEXTURE_2D_ARRAY, &self.shadow_tex);
        p.f3(gl, "u_firePos", f.fire_pos);
        p.f1(gl, "u_fire", f.fire);
        p.f3(gl, "u_headA", f.head_a);
        p.f3(gl, "u_headB", f.head_b);
        p.f3(gl, "u_headDir", f.head_dir);
        p.f1(gl, "u_head", f.head);
    }

    fn point_instances(&self, start: i32) {
        let gl = &self.gl;
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&self.inst_vbo));
        let o = start * 32;
        gl.vertex_attrib_pointer_with_i32(4, 4, Gl::FLOAT, false, 32, o);
        gl.vertex_attrib_pointer_with_i32(5, 4, Gl::FLOAT, false, 32, o + 16);
    }

    fn draw_batch(&self, d: &Draw, count: i32) {
        if count <= 0 {
            return;
        }
        let gl = &self.gl;
        let lod = &self.models[d.model].lods[d.lod];
        gl.bind_vertex_array(Some(&lod.vao));
        self.point_instances(d.start);
        gl.draw_elements_instanced_with_i32(Gl::TRIANGLES, lod.count, Gl::UNSIGNED_SHORT, lod.ioff, count);
    }

    /// Sort every visible instance into (model, lod) batches, with four distance
    /// bins each so shadow cascades can draw a prefix of the same data.
    fn gather(&mut self, f: &Frame) {
        let nm = self.models.len();
        let mut lists: Vec<[[Vec<f32>; 4]; 3]> = (0..nm).map(|_| Default::default()).collect();
        let mut imp: [Vec<f32>; 4] = Default::default();
        let frustum = Frustum::new(&f.vp);
        let cam = f.cam;
        let models = &self.models;
        let splits = self.splits;
        let lod_scale = self.q.lod;
        let plants = self.q.plants;
        let push = |i: &Inst, lists: &mut Vec<[[Vec<f32>; 4]; 3]>, imp: &mut [Vec<f32>; 4]| {
            let gm = &models[i.model as usize];
            if plants < 1.0 && matches!(gm.kind, Kind::Grass | Kind::Bilberry | Kind::Fern | Kind::Litter) && (i.seed * 7.31 + 0.13).fract() > plants {
                return;
            }
            let d = Vec2::new(i.x - cam.x, i.z - cam.z).length();
            let bin = if d < splits[0] + 6.0 {
                0
            } else if d < splits[1] + 10.0 {
                1
            } else if d < splits[2] + 14.0 {
                2
            } else {
                3
            };
            let nl = gm.lods.len();
            for lod in 0..3 {
                let b = band_for(gm.kind, lod, nl, lod_scale);
                if lod < nl && d >= b[0] && d < b[3] {
                    i.pack(&mut lists[i.model as usize][lod][bin]);
                }
                if lod == LOD_IMP {
                    if let Some(layer) = gm.imp {
                        if d >= b[0] && d < b[3] {
                            let v = &mut imp[bin];
                            v.extend_from_slice(&[i.x, i.y, i.z, i.scale, i.yaw, layer as f32, 0.0, i.seed]);
                        }
                    }
                }
            }
        };
        for c in self.chunks.values() {
            let centre = Vec2::new((c.cx as f32 + 0.5) * CHUNK, (c.cz as f32 + 0.5) * CHUNK);
            let cd = centre.distance(Vec2::new(cam.x, cam.z));
            if cd > 95.0 && !frustum.aabb(c.min - Vec3::new(6.0, 2.0, 6.0), c.max + Vec3::new(6.0, 28.0, 6.0)) {
                continue;
            }
            for i in &c.insts {
                push(i, &mut lists, &mut imp);
            }
            if let Some(cv) = &c.cover {
                if cd < 90.0 {
                    for i in cv {
                        push(i, &mut lists, &mut imp);
                    }
                }
            }
        }
        for ((cx, cz), m) in &self.mid {
            let min = Vec3::new(*cx as f32 * CHUNK, -10.0, *cz as f32 * CHUNK);
            let max = min + Vec3::new(CHUNK, 90.0, CHUNK);
            if !frustum.aabb(min, max) {
                continue;
            }
            for i in &m.trees {
                push(i, &mut lists, &mut imp);
            }
        }
        for i in &f.extras {
            push(i, &mut lists, &mut imp);
        }
        self.inst_data.clear();
        self.draws.clear();
        for (m, per_lod) in lists.iter().enumerate() {
            for (lod, bins) in per_lod.iter().enumerate() {
                if bins.iter().all(|b| b.is_empty()) {
                    continue;
                }
                let start = (self.inst_data.len() / 8) as i32;
                let mut acc = [0i32; 4];
                let mut n = 0;
                for (k, b) in bins.iter().enumerate() {
                    self.inst_data.extend_from_slice(b);
                    n += (b.len() / 8) as i32;
                    acc[k] = n;
                }
                self.draws.push(Draw { model: m, lod, start, bins: acc });
            }
        }
        let start = (self.inst_data.len() / 8) as i32;
        let mut acc = [0i32; 4];
        let mut n = 0;
        for (k, b) in imp.iter().enumerate() {
            self.inst_data.extend_from_slice(b);
            n += (b.len() / 8) as i32;
            acc[k] = n;
        }
        self.imp_draw = Draw { model: 0, lod: LOD_IMP, start, bins: acc };
    }

    fn log_stats(&self) {
        let mut by_kind: HashMap<String, (i64, i64)> = HashMap::new();
        for d in &self.draws {
            let gm = &self.models[d.model];
            let tris = (gm.lods[d.lod].count / 3) as i64 * d.bins[3] as i64;
            let e = by_kind.entry(format!("{:?}{}", gm.kind, d.lod)).or_default();
            e.0 += d.bins[3] as i64;
            e.1 += tris;
        }
        let mut v: Vec<_> = by_kind.into_iter().collect();
        v.sort_by_key(|x| -x.1 .1);
        let total: i64 = v.iter().map(|x| x.1 .1).sum();
        let txt = v.iter().map(|(k, (n, t))| format!("{k}:{n}/{}k", t / 1000)).collect::<Vec<_>>().join(" ");
        web_sys::console::log_1(&JsValue::from_str(&format!(
            "skogsstig stats: {}k tris, imp {} | {txt} | chunks {} mid {} tiles {}",
            total / 1000,
            self.imp_draw.bins[3],
            self.chunks.len(),
            self.mid.len(),
            self.tiles.len()
        )));
    }

    fn upload_instances(&self) {
        let gl = &self.gl;
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&self.inst_vbo));
        gl.buffer_data_with_u8_array(Gl::ARRAY_BUFFER, gl::f32_bytes(&self.inst_data), Gl::DYNAMIC_DRAW);
    }

    fn draw_shadow_maps(&mut self, f: &Frame, aspect: f32) {
        let gl = self.gl.clone();
        let far = self.splits;
        let n = self.q.cascades.min(3);
        let tan = (f.fov * 0.5).tan();
        for c in 0..n {
            self.csm[c] = cascade_matrix(f.cam, f.fwd, f.light_dir, 0.1, far[c], tan, aspect);
        }
        gl.active_texture(Gl::TEXTURE0 + 7);
        gl.bind_texture(Gl::TEXTURE_2D_ARRAY, None);
        gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(&self.shadow_fb));
        gl.viewport(0, 0, SHADOW, SHADOW);
        gl.disable(Gl::BLEND);
        gl.enable(Gl::DEPTH_TEST);
        gl.depth_func(Gl::LEQUAL);
        gl.depth_mask(true);
        gl.color_mask(false, false, false, false);
        gl.enable(Gl::POLYGON_OFFSET_FILL);
        gl.polygon_offset(1.5, 3.0);
        for c in 0..n {
            gl.framebuffer_texture_layer(Gl::FRAMEBUFFER, Gl::DEPTH_ATTACHMENT, Some(&self.shadow_tex), 0, c as i32);
            gl.clear(Gl::DEPTH_BUFFER_BIT);
            let m = self.csm[c];
            gl.use_program(Some(&self.terrain.p));
            self.terrain.m4(&gl, "u_vp", &m);
            self.terrain.f1(&gl, "u_far", 0.0);
            let reach = far[c] + 30.0;
            for ch in self.chunks.values() {
                let centre = Vec2::new((ch.cx as f32 + 0.5) * CHUNK, (ch.cz as f32 + 0.5) * CHUNK);
                if centre.distance(f.focus) < reach + CHUNK {
                    ch.mesh.draw(&gl);
                }
            }
            gl.use_program(Some(&self.model.p));
            self.model.m4(&gl, "u_vp", &m);
            self.model.f1(&gl, "u_mode", 1.0);
            self.model.f3(&gl, "u_cam", f.cam);
            self.model.f1(&gl, "u_time", f.time);
            self.model.f1(&gl, "u_windAmp", 1.0);
            self.model.tex(&gl, "u_lc", Gl::TEXTURE_2D_ARRAY, &self.leaf_c);
            for d in &self.draws {
                let k = self.models[d.model].kind;
                if c == 2 && matches!(k, Kind::Grass | Kind::Bilberry | Kind::Fern | Kind::Litter) {
                    continue;
                }
                if matches!(k, Kind::Grass) {
                    continue;
                }
                self.draw_batch(d, d.bins[c]);
            }
        }
        gl.disable(Gl::POLYGON_OFFSET_FILL);
        gl.color_mask(true, true, true, true);
        gl.bind_framebuffer(Gl::FRAMEBUFFER, None);
    }

    fn draw_sprites(&self, f: &Frame) {
        if f.sprites.is_empty() {
            return;
        }
        let gl = &self.gl;
        let mut data = Vec::with_capacity(f.sprites.len() * 8);
        for s in &f.sprites {
            data.extend_from_slice(&[s.x, s.y, s.z, s.size, s.color[0], s.color[1], s.color[2], s.color[3]]);
        }
        gl.use_program(Some(&self.point.p));
        self.point.m4(gl, "u_vp", &f.vp);
        gl.bind_vertex_array(Some(&self.point_vao));
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&self.point_vbo));
        gl.buffer_data_with_u8_array(Gl::ARRAY_BUFFER, gl::f32_bytes(&data), Gl::DYNAMIC_DRAW);
        gl.enable(Gl::BLEND);
        gl.blend_func(Gl::SRC_ALPHA, Gl::ONE);
        gl.depth_mask(false);
        gl.draw_arrays(Gl::POINTS, 0, f.sprites.len() as i32);
        gl.depth_mask(true);
        gl.disable(Gl::BLEND);
    }

    fn draw_blobs(&self, f: &Frame) {
        if f.shadows.is_empty() {
            return;
        }
        let gl = &self.gl;
        gl.use_program(Some(&self.blob.p));
        self.blob.m4(gl, "u_vp", &f.vp);
        gl.enable(Gl::BLEND);
        gl.blend_func(Gl::ZERO, Gl::SRC_COLOR);
        gl.depth_mask(false);
        gl.enable(Gl::POLYGON_OFFSET_FILL);
        gl.polygon_offset(-2.0, -2.0);
        gl.bind_vertex_array(Some(&self.blob_vao));
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&self.blob_vbo));
        let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        for s in &f.shadows {
            let mut data = Vec::with_capacity(30);
            for k in [0usize, 1, 2, 0, 2, 3] {
                data.extend_from_slice(&s.pts[k]);
                data.extend_from_slice(&uvs[k]);
            }
            gl.buffer_data_with_u8_array(Gl::ARRAY_BUFFER, gl::f32_bytes(&data), Gl::DYNAMIC_DRAW);
            self.blob.f1(gl, "u_strength", s.strength);
            self.blob.f1(gl, "u_human", s.human);
            gl.draw_arrays(Gl::TRIANGLES, 0, 6);
        }
        gl.disable(Gl::POLYGON_OFFSET_FILL);
        gl.depth_mask(true);
        gl.disable(Gl::BLEND);
    }

    fn post(&self, f: &Frame, w: i32, h: i32, out_w: i32, out_h: i32) {
        let gl = &self.gl;
        let Some(t) = self.targets.as_ref() else { return };
        gl.bind_framebuffer(Gl::READ_FRAMEBUFFER, Some(&t.msaa));
        gl.bind_framebuffer(Gl::DRAW_FRAMEBUFFER, Some(&t.resolve));
        gl.blit_framebuffer(0, 0, w, h, 0, 0, w, h, Gl::COLOR_BUFFER_BIT, Gl::NEAREST);
        gl.blit_framebuffer(0, 0, w, h, 0, 0, w, h, Gl::DEPTH_BUFFER_BIT, Gl::NEAREST);
        gl.bind_framebuffer(Gl::READ_FRAMEBUFFER, None);
        gl.bind_framebuffer(Gl::DRAW_FRAMEBUFFER, None);
        gl.disable(Gl::DEPTH_TEST);
        gl.depth_mask(false);
        gl.disable(Gl::BLEND);
        gl.bind_vertex_array(Some(&self.empty_vao));

        let hw = (w / 2).max(1);
        let hh = (h / 2).max(1);
        gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(&t.half));
        gl.viewport(0, 0, hw, hh);
        gl.use_program(Some(&self.ao_prog.p));
        self.ao_prog.tex(gl, "u_depth", Gl::TEXTURE_2D, &t.depth);
        self.ao_prog.f2(gl, "u_texel", 1.0 / w as f32, 1.0 / h as f32);
        self.ao_prog.f2(gl, "u_nf", f.near, f.far);
        let p = f.proj.to_cols_array();
        self.ao_prog.f2(gl, "u_proj", p[0], p[5]);
        let sun_clip = f.vp * Vec4::new(f.cam.x + f.sun.x * 1000.0, f.cam.y + f.sun.y * 1000.0, f.cam.z + f.sun.z * 1000.0, 1.0);
        let mut rays = 0.0;
        let mut sun_uv = Vec2::new(0.5, 0.5);
        if sun_clip.w > 0.0 && f.sun.y > -0.02 {
            let ndc = Vec2::new(sun_clip.x, sun_clip.y) / sun_clip.w;
            sun_uv = ndc * 0.5 + Vec2::splat(0.5);
            let off = (ndc.abs().max_element() - 1.0).max(0.0);
            rays = (1.0 - off * 1.2).clamp(0.0, 1.0) * (1.0 - f.night) * terrain::smoothstep(-0.02, 0.12, f.sun.y) * 0.9;
            rays *= terrain::smoothstep(0.85, 0.2, f.sun.y);
        }
        self.ao_prog.f3(gl, "u_sunScreen", Vec3::new(sun_uv.x, sun_uv.y, 0.0));
        self.ao_prog.f1(gl, "u_rays", rays);
        self.ao_prog.f1(gl, "u_aoOn", if f.ao && self.q.ao { 1.0 } else { 0.0 });
        gl.draw_arrays(Gl::TRIANGLES, 0, 3);

        gl.bind_framebuffer(Gl::FRAMEBUFFER, None);
        gl.viewport(0, 0, out_w, out_h);
        gl.use_program(Some(&self.composite.p));
        self.composite.tex(gl, "u_color", Gl::TEXTURE_2D, &t.color);
        self.composite.tex(gl, "u_ao", Gl::TEXTURE_2D, &t.ao);
        let g = f.glow;
        let ray_col = Vec3::new(g[0], g[1], g[2]).powf(1.0 / 2.2) * 0.55;
        self.composite.f3(gl, "u_rayCol", ray_col);
        self.composite.f1(gl, "u_time", f.time);
        gl.draw_arrays(Gl::TRIANGLES, 0, 3);
        gl.enable(Gl::DEPTH_TEST);
        gl.depth_mask(true);
    }

    fn ensure_targets(&mut self, w: i32, h: i32) -> Result<(), JsValue> {
        if let Some(t) = &self.targets {
            if t.w == w && t.h == h {
                return Ok(());
            }
        }
        let gl = &self.gl;
        if let Some(t) = self.targets.take() {
            gl.delete_framebuffer(Some(&t.msaa));
            gl.delete_framebuffer(Some(&t.resolve));
            gl.delete_framebuffer(Some(&t.half));
            gl.delete_renderbuffer(Some(&t._msaa_color));
            gl.delete_renderbuffer(Some(&t._msaa_depth));
            gl.delete_texture(Some(&t.color));
            gl.delete_texture(Some(&t.depth));
            gl.delete_texture(Some(&t.ao));
        }
        let max = gl.get_parameter(Gl::MAX_SAMPLES).ok().and_then(|v| v.as_f64()).unwrap_or(4.0) as i32;
        let samples = max.clamp(1, 4);
        let msaa = gl::fbo(gl)?;
        let mc = gl::renderbuffer(gl, samples, Gl::RGBA8, w, h)?;
        let md = gl::renderbuffer(gl, samples, Gl::DEPTH_COMPONENT24, w, h)?;
        gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(&msaa));
        gl.framebuffer_renderbuffer(Gl::FRAMEBUFFER, Gl::COLOR_ATTACHMENT0, Gl::RENDERBUFFER, Some(&mc));
        gl.framebuffer_renderbuffer(Gl::FRAMEBUFFER, Gl::DEPTH_ATTACHMENT, Gl::RENDERBUFFER, Some(&md));
        gl::check_fbo(gl, "scene")?;
        let color = gl::tex2d(gl, w, h, Gl::RGBA8, Gl::RGBA, Gl::UNSIGNED_BYTE, Gl::LINEAR)?;
        let depth = gl::tex2d(gl, w, h, Gl::DEPTH_COMPONENT24, Gl::DEPTH_COMPONENT, Gl::UNSIGNED_INT, Gl::NEAREST)?;
        let resolve = gl::fbo(gl)?;
        gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(&resolve));
        gl.framebuffer_texture_2d(Gl::FRAMEBUFFER, Gl::COLOR_ATTACHMENT0, Gl::TEXTURE_2D, Some(&color), 0);
        gl.framebuffer_texture_2d(Gl::FRAMEBUFFER, Gl::DEPTH_ATTACHMENT, Gl::TEXTURE_2D, Some(&depth), 0);
        gl::check_fbo(gl, "resolve")?;
        let ao = gl::tex2d(gl, (w / 2).max(1), (h / 2).max(1), Gl::RGBA8, Gl::RGBA, Gl::UNSIGNED_BYTE, Gl::LINEAR)?;
        let half = gl::fbo(gl)?;
        gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(&half));
        gl.framebuffer_texture_2d(Gl::FRAMEBUFFER, Gl::COLOR_ATTACHMENT0, Gl::TEXTURE_2D, Some(&ao), 0);
        gl::check_fbo(gl, "half")?;
        gl.bind_framebuffer(Gl::FRAMEBUFFER, None);
        self.targets = Some(Targets {
            w,
            h,
            samples,
            msaa,
            _msaa_color: mc,
            _msaa_depth: md,
            resolve,
            color,
            depth,
            half,
            ao,
        });
        let _ = self.targets.as_ref().map(|t| t.samples);
        Ok(())
    }

    /// Render each impostor-capable tree from eight sides into albedo and
    /// normal layers. Lighting happens later, per frame, like every other LOD.
    fn bake_impostors(&mut self, assets: &Loaded) -> Result<(), JsValue> {
        let gl = self.gl.clone();
        let fb = gl::fbo(&gl)?;
        let depth = gl::renderbuffer(&gl, 1, Gl::DEPTH_COMPONENT24, IMP_W * 8, IMP_H)?;
        gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(&fb));
        gl.framebuffer_renderbuffer(Gl::FRAMEBUFFER, Gl::DEPTH_ATTACHMENT, Gl::RENDERBUFFER, Some(&depth));
        gl::draw_buffers(&gl, &[Gl::COLOR_ATTACHMENT0, Gl::COLOR_ATTACHMENT1]);
        gl.disable(Gl::BLEND);
        gl.disable(Gl::SAMPLE_ALPHA_TO_COVERAGE);
        gl.enable(Gl::DEPTH_TEST);
        gl.depth_func(Gl::LEQUAL);
        gl.depth_mask(true);
        gl.color_mask(true, true, true, true);
        gl.use_program(Some(&self.model.p));
        self.model_textures();
        self.model.f1(&gl, "u_mode", 2.0);
        self.model.f1(&gl, "u_time", 0.0);
        self.model.f1(&gl, "u_windAmp", 0.0);
        let inst: [f32; 8] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0];
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&self.inst_vbo));
        gl.buffer_data_with_u8_array(Gl::ARRAY_BUFFER, gl::f32_bytes(&inst), Gl::DYNAMIC_DRAW);
        for (mi, m) in assets.models.iter().enumerate() {
            let Some(layer) = self.models[mi].imp else { continue };
            gl.framebuffer_texture_layer(Gl::FRAMEBUFFER, Gl::COLOR_ATTACHMENT0, Some(&self.imp_c), 0, layer as i32);
            gl.framebuffer_texture_layer(Gl::FRAMEBUFFER, Gl::COLOR_ATTACHMENT1, Some(&self.imp_n), 0, layer as i32);
            gl::check_fbo(&gl, "impostor")?;
            gl.viewport(0, 0, IMP_W * 8, IMP_H);
            gl.clear_bufferfv_with_f32_array(Gl::COLOR, 0, &[0.09, 0.1, 0.06, 0.0]);
            gl.clear_bufferfv_with_f32_array(Gl::COLOR, 1, &[0.5, 0.9, 0.5, 0.6]);
            gl.clear(Gl::DEPTH_BUFFER_BIT);
            let info = &self.imp_info[layer * 4..layer * 4 + 4];
            let hw = info[0];
            let y0 = info[1];
            let y1 = info[2];
            let mid = (y0 + y1) * 0.5;
            let half_h = (y1 - y0) * 0.5;
            for s in 0..8 {
                let a = s as f32 / 8.0 * std::f32::consts::TAU;
                let dir = Vec3::new(a.sin(), 0.0, a.cos());
                let eye = dir * 80.0 + Vec3::Y * mid;
                let view = Mat4::look_at_rh(eye, Vec3::Y * mid, Vec3::Y);
                let proj = Mat4::orthographic_rh_gl(-hw, hw, -half_h, half_h, 1.0, 160.0);
                gl.viewport(s * IMP_W, 0, IMP_W, IMP_H);
                self.model.m4(&gl, "u_vp", &(proj * view));
                self.model.f3(&gl, "u_cam", eye);
                let lod = &self.models[mi].lods[0];
                gl.bind_vertex_array(Some(&lod.vao));
                self.point_instances(0);
                gl.draw_elements_instanced_with_i32(Gl::TRIANGLES, lod.count, Gl::UNSIGNED_SHORT, lod.ioff, 1);
            }
            let _ = m;
        }
        gl.bind_framebuffer(Gl::FRAMEBUFFER, None);
        gl.delete_framebuffer(Some(&fb));
        gl.delete_renderbuffer(Some(&depth));
        gl.bind_texture(Gl::TEXTURE_2D_ARRAY, Some(&self.imp_c));
        gl.generate_mipmap(Gl::TEXTURE_2D_ARRAY);
        gl.bind_texture(Gl::TEXTURE_2D_ARRAY, Some(&self.imp_n));
        gl.generate_mipmap(Gl::TEXTURE_2D_ARRAY);
        Ok(())
    }

    /// Stream the world around the walker. Ground is built where it is needed,
    /// seen or not; tree changes from the fate salt wait until out of sight.
    fn sync(&mut self, shape: &Shape, focus: Vec2, yaw: f32, cam: Vec3, salt: i32, all: bool) -> Result<(), JsValue> {
        let gl = self.gl.clone();
        let pcx = (focus.x / CHUNK).floor() as i32;
        let pcz = (focus.y / CHUNK).floor() as i32;
        let budget_near = if all { usize::MAX } else { 2 };
        let budget_mid = if all { usize::MAX } else { 6 };
        let budget_tile = if all { usize::MAX } else { 2 };

        // Near chunks.
        let gone: Vec<(i32, i32)> = self
            .chunks
            .keys()
            .filter(|(cx, cz)| (cx - pcx).abs() > NEAR_R + 1 || (cz - pcz).abs() > NEAR_R + 1)
            .cloned()
            .collect();
        for k in gone {
            if let Some(c) = self.chunks.remove(&k) {
                c.mesh.drop_gl(&gl);
            }
        }
        let mut want: Vec<(i32, i32, i32)> = Vec::new();
        let mut stale: Vec<(i32, i32)> = Vec::new();
        for cz in (pcz - NEAR_R)..=(pcz + NEAR_R) {
            for cx in (pcx - NEAR_R)..=(pcx + NEAR_R) {
                let d = (cx - pcx).abs().max((cz - pcz).abs());
                match self.chunks.get(&(cx, cz)) {
                    None => want.push((cx, cz, d)),
                    Some(c) => {
                        let terrain_dirty = (c.z0 - shape.z0).abs() > 0.05 || (c.z1 - shape.z1).abs() > 0.05;
                        if (terrain_dirty || c.salt != salt) && unseen(cx, cz, focus, yaw) {
                            stale.push((cx, cz));
                        }
                    }
                }
            }
        }
        want.sort_by_key(|w| w.2);
        for (cx, cz, _) in want.into_iter().take(budget_near) {
            let c = self.build_chunk(shape, cx, cz, salt)?;
            self.mid.remove(&(cx, cz));
            self.chunks.insert((cx, cz), c);
        }
        for k in stale.into_iter().take(if all { usize::MAX } else { 1 }) {
            if let Some(old) = self.chunks.remove(&k) {
                old.mesh.drop_gl(&gl);
            }
            let c = self.build_chunk(shape, k.0, k.1, salt)?;
            self.chunks.insert(k, c);
        }
        // Ground cover only right around the walker.
        let mut cover_budget = if all { usize::MAX } else { 2 };
        let keys: Vec<(i32, i32)> = self.chunks.keys().cloned().collect();
        let mut need: Vec<((i32, i32), i32)> = Vec::new();
        for k in keys {
            let d = (k.0 - pcx).abs().max((k.1 - pcz).abs());
            let c = self.chunks.get_mut(&k).unwrap();
            if d > COVER_R + 1 {
                c.cover = None;
            } else if d <= COVER_R && c.cover.is_none() {
                need.push((k, d));
            }
        }
        need.sort_by_key(|n| n.1);
        for (k, _) in need {
            if cover_budget == 0 {
                break;
            }
            cover_budget -= 1;
            let c = self.chunks.get(&k).unwrap();
            let fields = Fields::new(shape, k.0, k.1);
            let cv = forest::cover(shape, k.0, k.1, c.salt, &self.pal, &fields, &c.heights);
            self.chunks.get_mut(&k).unwrap().cover = Some(cv);
        }

        // Mid ring: trees only, seen as impostors.
        let fc = Vec2::new(focus.x, focus.y);
        self.mid.retain(|(cx, cz), _| chunk_dist(*cx, *cz, fc) < (MID_R + 2) as f32 * CHUNK);
        let mut want_mid: Vec<(i32, i32, f32)> = Vec::new();
        for cz in (pcz - MID_R)..=(pcz + MID_R) {
            for cx in (pcx - MID_R)..=(pcx + MID_R) {
                if (cx - pcx).abs() <= NEAR_R && (cz - pcz).abs() <= NEAR_R {
                    continue;
                }
                let d = chunk_dist(cx, cz, fc);
                if d > MID_R as f32 * CHUNK {
                    continue;
                }
                match self.mid.get(&(cx, cz)) {
                    None => {
                        if !self.chunks.contains_key(&(cx, cz)) {
                            want_mid.push((cx, cz, d));
                        }
                    }
                    Some(m) => {
                        if m.salt != salt && unseen(cx, cz, focus, yaw) {
                            want_mid.push((cx, cz, d));
                        }
                    }
                }
            }
        }
        want_mid.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal));
        for (cx, cz, _) in want_mid.into_iter().take(budget_mid) {
            let fields = Fields::new(shape, cx, cz);
            let trees: Vec<Inst> = forest::trees(shape, cx, cz, salt, &self.pal, &fields)
                .into_iter()
                .filter(|i| self.models[i.model as usize].imp.is_some())
                .collect();
            self.mid.insert((cx, cz), MidCell { salt, trees });
        }
        // Mid cells that a near chunk now covers.
        let covered: Vec<(i32, i32)> = self.mid.keys().filter(|k| self.chunks.contains_key(k)).cloned().collect();
        for k in covered {
            self.mid.remove(&k);
        }

        // Far tiles.
        let ptx = (cam.x / TILE).floor() as i32;
        let ptz = (cam.z / TILE).floor() as i32;
        let gone: Vec<(i32, i32)> = self
            .tiles
            .keys()
            .filter(|(tx, tz)| (tx - ptx).abs() > TILE_R + 1 || (tz - ptz).abs() > TILE_R + 1)
            .cloned()
            .collect();
        for k in gone {
            if let Some(t) = self.tiles.remove(&k) {
                t.mesh.drop_gl(&gl);
            }
        }
        let mut want_t: Vec<(i32, i32, usize, i32)> = Vec::new();
        for tz in (ptz - TILE_R)..=(ptz + TILE_R) {
            for tx in (ptx - TILE_R)..=(ptx + TILE_R) {
                let d = (tx - ptx).abs().max((tz - ptz).abs());
                let res = if d <= 3 { 25 } else { 12 };
                match self.tiles.get(&(tx, tz)) {
                    None => want_t.push((tx, tz, res, d)),
                    Some(t) => {
                        if t.res != res && (d <= 2 || d >= 5) {
                            want_t.push((tx, tz, res, d));
                        }
                    }
                }
            }
        }
        want_t.sort_by_key(|t| t.3);
        for (tx, tz, res, _) in want_t.into_iter().take(budget_tile) {
            let t = self.build_tile(shape, tx, tz, res)?;
            if let Some(old) = self.tiles.insert((tx, tz), t) {
                old.mesh.drop_gl(&gl);
            }
        }
        Ok(())
    }

    fn build_chunk(&self, shape: &Shape, cx: i32, cz: i32, salt: i32) -> Result<Chunk, JsValue> {
        let ox = cx as f32 * CHUNK;
        let oz = cz as f32 * CHUNK;
        let step = CHUNK / RES as f32;
        // One extra ring of samples so normals match across chunk borders.
        let big = forest::height_grid(shape, ox - step, oz - step, step, RES + 2);
        let n = RES + 3;
        let mut heights = Vec::with_capacity((RES + 1) * (RES + 1));
        for iz in 0..=RES {
            for ix in 0..=RES {
                heights.push(big[(iz + 1) * n + ix + 1]);
            }
        }
        let fields = Fields::new(shape, cx, cz);
        let mut verts = Vec::with_capacity((RES + 1) * (RES + 1) * 10);
        let mut min = Vec3::splat(f32::MAX);
        let mut max = Vec3::splat(f32::MIN);
        for iz in 0..=RES {
            for ix in 0..=RES {
                let h = big[(iz + 1) * n + ix + 1];
                let hl = big[(iz + 1) * n + ix];
                let hr = big[(iz + 1) * n + ix + 2];
                let hd = big[iz * n + ix + 1];
                let hu = big[(iz + 2) * n + ix + 1];
                let nm = Vec3::new(hl - hr, 2.0 * step, hd - hu).normalize();
                let x = ox + ix as f32 * step;
                let z = oz + iz as f32 * step;
                let s = fields.at(x, z);
                let p = Vec3::new(x, h, z);
                min = min.min(p);
                max = max.max(p);
                verts.extend_from_slice(&[x, h, z, nm.x, nm.y, nm.z, s.mask, s.wet, 0.0, 0.0]);
            }
        }
        let idx = grid_indices(RES);
        let mesh = gl::mesh10(&self.gl, &verts, &idx)?;
        let mut insts = forest::trees(shape, cx, cz, salt, &self.pal, &fields);
        insts.extend(forest::props(shape, cx, cz, salt, &self.pal, &fields));
        Ok(Chunk { cx, cz, salt, z0: shape.z0, z1: shape.z1, mesh, heights, insts, cover: None, min, max })
    }

    fn build_tile(&self, shape: &Shape, tx: i32, tz: i32, res: usize) -> Result<Tile, JsValue> {
        let ox = tx as f32 * TILE;
        let oz = tz as f32 * TILE;
        let step = TILE / res as f32;
        let big = forest::height_grid(shape, ox - step, oz - step, step, res + 2);
        let n = res + 3;
        let mut verts = Vec::with_capacity((res + 1) * (res + 1) * 10);
        let mut min = Vec3::splat(f32::MAX);
        let mut max = Vec3::splat(f32::MIN);
        for iz in 0..=res {
            for ix in 0..=res {
                let h = big[(iz + 1) * n + ix + 1];
                let hl = big[(iz + 1) * n + ix];
                let hr = big[(iz + 1) * n + ix + 2];
                let hd = big[iz * n + ix + 1];
                let hu = big[(iz + 2) * n + ix + 1];
                let nm = Vec3::new(hl - hr, 2.0 * step, hd - hu).normalize();
                let x = ox + ix as f32 * step;
                let z = oz + iz as f32 * step;
                let mut mask = terrain::forest_mask(x, z, shape);
                if h < WATER_Y + 0.6 {
                    mask *= terrain::smoothstep(WATER_Y - 0.2, WATER_Y + 0.6, h);
                }
                let wet = terrain::smoothstep(9.0, 1.5, h - WATER_Y);
                let p = Vec3::new(x, h, z);
                min = min.min(p);
                max = max.max(p);
                verts.extend_from_slice(&[x, h, z, nm.x, nm.y, nm.z, mask, wet, 0.0, 0.0]);
            }
        }
        let idx = grid_indices(res);
        let mesh = gl::mesh10(&self.gl, &verts, &idx)?;
        Ok(Tile { res, mesh, min, max })
    }
}

fn grid_indices(res: usize) -> Vec<u32> {
    let row = (res + 1) as u32;
    let mut idx = Vec::with_capacity(res * res * 6);
    for iz in 0..res as u32 {
        for ix in 0..res as u32 {
            let i = iz * row + ix;
            idx.extend_from_slice(&[i, i + row, i + 1, i + 1, i + row, i + row + 1]);
        }
    }
    idx
}

/// Distance bands per kind and level: [fade-in start, fade-in end, fade-out start, fade-out end].
fn band_for(kind: Kind, lod: usize, nlods: usize, scale: f32) -> [f32; 4] {
    let b = base_band(kind, lod, nlods);
    if b[0] >= NEVER[0] {
        return b;
    }
    // The impostor horizon stays put so the far forest never thins out.
    if kind == Kind::Tree && lod >= LOD_IMP {
        return [b[0] * scale, b[1] * scale, b[2], b[3]];
    }
    b.map(|v| v * scale)
}

fn base_band(kind: Kind, lod: usize, nlods: usize) -> [f32; 4] {
    let single = nlods < 2;
    match (kind, lod) {
        (Kind::Tree, 0) => [0.0, 0.0, 10.0, 15.0],
        (Kind::Tree, 1) => [10.0, 15.0, 105.0, 128.0],
        (Kind::Tree, _) => [105.0, 128.0, 560.0, 640.0],
        (Kind::Young, 0) => [0.0, 0.0, 14.0, 20.0],
        (Kind::Young, 1) => [14.0, 20.0, 58.0, 72.0],
        (Kind::Prop, 0) => {
            if single {
                [0.0, 0.0, 120.0, 150.0]
            } else {
                [0.0, 0.0, 24.0, 32.0]
            }
        }
        (Kind::Prop, 1) => [24.0, 32.0, 150.0, 178.0],
        (Kind::Litter, 0) => [0.0, 0.0, 32.0, 44.0],
        (Kind::Fern, 0) => [0.0, 0.0, 11.0, 16.0],
        (Kind::Fern, 1) => [11.0, 16.0, 32.0, 44.0],
        (Kind::Grass, 0) => [0.0, 0.0, 28.0, 38.0],
        (Kind::Bilberry, 0) => [0.0, 0.0, 30.0, 42.0],
        _ => [NEVER[0], NEVER[1], NEVER[0], NEVER[1]],
    }
}

fn chunk_dist(cx: i32, cz: i32, focus: Vec2) -> f32 {
    Vec2::new((cx as f32 + 0.5) * CHUNK, (cz as f32 + 0.5) * CHUNK).distance(focus)
}

/// Behind the walker, or so far away that the change cannot be read.
fn unseen(cx: i32, cz: i32, focus: Vec2, yaw: f32) -> bool {
    let centre = Vec2::new((cx as f32 + 0.5) * CHUNK, (cz as f32 + 0.5) * CHUNK);
    let to = centre - focus;
    let dist = to.length();
    if dist > 900.0 {
        return true;
    }
    if dist < 30.0 {
        return false;
    }
    let fwd = Vec2::new(yaw.sin(), yaw.cos());
    to.dot(fwd) / dist < -0.55
}

fn cascade_matrix(cam: Vec3, fwd: Vec3, light: Vec3, near: f32, far: f32, tan: f32, aspect: f32) -> Mat4 {
    // Bounding sphere of the view frustum slice keeps the cascade stable when turning.
    let tx = tan * aspect;
    let d2 = 1.0 + tan * tan + tx * tx;
    let mid = ((near + far) * 0.5 * d2).min(far);
    let centre = cam + fwd * mid;
    let r_far = ((far - mid).powi(2) + far * far * (tan * tan + tx * tx)).sqrt();
    let r_near = ((mid - near).powi(2) + near * near * (tan * tan + tx * tx)).sqrt();
    let radius = r_far.max(r_near).max(4.0);
    let up = if light.y.abs() > 0.98 { Vec3::Z } else { Vec3::Y };
    let view = Mat4::look_at_rh(centre + light * 400.0, centre, up);
    let texel = radius * 2.0 / SHADOW as f32;
    let o = view.transform_point3(centre);
    let snapped = Vec3::new((o.x / texel).round() * texel, (o.y / texel).round() * texel, o.z);
    let view = Mat4::from_translation(Vec3::new(snapped.x - o.x, snapped.y - o.y, 0.0)) * view;
    let proj = Mat4::orthographic_rh_gl(-radius, radius, -radius, radius, 1.0, 400.0 + radius + 120.0);
    proj * view
}

struct Frustum {
    planes: [Vec4; 6],
}

impl Frustum {
    fn new(m: &Mat4) -> Self {
        let r0 = m.row(0);
        let r1 = m.row(1);
        let r2 = m.row(2);
        let r3 = m.row(3);
        let mut planes = [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r3 + r2, r3 - r2];
        for p in &mut planes {
            let l = Vec3::new(p.x, p.y, p.z).length();
            *p /= l.max(1e-6);
        }
        Self { planes }
    }

    fn aabb(&self, min: Vec3, max: Vec3) -> bool {
        for p in &self.planes {
            let v = Vec3::new(
                if p.x >= 0.0 { max.x } else { min.x },
                if p.y >= 0.0 { max.y } else { min.y },
                if p.z >= 0.0 { max.z } else { min.z },
            );
            if p.x * v.x + p.y * v.y + p.z * v.z + p.w < 0.0 {
                return false;
            }
        }
        true
    }
}
