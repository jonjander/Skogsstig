//! WebGL2 renderer. Single-threaded, no shared memory, so GitHub Pages can host it.

use crate::meshbuild::{self, MeshData};
use crate::terrain::{self, Shape};
use glam::{Mat4, Vec2, Vec3};
use wasm_bindgen::JsValue;
use web_sys::{
    WebGl2RenderingContext, WebGlBuffer, WebGlProgram, WebGlTexture, WebGlUniformLocation,
    WebGlVertexArrayObject,
};

const CHUNK: f32 = 40.0;
const RES: i32 = 18;
const RADIUS: i32 = 6;
const INIT_RADIUS: i32 = 4;

pub struct ExtraTree {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub scale: f32,
    pub yaw: f32,
    pub kind: f32,
    pub phase: f32,
}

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
    pub cam: Vec3,
    pub fwd: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub sun: Vec3,
    pub sun_color: [f32; 3],
    pub sky_amb: [f32; 3],
    pub ground_amb: [f32; 3],
    pub fog: [f32; 3],
    pub top: [f32; 3],
    pub horizon: [f32; 3],
    pub night: f32,
    pub fog_density: f32,
    pub time: f32,
    pub fov: f32,
    pub z0: f32,
    pub z1: f32,
    pub fire_pos: Vec3,
    pub fire: f32,
    pub head_a: Vec3,
    pub head_b: Vec3,
    pub head_dir: Vec3,
    pub head: f32,
    pub lake: Vec2,
    pub lake_r: f32,
    pub car: Option<Mat4>,
    pub show_people: bool,
    pub show_logs: bool,
    pub show_road: bool,
    pub extras: Vec<ExtraTree>,
    pub sprites: Vec<Sprite>,
    pub shadows: Vec<ShadowQuad>,
    pub focus: Vec2,
    pub yaw: f32,
    pub tree_salt: i32,
}

struct GpuMesh {
    vao: WebGlVertexArrayObject,
    vbo: WebGlBuffer,
    ibo: WebGlBuffer,
    count: i32,
}

struct Instanced {
    vao: WebGlVertexArrayObject,
    _vbo: WebGlBuffer,
    _ibo: WebGlBuffer,
    _uv: WebGlBuffer,
    instance: WebGlBuffer,
    count: i32,
}

struct Chunk {
    cx: i32,
    cz: i32,
    z0: f32,
    z1: f32,
    tree_salt: i32,
    mesh: GpuMesh,
    trees: Vec<f32>,
}

struct LitLoc {
    vp: Option<WebGlUniformLocation>,
    model: Option<WebGlUniformLocation>,
    cam: Option<WebGlUniformLocation>,
    sun: Option<WebGlUniformLocation>,
    sun_color: Option<WebGlUniformLocation>,
    sky: Option<WebGlUniformLocation>,
    ground: Option<WebGlUniformLocation>,
    fog: Option<WebGlUniformLocation>,
    fog_d: Option<WebGlUniformLocation>,
    time: Option<WebGlUniformLocation>,
    res: Option<WebGlUniformLocation>,
    z0: Option<WebGlUniformLocation>,
    z1: Option<WebGlUniformLocation>,
    fire_pos: Option<WebGlUniformLocation>,
    fire: Option<WebGlUniformLocation>,
    head_a: Option<WebGlUniformLocation>,
    head_b: Option<WebGlUniformLocation>,
    head_dir: Option<WebGlUniformLocation>,
    head: Option<WebGlUniformLocation>,
    lake: Option<WebGlUniformLocation>,
    lake_r: Option<WebGlUniformLocation>,
    hole: Option<WebGlUniformLocation>,
    grass_tex: Option<WebGlUniformLocation>,
    duff_tex: Option<WebGlUniformLocation>,
    dirt_tex: Option<WebGlUniformLocation>,
    asphalt_tex: Option<WebGlUniformLocation>,
}

struct TreeLoc {
    vp: Option<WebGlUniformLocation>,
    time: Option<WebGlUniformLocation>,
    cam: Option<WebGlUniformLocation>,
    sun: Option<WebGlUniformLocation>,
    sun_color: Option<WebGlUniformLocation>,
    sky: Option<WebGlUniformLocation>,
    ground: Option<WebGlUniformLocation>,
    fog: Option<WebGlUniformLocation>,
    fog_d: Option<WebGlUniformLocation>,
    res: Option<WebGlUniformLocation>,
    fire_pos: Option<WebGlUniformLocation>,
    fire: Option<WebGlUniformLocation>,
    head_a: Option<WebGlUniformLocation>,
    head_b: Option<WebGlUniformLocation>,
    head_dir: Option<WebGlUniformLocation>,
    head: Option<WebGlUniformLocation>,
    far: Option<WebGlUniformLocation>,
    foliage: Option<WebGlUniformLocation>,
}

struct SkyLoc {
    fwd: Option<WebGlUniformLocation>,
    right: Option<WebGlUniformLocation>,
    up: Option<WebGlUniformLocation>,
    fov: Option<WebGlUniformLocation>,
    res: Option<WebGlUniformLocation>,
    sun: Option<WebGlUniformLocation>,
    sun_color: Option<WebGlUniformLocation>,
    top: Option<WebGlUniformLocation>,
    horizon: Option<WebGlUniformLocation>,
    time: Option<WebGlUniformLocation>,
    night: Option<WebGlUniformLocation>,
}

pub struct Renderer {
    gl: WebGl2RenderingContext,
    lit: WebGlProgram,
    lit_loc: LitLoc,
    sky: WebGlProgram,
    sky_loc: SkyLoc,
    tree: WebGlProgram,
    tree_loc: TreeLoc,
    point: WebGlProgram,
    point_vp: Option<WebGlUniformLocation>,
    shadow: WebGlProgram,
    shadow_vp: Option<WebGlUniformLocation>,
    shadow_strength: Option<WebGlUniformLocation>,
    shadow_human: Option<WebGlUniformLocation>,
    chunks: Vec<Chunk>,
    far: GpuMesh,
    far_at: Vec2,
    spruce: Instanced,
    spruce_far: Instanced,
    broad: Instanced,
    broad_far: Instanced,
    grass: Instanced,
    foliage: WebGlTexture,
    grass_tex: WebGlTexture,
    duff_tex: WebGlTexture,
    dirt_tex: WebGlTexture,
    asphalt_tex: WebGlTexture,
    car: GpuMesh,
    road: GpuMesh,
    cabin: GpuMesh,
    tower: GpuMesh,
    logs: GpuMesh,
    people: GpuMesh,
    water: GpuMesh,
    point_vao: WebGlVertexArrayObject,
    point_vbo: WebGlBuffer,
    shadow_vao: WebGlVertexArrayObject,
    shadow_vbo: WebGlBuffer,
    sky_vao: WebGlVertexArrayObject,
    far_trees: Vec<f32>,
    far_tree_salt: i32,
    far_tree_at: Vec2,
}

impl Renderer {
    pub fn new(
        gl: WebGl2RenderingContext,
        shape: &Shape,
        focus: Vec2,
        tree_salt: i32,
    ) -> Result<Self, JsValue> {
        gl.enable(WebGl2RenderingContext::DEPTH_TEST);
        gl.clear_color(0.55, 0.62, 0.58, 1.0);

        let (lit, lit_loc) = lit_program(&gl)?;
        let (sky, sky_loc) = sky_program(&gl)?;
        let (tree, tree_loc) = tree_program(&gl)?;
        let (point, point_vp) = point_program(&gl)?;
        let (shadow, shadow_vp, shadow_strength, shadow_human) = shadow_program(&gl)?;

        let foliage = upload_foliage(&gl)?;
        let grass_tex = upload_ground(&gl, 0)?;
        let duff_tex = upload_ground(&gl, 1)?;
        let dirt_tex = upload_ground(&gl, 2)?;
        let asphalt_tex = upload_ground(&gl, 3)?;
        let spruce = upload_instanced(&gl, &meshbuild::spruce(true))?;
        let spruce_far = upload_instanced(&gl, &meshbuild::spruce(false))?;
        let broad = upload_instanced(&gl, &meshbuild::broadleaf(true))?;
        let broad_far = upload_instanced(&gl, &meshbuild::broadleaf(false))?;
        let grass = upload_instanced(&gl, &meshbuild::grass())?;
        let car = upload_mesh(&gl, &meshbuild::car())?;
        let road = upload_mesh(&gl, &meshbuild::road_props(shape))?;
        let cabin = upload_mesh(&gl, &meshbuild::cabin(shape))?;
        let tower = upload_mesh(&gl, &meshbuild::tower(shape))?;
        let (logs_m, people_m) = meshbuild::camp(shape);
        let logs = upload_mesh(&gl, &logs_m)?;
        let people = upload_mesh(&gl, &people_m)?;
        let water = upload_mesh(&gl, &meshbuild::water(shape))?;
        let (point_vao, point_vbo) = dynamic_buffer(&gl, &[(0, 3, 0), (1, 1, 12), (2, 4, 16)], 32)?;
        let (shadow_vao, shadow_vbo) = dynamic_buffer(&gl, &[(0, 3, 0), (1, 2, 12)], 20)?;
        let shadow_ibo = gl.create_buffer().ok_or_else(|| JsValue::from_str("ibo"))?;
        gl.bind_vertex_array(Some(&shadow_vao));
        gl.bind_buffer(WebGl2RenderingContext::ELEMENT_ARRAY_BUFFER, Some(&shadow_ibo));
        let idx: [u32; 6] = [0, 1, 2, 0, 2, 3];
        gl.buffer_data_with_u8_array(
            WebGl2RenderingContext::ELEMENT_ARRAY_BUFFER,
            u32_bytes(&idx),
            WebGl2RenderingContext::STATIC_DRAW,
        );
        gl.bind_vertex_array(None);
        let sky_vao = gl.create_vertex_array().ok_or_else(|| JsValue::from_str("sky"))?;

        let far = build_far(&gl, shape, focus)?;
        let pcx = (focus.x / CHUNK).floor() as i32;
        let pcz = (focus.y / CHUNK).floor() as i32;
        let mut chunks = Vec::new();
        for cz in (pcz - INIT_RADIUS)..=(pcz + INIT_RADIUS) {
            for cx in (pcx - INIT_RADIUS)..=(pcx + INIT_RADIUS) {
                chunks.push(build_chunk(&gl, shape, cx, cz, tree_salt)?);
            }
        }
        let far_trees = far_trees(shape, focus, tree_salt);

        Ok(Self {
            gl,
            lit,
            lit_loc,
            sky,
            sky_loc,
            tree,
            tree_loc,
            point,
            point_vp,
            shadow,
            shadow_vp,
            shadow_strength,
            shadow_human,
            chunks,
            far,
            far_at: focus,
            spruce,
            spruce_far,
            broad,
            broad_far,
            grass,
            foliage,
            grass_tex,
            duff_tex,
            dirt_tex,
            asphalt_tex,
            car,
            road,
            cabin,
            tower,
            logs,
            people,
            water,
            point_vao,
            point_vbo,
            shadow_vao,
            shadow_vbo,
            sky_vao,
            far_trees,
            far_tree_salt: tree_salt,
            far_tree_at: focus,
        })
    }

    pub fn render(&mut self, shape: &Shape, frame: &Frame, width: i32, height: i32) {
        self.sync(shape, frame.focus, frame.yaw, frame.tree_salt);
        self.gl.viewport(0, 0, width, height);
        self.gl.disable(WebGl2RenderingContext::BLEND);
        self.gl.depth_mask(false);
        self.gl.disable(WebGl2RenderingContext::DEPTH_TEST);
        self.draw_sky(frame, width, height);
        self.gl.depth_mask(true);
        self.gl.enable(WebGl2RenderingContext::DEPTH_TEST);
        self.gl.clear(WebGl2RenderingContext::DEPTH_BUFFER_BIT);

        self.bind_lit(frame, width, height);
        self.gl.enable(WebGl2RenderingContext::POLYGON_OFFSET_FILL);
        self.gl.polygon_offset(2.0, 2.0);
        draw_lit(&self.gl, &self.lit_loc, &self.far, &Mat4::IDENTITY, 175.0);
        self.gl.disable(WebGl2RenderingContext::POLYGON_OFFSET_FILL);
        for chunk in &self.chunks {
            draw_lit(&self.gl, &self.lit_loc, &chunk.mesh, &Mat4::IDENTITY, 0.0);
        }
        if frame.show_road {
            draw_lit(&self.gl, &self.lit_loc, &self.road, &Mat4::IDENTITY, 0.0);
        }
        draw_lit(&self.gl, &self.lit_loc, &self.cabin, &Mat4::IDENTITY, 0.0);
        draw_lit(&self.gl, &self.lit_loc, &self.tower, &Mat4::IDENTITY, 0.0);
        if let Some(model) = &frame.car {
            draw_lit(&self.gl, &self.lit_loc, &self.car, model, 0.0);
        }
        if frame.show_logs {
            draw_lit(&self.gl, &self.lit_loc, &self.logs, &Mat4::IDENTITY, 0.0);
        }
        if frame.show_people {
            draw_lit(&self.gl, &self.lit_loc, &self.people, &Mat4::IDENTITY, 0.0);
        }

        self.draw_trees(frame, width, height);

        self.bind_lit(frame, width, height);
        self.gl.enable(WebGl2RenderingContext::BLEND);
        self.gl.blend_func(
            WebGl2RenderingContext::SRC_ALPHA,
            WebGl2RenderingContext::ONE_MINUS_SRC_ALPHA,
        );
        self.gl.depth_mask(false);
        draw_lit(&self.gl, &self.lit_loc, &self.water, &Mat4::IDENTITY, 0.0);
        self.gl.depth_mask(true);
        self.gl.disable(WebGl2RenderingContext::BLEND);

        self.draw_sprites(&frame.vp, &frame.sprites);
        self.draw_shadows(&frame.vp, &frame.shadows);
    }

    fn sync(&mut self, shape: &Shape, focus: Vec2, yaw: f32, tree_salt: i32) {
        let pcx = (focus.x / CHUNK).floor() as i32;
        let pcz = (focus.y / CHUNK).floor() as i32;
        let mut i = 0;
        while i < self.chunks.len() {
            let c = &self.chunks[i];
            if (c.cx - pcx).abs() > RADIUS + 1 || (c.cz - pcz).abs() > RADIUS + 1 {
                let c = self.chunks.swap_remove(i);
                drop_mesh(&self.gl, &c.mesh);
            } else {
                i += 1;
            }
        }

        let mut missing: Option<(i32, i32, i32)> = None;
        let mut dirty: Option<(usize, i32)> = None;
        let mut tree_fix = Vec::new();
        for cz in (pcz - RADIUS)..=(pcz + RADIUS) {
            for cx in (pcx - RADIUS)..=(pcx + RADIUS) {
                let d = (cx - pcx).abs() + (cz - pcz).abs();
                if let Some(idx) = self.chunks.iter().position(|c| c.cx == cx && c.cz == cz) {
                    let c = &self.chunks[idx];
                    let mesh_dirty = (c.z0 - shape.z0).abs() > 0.05 || (c.z1 - shape.z1).abs() > 0.05;
                    if mesh_dirty {
                        if dirty.map(|(_, dd)| d < dd).unwrap_or(true) {
                            dirty = Some((idx, d));
                        }
                    } else if c.tree_salt != tree_salt && !protected(cx, cz, focus, yaw) {
                        tree_fix.push(idx);
                    }
                } else if missing.map(|(_, _, dd)| d < dd).unwrap_or(true) {
                    missing = Some((cx, cz, d));
                }
            }
        }
        if let Some((cx, cz, _)) = missing {
            if let Ok(chunk) = build_chunk(&self.gl, shape, cx, cz, tree_salt) {
                self.chunks.push(chunk);
            }
        } else if let Some((idx, _)) = dirty {
            let cx = self.chunks[idx].cx;
            let cz = self.chunks[idx].cz;
            drop_mesh(&self.gl, &self.chunks[idx].mesh);
            if let Ok(chunk) = build_chunk(&self.gl, shape, cx, cz, tree_salt) {
                self.chunks[idx] = chunk;
            }
        }
        for idx in tree_fix.into_iter().take(2) {
            let cx = self.chunks[idx].cx;
            let cz = self.chunks[idx].cz;
            self.chunks[idx].trees = chunk_trees(shape, cx, cz, tree_salt);
            self.chunks[idx].tree_salt = tree_salt;
        }

        if self.far_at.distance(focus) > 80.0 {
            if let Ok(mesh) = build_far(&self.gl, shape, focus) {
                drop_mesh(&self.gl, &self.far);
                self.far = mesh;
                self.far_at = focus;
            }
        }
        if self.far_tree_salt != tree_salt && self.far_tree_at.distance(focus) > 36.0 {
            self.far_trees = far_trees(shape, focus, tree_salt);
            self.far_tree_salt = tree_salt;
            self.far_tree_at = focus;
        }
    }

    fn bind_lit(&self, frame: &Frame, width: i32, height: i32) {
        let gl = &self.gl;
        gl.use_program(Some(&self.lit));
        let l = &self.lit_loc;
        um4(gl, &l.vp, &frame.vp);
        u3(gl, &l.cam, frame.cam);
        u3(gl, &l.sun, frame.sun);
        u3a(gl, &l.sun_color, frame.sun_color);
        u3a(gl, &l.sky, frame.sky_amb);
        u3a(gl, &l.ground, frame.ground_amb);
        u3a(gl, &l.fog, frame.fog);
        u1(gl, &l.fog_d, frame.fog_density);
        u1(gl, &l.time, frame.time);
        gl.uniform2f(l.res.as_ref(), width as f32, height as f32);
        u1(gl, &l.z0, frame.z0);
        u1(gl, &l.z1, frame.z1);
        u3(gl, &l.fire_pos, frame.fire_pos);
        u1(gl, &l.fire, frame.fire);
        u3(gl, &l.head_a, frame.head_a);
        u3(gl, &l.head_b, frame.head_b);
        u3(gl, &l.head_dir, frame.head_dir);
        u1(gl, &l.head, frame.head);
        gl.uniform2f(l.lake.as_ref(), frame.lake.x, frame.lake.y);
        u1(gl, &l.lake_r, frame.lake_r);
        bind_tex(gl, &self.grass_tex, &l.grass_tex, 0);
        bind_tex(gl, &self.duff_tex, &l.duff_tex, 1);
        bind_tex(gl, &self.dirt_tex, &l.dirt_tex, 2);
        bind_tex(gl, &self.asphalt_tex, &l.asphalt_tex, 3);
        gl.active_texture(WebGl2RenderingContext::TEXTURE0);
    }

    fn draw_sky(&self, frame: &Frame, width: i32, height: i32) {
        let gl = &self.gl;
        gl.use_program(Some(&self.sky));
        let l = &self.sky_loc;
        u3(gl, &l.fwd, frame.fwd);
        u3(gl, &l.right, frame.right);
        u3(gl, &l.up, frame.up);
        let aspect = width as f32 / height.max(1) as f32;
        u1(gl, &l.fov, (frame.fov * 0.5).tan() );
        gl.uniform2f(l.res.as_ref(), width as f32, height as f32);
        let _ = aspect;
        u3(gl, &l.sun, frame.sun);
        u3a(gl, &l.sun_color, frame.sun_color);
        u3a(gl, &l.top, frame.top);
        u3a(gl, &l.horizon, frame.horizon);
        u1(gl, &l.time, frame.time);
        u1(gl, &l.night, frame.night);
        gl.bind_vertex_array(Some(&self.sky_vao));
        gl.draw_arrays(WebGl2RenderingContext::TRIANGLES, 0, 3);
    }

    fn draw_trees(&mut self, frame: &Frame, width: i32, height: i32) {
        let mut near_s = Vec::new();
        let mut near_b = Vec::new();
        let mut mid_s = Vec::new();
        let mut mid_b = Vec::new();
        let mut grass = Vec::new();
        for chunk in &self.chunks {
            for inst in chunk.trees.chunks_exact(8) {
                lodge(inst, frame.cam, &mut near_s, &mut near_b, &mut mid_s, &mut mid_b, &mut grass);
            }
        }
        for t in &frame.extras {
            let inst = [t.x, t.y, t.z, t.scale, t.yaw, t.kind, t.phase, 1.0];
            lodge(&inst, frame.cam, &mut near_s, &mut near_b, &mut mid_s, &mut mid_b, &mut grass);
        }
        let mut far_s = Vec::new();
        let mut far_b = Vec::new();
        for inst in self.far_trees.chunks_exact(8) {
            push_kind(&mut far_s, &mut far_b, inst);
        }
        self.gl.enable(WebGl2RenderingContext::SAMPLE_ALPHA_TO_COVERAGE);
        self.bind_tree(frame, width, height, 0.0);
        draw_instanced(&self.gl, &self.grass, &grass);
        draw_instanced(&self.gl, &self.spruce, &near_s);
        draw_instanced(&self.gl, &self.broad, &near_b);
        draw_instanced(&self.gl, &self.spruce_far, &mid_s);
        draw_instanced(&self.gl, &self.broad_far, &mid_b);
        self.bind_tree(frame, width, height, 1.0);
        draw_instanced(&self.gl, &self.spruce_far, &far_s);
        draw_instanced(&self.gl, &self.broad_far, &far_b);
        self.gl.disable(WebGl2RenderingContext::SAMPLE_ALPHA_TO_COVERAGE);
    }

    fn bind_tree(&self, frame: &Frame, width: i32, height: i32, far: f32) {
        let gl = &self.gl;
        gl.use_program(Some(&self.tree));
        let l = &self.tree_loc;
        um4(gl, &l.vp, &frame.vp);
        u1(gl, &l.time, frame.time);
        u3(gl, &l.cam, frame.cam);
        u3(gl, &l.sun, frame.sun);
        u3a(gl, &l.sun_color, frame.sun_color);
        u3a(gl, &l.sky, frame.sky_amb);
        u3a(gl, &l.ground, frame.ground_amb);
        u3a(gl, &l.fog, frame.fog);
        u1(gl, &l.fog_d, frame.fog_density);
        gl.uniform2f(l.res.as_ref(), width as f32, height as f32);
        u3(gl, &l.fire_pos, frame.fire_pos);
        u1(gl, &l.fire, frame.fire);
        u3(gl, &l.head_a, frame.head_a);
        u3(gl, &l.head_b, frame.head_b);
        u3(gl, &l.head_dir, frame.head_dir);
        u1(gl, &l.head, frame.head);
        u1(gl, &l.far, far);
        gl.active_texture(WebGl2RenderingContext::TEXTURE0);
        gl.bind_texture(WebGl2RenderingContext::TEXTURE_2D, Some(&self.foliage));
        gl.uniform1i(l.foliage.as_ref(), 0);
    }

    fn draw_sprites(&self, vp: &Mat4, sprites: &[Sprite]) {
        if sprites.is_empty() {
            return;
        }
        let gl = &self.gl;
        let mut data = Vec::with_capacity(sprites.len() * 8);
        for s in sprites {
            data.extend_from_slice(&[
                s.x, s.y, s.z, s.size, s.color[0], s.color[1], s.color[2], s.color[3],
            ]);
        }
        gl.use_program(Some(&self.point));
        um4(gl, &self.point_vp, vp);
        gl.bind_vertex_array(Some(&self.point_vao));
        gl.bind_buffer(WebGl2RenderingContext::ARRAY_BUFFER, Some(&self.point_vbo));
        gl.buffer_data_with_u8_array(
            WebGl2RenderingContext::ARRAY_BUFFER,
            f32_bytes(&data),
            WebGl2RenderingContext::DYNAMIC_DRAW,
        );
        gl.enable(WebGl2RenderingContext::BLEND);
        gl.blend_func(WebGl2RenderingContext::SRC_ALPHA, WebGl2RenderingContext::ONE);
        gl.depth_mask(false);
        gl.draw_arrays(WebGl2RenderingContext::POINTS, 0, sprites.len() as i32);
        gl.depth_mask(true);
        gl.disable(WebGl2RenderingContext::BLEND);
    }

    fn draw_shadows(&self, vp: &Mat4, shadows: &[ShadowQuad]) {
        if shadows.is_empty() {
            return;
        }
        let gl = &self.gl;
        gl.use_program(Some(&self.shadow));
        um4(gl, &self.shadow_vp, vp);
        gl.enable(WebGl2RenderingContext::BLEND);
        gl.blend_func(WebGl2RenderingContext::ZERO, WebGl2RenderingContext::SRC_COLOR);
        gl.depth_mask(false);
        gl.enable(WebGl2RenderingContext::POLYGON_OFFSET_FILL);
        gl.polygon_offset(-2.0, -2.0);
        gl.bind_vertex_array(Some(&self.shadow_vao));
        for s in shadows {
            let mut data = [0.0f32; 20];
            let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
            for i in 0..4 {
                data[i * 5] = s.pts[i][0];
                data[i * 5 + 1] = s.pts[i][1];
                data[i * 5 + 2] = s.pts[i][2];
                data[i * 5 + 3] = uvs[i][0];
                data[i * 5 + 4] = uvs[i][1];
            }
            gl.bind_buffer(WebGl2RenderingContext::ARRAY_BUFFER, Some(&self.shadow_vbo));
            gl.buffer_data_with_u8_array(
                WebGl2RenderingContext::ARRAY_BUFFER,
                f32_bytes(&data),
                WebGl2RenderingContext::DYNAMIC_DRAW,
            );
            u1(gl, &self.shadow_strength, s.strength);
            u1(gl, &self.shadow_human, s.human);
            gl.draw_elements_with_i32(
                WebGl2RenderingContext::TRIANGLES,
                6,
                WebGl2RenderingContext::UNSIGNED_INT,
                0,
            );
        }
        gl.disable(WebGl2RenderingContext::POLYGON_OFFSET_FILL);
        gl.depth_mask(true);
        gl.disable(WebGl2RenderingContext::BLEND);
    }
}

fn draw_instanced(gl: &WebGl2RenderingContext, mesh: &Instanced, data: &[f32]) {
    let n = (data.len() / 8) as i32;
    if n <= 0 || mesh.count <= 0 {
        return;
    }
    gl.bind_buffer(WebGl2RenderingContext::ARRAY_BUFFER, Some(&mesh.instance));
    gl.buffer_data_with_u8_array(
        WebGl2RenderingContext::ARRAY_BUFFER,
        f32_bytes(data),
        WebGl2RenderingContext::DYNAMIC_DRAW,
    );
    gl.bind_vertex_array(Some(&mesh.vao));
    gl.draw_elements_instanced_with_i32(
        WebGl2RenderingContext::TRIANGLES,
        mesh.count,
        WebGl2RenderingContext::UNSIGNED_INT,
        0,
        n,
    );
}

fn draw_lit(gl: &WebGl2RenderingContext, loc: &LitLoc, mesh: &GpuMesh, model: &Mat4, hole: f32) {
    if mesh.count <= 0 {
        return;
    }
    um4(gl, &loc.model, model);
    u1(gl, &loc.hole, hole);
    gl.bind_vertex_array(Some(&mesh.vao));
    gl.draw_elements_with_i32(
        WebGl2RenderingContext::TRIANGLES,
        mesh.count,
        WebGl2RenderingContext::UNSIGNED_INT,
        0,
    );
}

fn push_kind(spruce: &mut Vec<f32>, broad: &mut Vec<f32>, inst: &[f32]) {
    let dst = if inst[5] >= 1.0 { broad } else { spruce };
    if dst.len() >= 8 * 4200 {
        return;
    }
    dst.extend_from_slice(inst);
}

fn lodge(
    inst: &[f32],
    cam: Vec3,
    near_s: &mut Vec<f32>,
    near_b: &mut Vec<f32>,
    mid_s: &mut Vec<f32>,
    mid_b: &mut Vec<f32>,
    grass: &mut Vec<f32>,
) {
    let kind = inst[5];
    let dx = inst[0] - cam.x;
    let dz = inst[2] - cam.z;
    let d2 = dx * dx + dz * dz;
    if kind >= 2.5 {
        if d2 < 36.0 * 36.0 && grass.len() < 8 * 640 {
            grass.extend_from_slice(inst);
        }
        return;
    }
    let close = d2 < 55.0 * 55.0;
    let dst = match (close, kind >= 1.0) {
        (true, false) => near_s,
        (true, true) => near_b,
        (false, false) => mid_s,
        (false, true) => mid_b,
    };
    if dst.len() >= 8 * 4200 {
        return;
    }
    dst.extend_from_slice(inst);
}

fn protected(cx: i32, cz: i32, focus: Vec2, yaw: f32) -> bool {
    let center = Vec2::new((cx as f32 + 0.5) * CHUNK, (cz as f32 + 0.5) * CHUNK);
    let to = center - focus;
    let dist = to.length();
    if dist < 48.0 {
        return true;
    }
    let fwd = Vec2::new(yaw.sin(), yaw.cos());
    fwd.dot(to / dist) > 0.02
}

fn build_chunk(gl: &WebGl2RenderingContext, shape: &Shape, cx: i32, cz: i32, tree_salt: i32) -> Result<Chunk, JsValue> {
    let origin_x = cx as f32 * CHUNK;
    let origin_z = cz as f32 * CHUNK;
    let step = CHUNK / RES as f32;
    let (h, n) = meshbuild::heights_and_normals(origin_x, origin_z, step, RES, shape);
    let data = meshbuild::grid_terrain(&h, &n, origin_x, origin_z, step, RES);
    let mesh = upload_mesh(gl, &data)?;
    Ok(Chunk {
        cx,
        cz,
        z0: shape.z0,
        z1: shape.z1,
        tree_salt,
        mesh,
        trees: chunk_trees(shape, cx, cz, tree_salt),
    })
}

fn build_far(gl: &WebGl2RenderingContext, shape: &Shape, focus: Vec2) -> Result<GpuMesh, JsValue> {
    let n = 42i32;
    let span = 1600.0;
    let step = span / n as f32;
    let origin_x = focus.x - span * 0.5;
    let origin_z = focus.y - span * 0.5;
    let (h, normals) = meshbuild::heights_and_normals(origin_x, origin_z, step, n, shape);
    let data = meshbuild::grid_terrain(&h, &normals, origin_x, origin_z, step, n);
    upload_mesh(gl, &data)
}

fn chunk_trees(shape: &Shape, cx: i32, cz: i32, salt: i32) -> Vec<f32> {
    let mut out = Vec::new();
    let zmid = (cz as f32 + 0.5) * CHUNK;
    let tries = if zmid < 6.0 {
        5
    } else if zmid < 170.0 {
        30
    } else {
        48
    };
    for i in 0..tries {
        let h1 = hash4(cx, cz, i, salt);
        let h2 = hash4(cx, cz, i + 50, salt + 3);
        let x = cx as f32 * CHUNK + h1 * CHUNK;
        let z = cz as f32 * CHUNK + h2 * CHUNK;
        if z.abs() < 11.0 && x.abs() < 760.0 {
            continue;
        }
        let clearance = if z < 40.0 { 6.2 } else { 3.4 };
        if z > 2.0 && z > shape.z0 && z < shape.z1 && terrain::dist_to_spine(x, z) < clearance {
            continue;
        }
        let mask = terrain::forest_mask(x, z, shape);
        let birch = z < 220.0 && z > -50.0 && h1 < 0.08 && terrain::dist_to_spine(x, z) > 12.0;
        let gate = if zmid < 50.0 {
            0.08 + h2 * 0.16
        } else if zmid < 220.0 {
            0.06 + h2 * 0.16
        } else {
            0.05 + h2 * 0.18
        };
        if !birch && mask < gate {
            continue;
        }
        let y = terrain::sample_height(x, z, shape);
        if y < terrain::WATER_Y - 0.3 {
            continue;
        }
        let kind = if birch || (z < 380.0 && h1 > 0.86) {
            2.0
        } else if h1 > 0.76 {
            1.0
        } else {
            0.0
        };
        let scale = if kind > 1.5 {
            0.85 + h2 * 0.45
        } else if kind > 0.5 {
            0.95 + h2 * 0.5
        } else {
            0.95 + h2 * 0.4
        };
        out.extend_from_slice(&[x, y, z, scale, h1 * std::f32::consts::TAU, kind, h2 * 20.0, 1.0]);
    }
    for i in 0..6 {
        let h1 = hash4(cx, cz, i + 80, salt + 4);
        let h2 = hash4(cx, cz, i + 90, salt + 6);
        let x = cx as f32 * CHUNK + h1 * CHUNK;
        let z = cz as f32 * CHUNK + h2 * CHUNK;
        if z.abs() < 6.2 && x.abs() < 720.0 {
            continue;
        }
        if z > 3.0 && z > shape.z0 && z < shape.z1 && terrain::dist_to_spine(x, z) < 1.8 {
            continue;
        }
        let y = terrain::sample_height(x, z, shape);
        if y < terrain::WATER_Y - 0.2 {
            continue;
        }
        let scale = 0.75 + h2 * 0.7;
        out.extend_from_slice(&[x, y, z, scale, h1 * std::f32::consts::TAU, 3.0, h2 * 12.0, 1.0]);
    }
    out
}

fn far_trees(shape: &Shape, focus: Vec2, salt: i32) -> Vec<f32> {
    let mut out = Vec::new();
    let step = 16.0;
    let min_r = 190.0;
    let max_r = 980.0;
    let x0 = ((focus.x - max_r) / step).floor() as i32;
    let x1 = ((focus.x + max_r) / step).ceil() as i32;
    let z0 = ((focus.y - max_r) / step).floor() as i32;
    let z1 = ((focus.y + max_r) / step).ceil() as i32;
    for iz in z0..=z1 {
        for ix in x0..=x1 {
            let h1 = hash4(ix, iz, 2, salt + 11);
            let h2 = hash4(ix, iz, 9, salt + 19);
            let x = ix as f32 * step + h1 * step;
            let z = iz as f32 * step + h2 * step;
            let d = Vec2::new(x, z).distance(focus);
            if d < min_r || d > max_r {
                continue;
            }
            let mask = terrain::forest_mask(x, z, shape);
            if mask < 0.16 + h2 * 0.22 {
                continue;
            }
            let y = terrain::sample_height(x, z, shape);
            if y < terrain::WATER_Y {
                continue;
            }
            let kind = if h1 > 0.82 { 1.0 } else { 0.0 };
            let scale = 1.2 + h2 * 0.75;
            if out.len() >= 8 * 5200 {
                return out;
            }
            out.extend_from_slice(&[x, y, z, scale, h2 * 6.0, kind, h1 * 15.0, 1.0]);
        }
    }
    out
}

fn hash4(a: i32, b: i32, c: i32, s: i32) -> f32 {
    let mut n = a.wrapping_mul(73856093) ^ b.wrapping_mul(19349663) ^ c.wrapping_mul(83492791) ^ s.wrapping_mul(265443576);
    n = n.wrapping_mul(1664525).wrapping_add(1013904223);
    (n as u32 as f32) / (u32::MAX as f32)
}

fn upload_mesh(gl: &WebGl2RenderingContext, data: &MeshData) -> Result<GpuMesh, JsValue> {
    let vao = gl.create_vertex_array().ok_or_else(|| JsValue::from_str("vao"))?;
    let vbo = gl.create_buffer().ok_or_else(|| JsValue::from_str("vbo"))?;
    let ibo = gl.create_buffer().ok_or_else(|| JsValue::from_str("ibo"))?;
    gl.bind_vertex_array(Some(&vao));
    gl.bind_buffer(WebGl2RenderingContext::ARRAY_BUFFER, Some(&vbo));
    gl.buffer_data_with_u8_array(
        WebGl2RenderingContext::ARRAY_BUFFER,
        f32_bytes(&data.verts),
        WebGl2RenderingContext::STATIC_DRAW,
    );
    let stride = 10 * 4;
    attrib(gl, 0, 3, stride, 0);
    attrib(gl, 1, 3, stride, 12);
    attrib(gl, 2, 4, stride, 24);
    gl.bind_buffer(WebGl2RenderingContext::ELEMENT_ARRAY_BUFFER, Some(&ibo));
    gl.buffer_data_with_u8_array(
        WebGl2RenderingContext::ELEMENT_ARRAY_BUFFER,
        u32_bytes(&data.idx),
        WebGl2RenderingContext::STATIC_DRAW,
    );
    gl.bind_vertex_array(None);
    Ok(GpuMesh {
        vao,
        vbo,
        ibo,
        count: data.idx.len() as i32,
    })
}

fn upload_instanced(gl: &WebGl2RenderingContext, data: &MeshData) -> Result<Instanced, JsValue> {
    if data.uv.len() != data.verts.len() / 10 * 2 {
        return Err(JsValue::from_str("uv"));
    }
    let mesh = upload_mesh(gl, data)?;
    let uv = gl.create_buffer().ok_or_else(|| JsValue::from_str("uv"))?;
    let instance = gl.create_buffer().ok_or_else(|| JsValue::from_str("inst"))?;
    gl.bind_vertex_array(Some(&mesh.vao));
    gl.bind_buffer(WebGl2RenderingContext::ARRAY_BUFFER, Some(&uv));
    gl.buffer_data_with_u8_array(
        WebGl2RenderingContext::ARRAY_BUFFER,
        f32_bytes(&data.uv),
        WebGl2RenderingContext::STATIC_DRAW,
    );
    attrib(gl, 5, 2, 8, 0);
    gl.bind_buffer(WebGl2RenderingContext::ARRAY_BUFFER, Some(&instance));
    let stride = 8 * 4;
    attrib(gl, 3, 4, stride, 0);
    attrib(gl, 4, 4, stride, 16);
    gl.vertex_attrib_divisor(3, 1);
    gl.vertex_attrib_divisor(4, 1);
    gl.bind_vertex_array(None);
    Ok(Instanced {
        vao: mesh.vao,
        _vbo: mesh.vbo,
        _ibo: mesh.ibo,
        _uv: uv,
        instance,
        count: mesh.count,
    })
}

fn upload_ground(gl: &WebGl2RenderingContext, kind: u8) -> Result<WebGlTexture, JsValue> {
    upload_rgba(
        gl,
        &meshbuild::ground_layer(kind),
        meshbuild::GROUND_LAYER,
        "ground",
        true,
    )
}

fn upload_foliage(gl: &WebGl2RenderingContext) -> Result<WebGlTexture, JsValue> {
    upload_rgba(gl, &meshbuild::foliage_rgba(), meshbuild::FOLIAGE_SIZE, "foliage", false)
}

fn bind_tex(gl: &WebGl2RenderingContext, tex: &WebGlTexture, loc: &Option<WebGlUniformLocation>, unit: u32) {
    gl.active_texture(WebGl2RenderingContext::TEXTURE0 + unit);
    gl.bind_texture(WebGl2RenderingContext::TEXTURE_2D, Some(tex));
    gl.uniform1i(loc.as_ref(), unit as i32);
}

fn upload_rgba(
    gl: &WebGl2RenderingContext,
    pixels: &[u8],
    size: i32,
    name: &str,
    repeat: bool,
) -> Result<WebGlTexture, JsValue> {
    let tex = gl.create_texture().ok_or_else(|| JsValue::from_str(name))?;
    gl.bind_texture(WebGl2RenderingContext::TEXTURE_2D, Some(&tex));
    gl.pixel_storei(WebGl2RenderingContext::UNPACK_ALIGNMENT, 1);
    gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
        WebGl2RenderingContext::TEXTURE_2D,
        0,
        WebGl2RenderingContext::RGBA as i32,
        size,
        size,
        0,
        WebGl2RenderingContext::RGBA,
        WebGl2RenderingContext::UNSIGNED_BYTE,
        Some(pixels),
    )?;
    gl.tex_parameteri(
        WebGl2RenderingContext::TEXTURE_2D,
        WebGl2RenderingContext::TEXTURE_MIN_FILTER,
        WebGl2RenderingContext::LINEAR_MIPMAP_LINEAR as i32,
    );
    gl.tex_parameteri(
        WebGl2RenderingContext::TEXTURE_2D,
        WebGl2RenderingContext::TEXTURE_MAG_FILTER,
        WebGl2RenderingContext::LINEAR as i32,
    );
    let wrap = if repeat {
        WebGl2RenderingContext::REPEAT
    } else {
        WebGl2RenderingContext::CLAMP_TO_EDGE
    };
    gl.tex_parameteri(WebGl2RenderingContext::TEXTURE_2D, WebGl2RenderingContext::TEXTURE_WRAP_S, wrap as i32);
    gl.tex_parameteri(WebGl2RenderingContext::TEXTURE_2D, WebGl2RenderingContext::TEXTURE_WRAP_T, wrap as i32);
    gl.generate_mipmap(WebGl2RenderingContext::TEXTURE_2D);
    gl.bind_texture(WebGl2RenderingContext::TEXTURE_2D, None);
    Ok(tex)
}

fn dynamic_buffer(
    gl: &WebGl2RenderingContext,
    attrs: &[(u32, i32, i32)],
    stride: i32,
) -> Result<(WebGlVertexArrayObject, WebGlBuffer), JsValue> {
    let vao = gl.create_vertex_array().ok_or_else(|| JsValue::from_str("vao"))?;
    let vbo = gl.create_buffer().ok_or_else(|| JsValue::from_str("vbo"))?;
    gl.bind_vertex_array(Some(&vao));
    gl.bind_buffer(WebGl2RenderingContext::ARRAY_BUFFER, Some(&vbo));
    for (loc, size, offset) in attrs {
        attrib(gl, *loc, *size, stride, *offset);
    }
    gl.bind_vertex_array(None);
    Ok((vao, vbo))
}

fn attrib(gl: &WebGl2RenderingContext, loc: u32, size: i32, stride: i32, offset: i32) {
    gl.enable_vertex_attrib_array(loc);
    gl.vertex_attrib_pointer_with_i32(loc, size, WebGl2RenderingContext::FLOAT, false, stride, offset);
}

fn drop_mesh(gl: &WebGl2RenderingContext, mesh: &GpuMesh) {
    gl.delete_buffer(Some(&mesh.vbo));
    gl.delete_buffer(Some(&mesh.ibo));
    gl.delete_vertex_array(Some(&mesh.vao));
}

fn u1(gl: &WebGl2RenderingContext, loc: &Option<WebGlUniformLocation>, v: f32) {
    gl.uniform1f(loc.as_ref(), v);
}
fn u3(gl: &WebGl2RenderingContext, loc: &Option<WebGlUniformLocation>, v: Vec3) {
    gl.uniform3f(loc.as_ref(), v.x, v.y, v.z);
}
fn u3a(gl: &WebGl2RenderingContext, loc: &Option<WebGlUniformLocation>, v: [f32; 3]) {
    gl.uniform3f(loc.as_ref(), v[0], v[1], v[2]);
}
fn um4(gl: &WebGl2RenderingContext, loc: &Option<WebGlUniformLocation>, m: &Mat4) {
    gl.uniform_matrix4fv_with_f32_array(loc.as_ref(), false, &m.to_cols_array());
}

fn f32_bytes(data: &[f32]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, std::mem::size_of_val(data)) }
}
fn u32_bytes(data: &[u32]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, std::mem::size_of_val(data)) }
}

fn loc(gl: &WebGl2RenderingContext, prog: &WebGlProgram, name: &str) -> Option<WebGlUniformLocation> {
    gl.get_uniform_location(prog, name)
}

fn program(gl: &WebGl2RenderingContext, vs: &str, fs: &str) -> Result<WebGlProgram, JsValue> {
    let make = |ty: u32, src: &str| -> Result<web_sys::WebGlShader, JsValue> {
        let shader = gl.create_shader(ty).ok_or_else(|| JsValue::from_str("shader"))?;
        gl.shader_source(&shader, src);
        gl.compile_shader(&shader);
        let ok = gl.get_shader_parameter(&shader, WebGl2RenderingContext::COMPILE_STATUS).as_bool().unwrap_or(false);
        if !ok {
            let log = gl.get_shader_info_log(&shader).unwrap_or_default();
            return Err(JsValue::from_str(&format!("shader: {log}")));
        }
        Ok(shader)
    };
    let vs = make(WebGl2RenderingContext::VERTEX_SHADER, vs)?;
    let fs = make(WebGl2RenderingContext::FRAGMENT_SHADER, fs)?;
    let prog = gl.create_program().ok_or_else(|| JsValue::from_str("program"))?;
    gl.attach_shader(&prog, &vs);
    gl.attach_shader(&prog, &fs);
    // Locations are fixed so the mesh layout does not depend on the linker.
    for (name, loc) in [
        ("a_pos", 0),
        ("a_nrm", 1),
        ("a_size", 1),
        ("a_uv", 1),
        ("a_col", 2),
        ("a_i0", 3),
        ("a_i1", 4),
        ("a_tuv", 5),
    ] {
        gl.bind_attrib_location(&prog, loc, name);
    }
    gl.link_program(&prog);
    let ok = gl.get_program_parameter(&prog, WebGl2RenderingContext::LINK_STATUS).as_bool().unwrap_or(false);
    if !ok {
        let log = gl.get_program_info_log(&prog).unwrap_or_default();
        return Err(JsValue::from_str(&format!("link: {log}")));
    }
    Ok(prog)
}

const PRE: &str = "#version 300 es\nprecision highp float;\n";

fn common_glsl() -> &'static str {
    r#"
uniform vec3 u_cam;
uniform vec3 u_sunDir;
uniform vec3 u_sunColor;
uniform vec3 u_skyAmb;
uniform vec3 u_groundAmb;
uniform vec3 u_fogColor;
uniform float u_fogDensity;
uniform float u_time;
uniform vec2 u_res;
uniform vec3 u_firePos;
uniform float u_fire;
uniform vec3 u_headA;
uniform vec3 u_headB;
uniform vec3 u_headDir;
uniform float u_head;

float hash21(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}
float vnoise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = hash21(i);
    float b = hash21(i + vec2(1.0, 0.0));
    float c = hash21(i + vec2(0.0, 1.0));
    float d = hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}
float fbm(vec2 p) {
    float a = 0.0;
    float w = 0.5;
    for (int i = 0; i < 4; i++) {
        a += vnoise(p) * w;
        p *= 2.02;
        w *= 0.5;
    }
    return a;
}
float fogAmt(vec3 world, float dist) {
    float banks = fbm(world.xz * 0.008 + vec2(u_time * 0.006, 0.0));
    float valley = exp(-max(world.y - 3.2, 0.0) * 0.05);
    float dens = u_fogDensity * mix(0.6, 1.55, banks) * mix(0.7, 1.65, valley);
    return clamp(1.0 - exp(-dens * dist), 0.0, 1.0);
}
vec3 lamp(vec3 world, vec3 n, vec3 pos) {
    vec3 L = world - pos;
    float dist = length(L);
    vec3 ld = L / max(dist, 0.001);
    float cone = smoothstep(0.62, 0.97, dot(ld, normalize(u_headDir)));
    float nd = max(dot(n, -ld), 0.0);
    float att = u_head * cone * 34.0 / (1.0 + dist * dist * 0.028);
    return vec3(1.0, 0.91, 0.72) * nd * att;
}
vec3 shadeLight(vec3 albedo, vec3 nrm, vec3 world) {
    vec3 view = normalize(u_cam - world);
    vec3 n = nrm;
    if (dot(n, view) < 0.0) n = -n;
    vec3 sun = normalize(u_sunDir);
    float ndl = clamp(dot(n, sun), 0.0, 1.0) * 0.78 + 0.22;
    ndl = pow(clamp(ndl, 0.0, 1.0), 1.15);
    vec3 amb = mix(u_groundAmb, u_skyAmb, clamp(n.y * 0.5 + 0.5, 0.0, 1.0));
    vec3 col = albedo * (amb + u_sunColor * ndl);
    if (u_fire > 0.01) {
        vec3 L = u_firePos - world;
        float dist = length(L);
        L /= max(dist, 0.001);
        float att = u_fire * 7.5 / (1.0 + dist * dist * 0.075);
        col += albedo * vec3(1.0, 0.45, 0.16) * max(dot(n, L), 0.0) * att;
    }
    if (u_head > 0.01) {
        col += albedo * lamp(world, n, u_headA);
        col += albedo * lamp(world, n, u_headB);
    }
    return col;
}
vec3 applyFog(vec3 col, vec3 world, float dist) {
    float f = fogAmt(world, dist);
    vec3 view = normalize(u_cam - world);
    float sun = pow(clamp(dot(view, normalize(u_sunDir)), 0.0, 1.0), 5.0);
    vec3 fogCol = mix(u_fogColor, u_sunColor * 0.9, sun * 0.62);
    return mix(col, fogCol, f);
}
vec3 grade(vec3 c) {
    c = max(c, vec3(0.0));
    c = c * (2.51 * c + 0.03) / (c * (2.43 * c + 0.59) + 0.14);
    float luma = dot(c, vec3(0.2126, 0.7152, 0.0722));
    c *= mix(vec3(0.97, 0.99, 1.02), vec3(1.03, 1.0, 0.96), smoothstep(0.12, 0.62, luma));
    vec2 uv = gl_FragCoord.xy / max(u_res, vec2(1.0));
    float vig = dot((uv - 0.5) * vec2(0.9, 1.05), (uv - 0.5) * vec2(0.9, 1.05));
    c *= mix(1.0, 0.82, smoothstep(0.5, 1.15, vig));
    c += (hash21(gl_FragCoord.xy) - 0.5) * 0.014;
    return clamp(c, 0.0, 1.0);
}
"#
}

fn lit_program(gl: &WebGl2RenderingContext) -> Result<(WebGlProgram, LitLoc), JsValue> {
    let vs = format!(
        "{PRE}{}",
        r#"
uniform mat4 u_vp;
uniform mat4 u_model;
in vec3 a_pos;
in vec3 a_nrm;
in vec4 a_col;
out vec3 v_world;
out vec3 v_nrm;
out vec4 v_col;
void main() {
    vec4 w = u_model * vec4(a_pos, 1.0);
    v_world = w.xyz;
    v_nrm = mat3(u_model) * a_nrm;
    v_col = a_col;
    gl_Position = u_vp * w;
}
"#
    );
    let fs = format!(
        "{PRE}{}{}",
        common_glsl(),
        r#"
uniform float u_z0;
uniform float u_z1;
uniform vec2 u_lake;
uniform float u_lakeR;
uniform float u_hole;
uniform sampler2D u_grass;
uniform sampler2D u_duff;
uniform sampler2D u_dirt;
uniform sampler2D u_asphaltTex;
in vec3 v_world;
in vec3 v_nrm;
in vec4 v_col;
out vec4 fragColor;
float spineX(float z) {
    float x = sin(z * 0.011) * 7.0;
    if (z >= 280.0) {
        float t = z - 280.0;
        x += sin(t * 0.0065) * 18.0 + sin(t * 0.017) * 6.0;
    }
    return x;
}
void main() {
    if (u_hole > 1.0 && distance(v_world.xz, u_cam.xz) < u_hole) discard;
    vec3 n = normalize(v_nrm);
    vec3 ng = n;
    float mat = v_col.a;
    if (mat > 2.5 && mat < 3.5) {
        float ld = distance(v_world.xz, u_lake);
        float edge = smoothstep(u_lakeR + 4.0, u_lakeR - 8.0, ld);
        if (edge < 0.02) discard;
        vec3 view = normalize(u_cam - v_world);
        float fres = pow(1.0 - max(dot(n, view), 0.0), 3.0);
        float rip = vnoise(v_world.xz * 0.35 + vec2(u_time * 0.04, u_time * 0.02));
        vec3 water = mix(vec3(0.06, 0.14, 0.15), u_fogColor, fres);
        water += rip * 0.03;
        float spec = pow(max(dot(reflect(-normalize(u_sunDir), n), view), 0.0), 70.0);
        water += u_sunColor * spec * 0.35;
        float dist = distance(v_world, u_cam);
        water = applyFog(water, v_world, dist);
        fragColor = vec4(grade(water), mix(0.55, 0.88, fres) * edge);
        return;
    }
    if (mat > 1.5 && mat < 2.5) {
        float dist = distance(v_world, u_cam);
        vec3 col = applyFog(v_col.rgb, v_world, dist);
        fragColor = vec4(grade(col), 1.0);
        return;
    }
    vec3 albedo = v_col.rgb;
    float roadF = 0.0;
    float wet = 0.0;
    if (mat < 0.5) {
        float roadDist = abs(v_world.z);
        float roadSpan = 1.0 - smoothstep(640.0, 780.0, abs(v_world.x));
        float asphalt = (1.0 - smoothstep(3.35, 4.45, roadDist)) * roadSpan;
        float shoulder = (1.0 - smoothstep(4.05, 5.7, roadDist)) * (1.0 - asphalt) * roadSpan;
        float path = 0.0;
        if (v_world.z > 3.5 && v_world.z > u_z0 && v_world.z < u_z1) {
            float d = abs(v_world.x - spineX(v_world.z));
            float w = mix(3.8, 1.2, smoothstep(4.0, 32.0, v_world.z));
            path = 1.0 - smoothstep(w * 0.5, w, d);
            path *= 1.0 - asphalt;
        }
        float forest = smoothstep(9.0, 42.0, v_world.z);
        forest *= 0.45 + 0.55 * smoothstep(18.0, 140.0, v_world.z);
        forest *= (1.0 - asphalt) * (1.0 - path);
        float wAsph = asphalt;
        float wPath = max(path, shoulder * 0.85) * (1.0 - asphalt);
        float wDuff = forest * (1.0 - wAsph) * (1.0 - max(path, shoulder));
        float wGrass = max(0.0, 1.0 - wAsph - wPath - wDuff);
        float sum = max(wAsph + wPath + wDuff + wGrass, 0.001);
        vec3 gcol = texture(u_grass, v_world.xz * 0.52).rgb;
        vec3 dcol = texture(u_duff, v_world.xz * 0.68).rgb;
        vec3 pcol = texture(u_dirt, v_world.xz * 0.9).rgb * 0.72;
        vec3 acol = texture(u_asphaltTex, v_world.xz * 1.6).rgb;
        albedo = (gcol * wGrass + dcol * wDuff + pcol * wPath + acol * wAsph) / sum;
        float h0 = vnoise(v_world.xz * 1.5);
        float hx = vnoise(v_world.xz * 1.5 + vec2(0.45, 0.0));
        float hz = vnoise(v_world.xz * 1.5 + vec2(0.0, 0.45));
        n = normalize(ng + vec3(h0 - hx, 0.0, h0 - hz) * (0.12 * (1.0 - wAsph)));
        float macro = fbm(v_world.xz * 0.016);
        float grit = vnoise(v_world.xz * 2.4);
        albedo *= (0.86 + 0.22 * macro) * (0.94 + 0.1 * grit);
        float slope = 1.0 - clamp(ng.y, 0.0, 1.0);
        albedo = mix(albedo, vec3(0.40, 0.38, 0.34), smoothstep(0.36, 0.74, slope) * (1.0 - wAsph));
        float mouth = smoothstep(8.0, 1.6, abs(v_world.x)) * smoothstep(-0.2, 2.4, v_world.z);
        float edgeN = smoothstep(0.2, 0.02, abs(v_world.z - 3.2)) * (1.0 - mouth);
        float edgeS = smoothstep(0.2, 0.02, abs(v_world.z + 3.2));
        albedo = mix(albedo, vec3(0.88, 0.86, 0.78), max(edgeN, edgeS) * roadSpan);
        roadF = wAsph;
        wet = wDuff * 0.35 + shoulder * 0.15;
    }
    vec3 col = shadeLight(albedo, n, v_world);
    col *= mix(0.82, 1.0, smoothstep(0.12, 0.8, ng.y));
    if (wet > 0.45 && roadF < 0.2) {
        vec3 view = normalize(u_cam - v_world);
        vec3 r = reflect(-normalize(u_sunDir), n);
        col += u_sunColor * pow(max(dot(r, view), 0.0), 56.0) * wet * 0.07;
    }
    if (roadF > 0.35) {
        vec3 view = normalize(u_cam - v_world);
        float fres = pow(1.0 - max(dot(normalize(n), view), 0.0), 4.0);
        col = mix(col, u_fogColor * vec3(0.66, 0.7, 0.72), fres * 0.55 * roadF);
        vec3 r = reflect(-normalize(u_sunDir), normalize(n));
        col += u_sunColor * pow(max(dot(r, view), 0.0), 40.0) * 0.2 * roadF;
    }
    float dist = distance(v_world, u_cam);
    col = applyFog(col, v_world, dist);
    fragColor = vec4(grade(col), 1.0);
}
"#
    );
    let prog = program(gl, &vs, &fs)?;
    let l = LitLoc {
        vp: loc(gl, &prog, "u_vp"),
        model: loc(gl, &prog, "u_model"),
        cam: loc(gl, &prog, "u_cam"),
        sun: loc(gl, &prog, "u_sunDir"),
        sun_color: loc(gl, &prog, "u_sunColor"),
        sky: loc(gl, &prog, "u_skyAmb"),
        ground: loc(gl, &prog, "u_groundAmb"),
        fog: loc(gl, &prog, "u_fogColor"),
        fog_d: loc(gl, &prog, "u_fogDensity"),
        time: loc(gl, &prog, "u_time"),
        res: loc(gl, &prog, "u_res"),
        z0: loc(gl, &prog, "u_z0"),
        z1: loc(gl, &prog, "u_z1"),
        fire_pos: loc(gl, &prog, "u_firePos"),
        fire: loc(gl, &prog, "u_fire"),
        head_a: loc(gl, &prog, "u_headA"),
        head_b: loc(gl, &prog, "u_headB"),
        head_dir: loc(gl, &prog, "u_headDir"),
        head: loc(gl, &prog, "u_head"),
        lake: loc(gl, &prog, "u_lake"),
        lake_r: loc(gl, &prog, "u_lakeR"),
        hole: loc(gl, &prog, "u_hole"),
        grass_tex: loc(gl, &prog, "u_grass"),
        duff_tex: loc(gl, &prog, "u_duff"),
        dirt_tex: loc(gl, &prog, "u_dirt"),
        asphalt_tex: loc(gl, &prog, "u_asphaltTex"),
    };
    Ok((prog, l))
}

fn tree_program(gl: &WebGl2RenderingContext) -> Result<(WebGlProgram, TreeLoc), JsValue> {
    let vs = format!(
        "{PRE}{}",
        r#"
uniform mat4 u_vp;
uniform float u_time;
in vec3 a_pos;
in vec3 a_nrm;
in vec4 a_col;
in vec4 a_i0;
in vec4 a_i1;
in vec2 a_tuv;
out vec3 v_world;
out vec3 v_nrm;
out vec3 v_local;
out vec4 v_col;
out vec2 v_uv;
out float v_kind;
out float v_phase;
void main() {
    vec3 p = a_pos;
    float scale = max(a_i0.w, 0.01);
    float yaw = a_i1.x;
    float wind = sin(u_time * 0.85 + a_i1.z) * 0.0032 * p.y * p.y;
    if (a_i1.y > 2.5) wind = sin(u_time * 1.7 + a_i1.z) * 0.14 * p.y;
    p.x += wind;
    float c = cos(yaw);
    float s = sin(yaw);
    vec3 w;
    w.x = a_i0.x + (p.x * c - p.z * s) * scale;
    w.z = a_i0.z + (p.x * s + p.z * c) * scale;
    w.y = a_i0.y + p.y * scale;
    v_world = w;
    v_local = p;
    v_nrm = vec3(a_nrm.x * c - a_nrm.z * s, a_nrm.y, a_nrm.x * s + a_nrm.z * c);
    v_col = a_col;
    v_uv = a_tuv;
    v_kind = a_i1.y;
    v_phase = a_i1.z;
    gl_Position = u_vp * vec4(w, 1.0);
}
"#
    );
    let fs = format!(
        "{PRE}{}{}",
        common_glsl(),
        r#"
uniform float u_far;
uniform sampler2D u_foliage;
in vec3 v_world;
in vec3 v_nrm;
in vec3 v_local;
in vec4 v_col;
in vec2 v_uv;
in float v_kind;
in float v_phase;
out vec4 fragColor;
void main() {
    float dist = distance(v_world.xz, u_cam.xz);
    float fade = u_far > 0.5
        ? smoothstep(180.0, 250.0, dist) * (1.0 - smoothstep(860.0, 1100.0, dist))
        : (1.0 - smoothstep(190.0, 265.0, dist));
    if (fade < hash21(gl_FragCoord.xy)) discard;
    float card = step(4.5, v_col.a);
    float cover = 1.0;
    vec3 albedo = v_col.rgb;
    if (card > 0.5) {
        vec4 tex = texture(u_foliage, v_uv);
        if (tex.a < 0.32) discard;
        albedo = tex.rgb;
        cover = tex.a;
    }
    float trunk = step(v_col.g, v_col.r + 0.02) * (1.0 - card);
    if (v_kind < 2.5 && trunk > 0.5) {
        float stripe = smoothstep(0.16, 0.0, abs(fract(v_local.y * 1.7) - 0.5));
        albedo *= 0.72 + 0.28 * (1.0 - stripe);
        if (v_kind > 1.5) {
            albedo = vec3(0.82, 0.80, 0.72);
            float mark = step(0.93, hash21(floor(v_local.xy * vec2(4.0, 9.0))));
            albedo = mix(albedo, vec3(0.22, 0.18, 0.14), mark);
        }
    } else if (v_kind > 1.5 && v_kind < 2.5) {
        albedo = mix(albedo, vec3(0.78, 0.82, 0.42), 0.28);
    } else if (v_kind > 0.5 && v_kind < 1.5) {
        albedo *= vec3(1.04, 1.1, 0.9);
    }
    float vary = 0.88 + 0.2 * fract(sin(v_phase * 12.9898) * 43758.5453);
    albedo *= vary;
    if (u_far > 0.5) {
        albedo = mix(albedo, vec3(0.42, 0.50, 0.48), 0.1);
    }
    vec3 n = normalize(v_nrm);
    if (card > 0.5) {
        vec3 sph = normalize(vec3(v_local.x, 0.35 + v_local.y * 0.03, v_local.z));
        float round = v_uv.x > 0.5 && v_uv.y > 0.5 ? 0.22 : 0.62;
        n = normalize(mix(n, sph, round));
    }
    vec3 col = shadeLight(albedo, n, v_world);
    if (card > 0.5) {
        vec3 view = normalize(u_cam - v_world);
        float sss = pow(clamp(dot(view, -normalize(u_sunDir)), 0.0, 1.0), 1.6);
        col += albedo * u_sunColor * sss * 0.14;
    }
    float d3 = distance(v_world, u_cam);
    col = applyFog(col, v_world, d3);
    fragColor = vec4(grade(col), cover);
}
"#
    );
    let prog = program(gl, &vs, &fs)?;
    let l = TreeLoc {
        vp: loc(gl, &prog, "u_vp"),
        time: loc(gl, &prog, "u_time"),
        cam: loc(gl, &prog, "u_cam"),
        sun: loc(gl, &prog, "u_sunDir"),
        sun_color: loc(gl, &prog, "u_sunColor"),
        sky: loc(gl, &prog, "u_skyAmb"),
        ground: loc(gl, &prog, "u_groundAmb"),
        fog: loc(gl, &prog, "u_fogColor"),
        fog_d: loc(gl, &prog, "u_fogDensity"),
        res: loc(gl, &prog, "u_res"),
        fire_pos: loc(gl, &prog, "u_firePos"),
        fire: loc(gl, &prog, "u_fire"),
        head_a: loc(gl, &prog, "u_headA"),
        head_b: loc(gl, &prog, "u_headB"),
        head_dir: loc(gl, &prog, "u_headDir"),
        head: loc(gl, &prog, "u_head"),
        far: loc(gl, &prog, "u_far"),
        foliage: loc(gl, &prog, "u_foliage"),
    };
    Ok((prog, l))
}

fn sky_program(gl: &WebGl2RenderingContext) -> Result<(WebGlProgram, SkyLoc), JsValue> {
    let vs = format!(
        "{PRE}{}",
        r#"
void main() {
    vec2 p = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
    gl_Position = vec4(p, 0.999, 1.0);
}
"#
    );
    let fs = format!(
        "{PRE}{}",
        r#"
uniform vec3 u_fwd;
uniform vec3 u_right;
uniform vec3 u_up;
uniform float u_fov;
uniform vec2 u_res;
uniform vec3 u_sunDir;
uniform vec3 u_sunColor;
uniform vec3 u_top;
uniform vec3 u_horizon;
uniform float u_time;
uniform float u_night;
out vec4 fragColor;
float hash21(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}
float vnoise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float a = hash21(i);
    float b = hash21(i + vec2(1.0, 0.0));
    float c = hash21(i + vec2(0.0, 1.0));
    float d = hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}
void main() {
    vec2 uv = gl_FragCoord.xy / max(u_res, vec2(1.0));
    vec2 ndc = uv * 2.0 - 1.0;
    ndc.x *= u_res.x / max(u_res.y, 1.0);
    vec3 rd = normalize(u_fwd + u_right * ndc.x * u_fov + u_up * ndc.y * u_fov);
    float h = rd.y;
    float hor = exp(-max(h, 0.0) * 3.4);
    vec3 sky = mix(u_top, u_horizon, pow(hor, 1.15));
    sky = mix(sky, vec3(0.98, 0.55, 0.28), hor * hor * 0.28 * (1.0 - u_night));
    if (h < 0.0) sky = mix(u_horizon, u_horizon * 0.55, smoothstep(0.0, -0.35, h));
    float mu = dot(rd, normalize(u_sunDir));
    sky += u_sunColor * pow(max(mu, 0.0), 4.0) * 0.28;
    sky += u_sunColor * pow(max(mu, 0.0), 64.0) * 0.85;
    sky += u_sunColor * smoothstep(0.9992, 0.99985, mu) * 1.4;
    float moon = smoothstep(0.9994, 0.9999, dot(rd, normalize(-u_sunDir)));
    sky += vec3(0.75, 0.8, 0.9) * moon * u_night;
    if (u_night > 0.35 && h > 0.05) {
        vec3 cell = floor(rd * 220.0);
        float s = step(0.996, hash21(cell.xy + cell.z * 0.17));
        sky += vec3(s) * 0.55 * u_night * smoothstep(0.05, 0.45, h);
    }
    vec2 cuv = rd.xz / max(rd.y, 0.07) * 0.11 + vec2(u_time * 0.003, 0.2);
    float base = vnoise(cuv * 0.62);
    float ridge = 1.0 - abs(vnoise(cuv * 1.8 + 3.0) * 2.0 - 1.0);
    float puff = vnoise(cuv * 3.1 + 11.0);
    float cl = base * 0.62 + ridge * 0.48 + puff * 0.22;
    float cloud = smoothstep(0.36, 0.62, cl) * smoothstep(0.02, 0.18, rd.y);
    float bank = smoothstep(0.42, 0.7, vnoise(cuv * 0.85 + vec2(8.0, 2.0)));
    cloud = max(cloud, bank * 0.85 * smoothstep(0.04, 0.22, rd.y));
    vec3 lit = vec3(0.99, 0.97, 0.93);
    vec3 shade = mix(u_horizon, vec3(0.45, 0.48, 0.52), 0.45);
    vec3 cloudCol = mix(shade, lit, 0.25 + 0.75 * cloud);
    cloudCol *= 0.72 + 0.5 * max(mu, 0.0);
    sky = mix(sky, cloudCol, cloud * (1.0 - u_night * 0.8));
    sky = max(sky, vec3(0.0));
    sky = sky * (2.51 * sky + 0.03) / (sky * (2.43 * sky + 0.59) + 0.14);
    fragColor = vec4(sky, 1.0);
}
"#
    );
    let prog = program(gl, &vs, &fs)?;
    let l = SkyLoc {
        fwd: loc(gl, &prog, "u_fwd"),
        right: loc(gl, &prog, "u_right"),
        up: loc(gl, &prog, "u_up"),
        fov: loc(gl, &prog, "u_fov"),
        res: loc(gl, &prog, "u_res"),
        sun: loc(gl, &prog, "u_sunDir"),
        sun_color: loc(gl, &prog, "u_sunColor"),
        top: loc(gl, &prog, "u_top"),
        horizon: loc(gl, &prog, "u_horizon"),
        time: loc(gl, &prog, "u_time"),
        night: loc(gl, &prog, "u_night"),
    };
    Ok((prog, l))
}

fn point_program(gl: &WebGl2RenderingContext) -> Result<(WebGlProgram, Option<WebGlUniformLocation>), JsValue> {
    let vs = format!(
        "{PRE}{}",
        r#"
uniform mat4 u_vp;
in vec3 a_pos;
in float a_size;
in vec4 a_col;
out vec4 v_col;
void main() {
    gl_Position = u_vp * vec4(a_pos, 1.0);
    gl_PointSize = clamp(a_size / max(gl_Position.w, 0.2), 1.5, 64.0);
    v_col = a_col;
}
"#
    );
    let fs = format!(
        "{PRE}{}",
        r#"
in vec4 v_col;
out vec4 fragColor;
void main() {
    vec2 p = gl_PointCoord * 2.0 - 1.0;
    float r = dot(p, p);
    if (r > 1.0) discard;
    float a = exp(-r * 2.4) * v_col.a;
    fragColor = vec4(v_col.rgb * a, a);
}
"#
    );
    let prog = program(gl, &vs, &fs)?;
    let vp = loc(gl, &prog, "u_vp");
    Ok((prog, vp))
}

fn shadow_program(
    gl: &WebGl2RenderingContext,
) -> Result<(WebGlProgram, Option<WebGlUniformLocation>, Option<WebGlUniformLocation>, Option<WebGlUniformLocation>), JsValue> {
    let vs = format!(
        "{PRE}{}",
        r#"
uniform mat4 u_vp;
in vec3 a_pos;
in vec2 a_uv;
out vec2 v_uv;
void main() {
    v_uv = a_uv;
    gl_Position = u_vp * vec4(a_pos, 1.0);
}
"#
    );
    let fs = format!(
        "{PRE}{}",
        r#"
uniform float u_strength;
uniform float u_human;
in vec2 v_uv;
out vec4 fragColor;
void main() {
    float ell = smoothstep(1.0, 0.15, length((v_uv - 0.5) / vec2(0.48, 0.42)));
    float body = smoothstep(1.0, 0.12, length((v_uv - vec2(0.5, 0.40)) / vec2(0.22, 0.32)));
    float head = smoothstep(1.0, 0.15, length((v_uv - vec2(0.5, 0.78)) / vec2(0.12, 0.11)));
    float a = mix(ell, max(body, head), u_human) * u_strength;
    vec3 modc = mix(vec3(1.0), vec3(0.16, 0.14, 0.12), clamp(a, 0.0, 1.0));
    fragColor = vec4(modc, 1.0);
}
"#
    );
    let prog = program(gl, &vs, &fs)?;
    let vp = loc(gl, &prog, "u_vp");
    let strength = loc(gl, &prog, "u_strength");
    let human = loc(gl, &prog, "u_human");
    Ok((prog, vp, strength, human))
}
