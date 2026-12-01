//! Thin helpers over WebGL2.

use glam::{Mat4, Vec3};
use std::collections::HashMap;
use std::cell::RefCell;
use wasm_bindgen::JsValue;
use web_sys::{
    HtmlImageElement, WebGl2RenderingContext as Gl, WebGlBuffer, WebGlFramebuffer, WebGlProgram,
    WebGlRenderbuffer, WebGlTexture, WebGlUniformLocation, WebGlVertexArrayObject,
};

const UNITS: &[(&str, u32)] = &[
    ("u_gc", 0),
    ("u_gn", 1),
    ("u_bc", 2),
    ("u_lc", 3),
    ("u_ln", 4),
    ("u_bn", 5),
    ("u_shadow", 7),
    ("u_ic", 8),
    ("u_in", 9),
    ("u_depth", 10),
    ("u_color", 11),
    ("u_ao", 12),
];

pub struct Prog {
    pub p: WebGlProgram,
    locs: RefCell<HashMap<&'static str, Option<WebGlUniformLocation>>>,
}

impl Prog {
    pub fn new(gl: &Gl, name: &str, vs: &str, fs: &str) -> Result<Self, JsValue> {
        let p = program(gl, name, vs, fs)?;
        let prog = Self { p, locs: RefCell::new(HashMap::new()) };
        // Every sampler gets its own unit for good; unset samplers would all
        // share unit 0, and samplers of different types may not share a unit.
        gl.use_program(Some(&prog.p));
        for (n, u) in UNITS {
            if let Some(l) = prog.loc(gl, n) {
                gl.uniform1i(Some(&l), *u as i32);
            }
        }
        Ok(prog)
    }

    pub fn loc(&self, gl: &Gl, name: &'static str) -> Option<WebGlUniformLocation> {
        let mut m = self.locs.borrow_mut();
        m.entry(name).or_insert_with(|| gl.get_uniform_location(&self.p, name)).clone()
    }

    pub fn f1(&self, gl: &Gl, name: &'static str, v: f32) {
        gl.uniform1f(self.loc(gl, name).as_ref(), v);
    }
    pub fn f2(&self, gl: &Gl, name: &'static str, a: f32, b: f32) {
        gl.uniform2f(self.loc(gl, name).as_ref(), a, b);
    }
    pub fn f3(&self, gl: &Gl, name: &'static str, v: Vec3) {
        gl.uniform3f(self.loc(gl, name).as_ref(), v.x, v.y, v.z);
    }
    pub fn f3a(&self, gl: &Gl, name: &'static str, v: [f32; 3]) {
        gl.uniform3f(self.loc(gl, name).as_ref(), v[0], v[1], v[2]);
    }
    pub fn f4(&self, gl: &Gl, name: &'static str, v: [f32; 4]) {
        gl.uniform4f(self.loc(gl, name).as_ref(), v[0], v[1], v[2], v[3]);
    }
    pub fn f4v(&self, gl: &Gl, name: &'static str, v: &[f32]) {
        gl.uniform4fv_with_f32_array(self.loc(gl, name).as_ref(), v);
    }
    pub fn m4(&self, gl: &Gl, name: &'static str, m: &Mat4) {
        gl.uniform_matrix4fv_with_f32_array(self.loc(gl, name).as_ref(), false, &m.to_cols_array());
    }
    pub fn m4v(&self, gl: &Gl, name: &'static str, ms: &[Mat4]) {
        let mut v = Vec::with_capacity(ms.len() * 16);
        for m in ms {
            v.extend_from_slice(&m.to_cols_array());
        }
        gl.uniform_matrix4fv_with_f32_array(self.loc(gl, name).as_ref(), false, &v);
    }
    pub fn tex(&self, gl: &Gl, name: &'static str, target: u32, t: &WebGlTexture) {
        let unit = UNITS.iter().find(|(n, _)| *n == name).map(|(_, u)| *u).unwrap_or(15);
        gl.active_texture(Gl::TEXTURE0 + unit);
        gl.bind_texture(target, Some(t));
    }
}

fn program(gl: &Gl, name: &str, vs: &str, fs: &str) -> Result<WebGlProgram, JsValue> {
    let make = |ty: u32, src: &str| -> Result<web_sys::WebGlShader, JsValue> {
        let shader = gl.create_shader(ty).ok_or_else(|| JsValue::from_str("shader"))?;
        gl.shader_source(&shader, src);
        gl.compile_shader(&shader);
        let ok = gl.get_shader_parameter(&shader, Gl::COMPILE_STATUS).as_bool().unwrap_or(false);
        if !ok {
            let log = gl.get_shader_info_log(&shader).unwrap_or_default();
            web_sys::console::error_1(&JsValue::from_str(&numbered(src)));
            return Err(JsValue::from_str(&format!("{name} shader: {log}")));
        }
        Ok(shader)
    };
    let v = make(Gl::VERTEX_SHADER, vs)?;
    let f = make(Gl::FRAGMENT_SHADER, fs)?;
    let prog = gl.create_program().ok_or_else(|| JsValue::from_str("program"))?;
    gl.attach_shader(&prog, &v);
    gl.attach_shader(&prog, &f);
    for (n, l) in [
        ("a_pos", 0),
        ("a_nrm", 1),
        ("a_col", 2),
        ("a_uv", 3),
        ("a_i0", 4),
        ("a_i1", 5),
        ("a_x", 6),
        ("a_size", 1),
    ] {
        gl.bind_attrib_location(&prog, l, n);
    }
    gl.link_program(&prog);
    let ok = gl.get_program_parameter(&prog, Gl::LINK_STATUS).as_bool().unwrap_or(false);
    if !ok {
        let log = gl.get_program_info_log(&prog).unwrap_or_default();
        return Err(JsValue::from_str(&format!("{name} link: {log}")));
    }
    Ok(prog)
}

fn numbered(src: &str) -> String {
    src.lines().enumerate().map(|(i, l)| format!("{:4} {l}\n", i + 1)).collect()
}

pub struct Mesh {
    pub vao: WebGlVertexArrayObject,
    pub vbo: WebGlBuffer,
    pub ibo: WebGlBuffer,
    pub count: i32,
}

impl Mesh {
    pub fn drop_gl(&self, gl: &Gl) {
        gl.delete_buffer(Some(&self.vbo));
        gl.delete_buffer(Some(&self.ibo));
        gl.delete_vertex_array(Some(&self.vao));
    }

    pub fn draw(&self, gl: &Gl) {
        if self.count <= 0 {
            return;
        }
        gl.bind_vertex_array(Some(&self.vao));
        gl.draw_elements_with_i32(Gl::TRIANGLES, self.count, Gl::UNSIGNED_INT, 0);
    }
}

/// Upload a mesh of 10 floats per vertex: position, normal, colour + material.
pub fn mesh10(gl: &Gl, verts: &[f32], idx: &[u32]) -> Result<Mesh, JsValue> {
    let vao = gl.create_vertex_array().ok_or_else(|| JsValue::from_str("vao"))?;
    let vbo = gl.create_buffer().ok_or_else(|| JsValue::from_str("vbo"))?;
    let ibo = gl.create_buffer().ok_or_else(|| JsValue::from_str("ibo"))?;
    gl.bind_vertex_array(Some(&vao));
    gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&vbo));
    gl.buffer_data_with_u8_array(Gl::ARRAY_BUFFER, f32_bytes(verts), Gl::STATIC_DRAW);
    let stride = 40;
    attrib(gl, 0, 3, stride, 0);
    attrib(gl, 1, 3, stride, 12);
    attrib(gl, 2, 4, stride, 24);
    gl.bind_buffer(Gl::ELEMENT_ARRAY_BUFFER, Some(&ibo));
    gl.buffer_data_with_u8_array(Gl::ELEMENT_ARRAY_BUFFER, u32_bytes(idx), Gl::STATIC_DRAW);
    gl.bind_vertex_array(None);
    Ok(Mesh { vao, vbo, ibo, count: idx.len() as i32 })
}

pub fn attrib(gl: &Gl, loc: u32, size: i32, stride: i32, offset: i32) {
    gl.enable_vertex_attrib_array(loc);
    gl.vertex_attrib_pointer_with_i32(loc, size, Gl::FLOAT, false, stride, offset);
}

pub fn f32_bytes(data: &[f32]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, std::mem::size_of_val(data)) }
}

pub fn u32_bytes(data: &[u32]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, std::mem::size_of_val(data)) }
}

pub fn tex_params(gl: &Gl, target: u32, min: u32, mag: u32, wrap: u32) {
    gl.tex_parameteri(target, Gl::TEXTURE_MIN_FILTER, min as i32);
    gl.tex_parameteri(target, Gl::TEXTURE_MAG_FILTER, mag as i32);
    gl.tex_parameteri(target, Gl::TEXTURE_WRAP_S, wrap as i32);
    gl.tex_parameteri(target, Gl::TEXTURE_WRAP_T, wrap as i32);
}

fn levels(size: i32) -> i32 {
    (32 - (size.max(1) as u32).leading_zeros()) as i32
}

/// Build a texture array from same-sized images. Colour maps are sRGB; data maps are linear.
pub fn image_array(gl: &Gl, images: &[HtmlImageElement], srgb: bool, aniso: f32) -> Result<WebGlTexture, JsValue> {
    let tex = gl.create_texture().ok_or_else(|| JsValue::from_str("array"))?;
    gl.bind_texture(Gl::TEXTURE_2D_ARRAY, Some(&tex));
    let w = images.first().map(|i| i.natural_width() as i32).unwrap_or(1).max(1);
    let h = images.first().map(|i| i.natural_height() as i32).unwrap_or(1).max(1);
    let fmt = if srgb { Gl::SRGB8_ALPHA8 } else { Gl::RGBA8 };
    gl.tex_storage_3d(Gl::TEXTURE_2D_ARRAY, levels(w.max(h)), fmt, w, h, images.len().max(1) as i32);
    gl.pixel_storei(Gl::UNPACK_FLIP_Y_WEBGL, 0);
    gl.pixel_storei(Gl::UNPACK_PREMULTIPLY_ALPHA_WEBGL, 0);
    gl.pixel_storei(0x9243, 0); // UNPACK_COLORSPACE_CONVERSION_WEBGL = NONE
    for (i, img) in images.iter().enumerate() {
        gl.tex_sub_image_3d_with_html_image_element(
            Gl::TEXTURE_2D_ARRAY,
            0,
            0,
            0,
            i as i32,
            w,
            h,
            1,
            Gl::RGBA,
            Gl::UNSIGNED_BYTE,
            img,
        )?;
    }
    tex_params(gl, Gl::TEXTURE_2D_ARRAY, Gl::LINEAR_MIPMAP_LINEAR, Gl::LINEAR, Gl::REPEAT);
    if aniso > 1.0 {
        gl.tex_parameterf(Gl::TEXTURE_2D_ARRAY, 0x84FE, aniso);
    }
    gl.generate_mipmap(Gl::TEXTURE_2D_ARRAY);
    Ok(tex)
}

pub fn empty_array(gl: &Gl, w: i32, h: i32, layers: i32, fmt: u32, mips: bool) -> Result<WebGlTexture, JsValue> {
    let tex = gl.create_texture().ok_or_else(|| JsValue::from_str("array"))?;
    gl.bind_texture(Gl::TEXTURE_2D_ARRAY, Some(&tex));
    let lv = if mips { levels(w.max(h)) } else { 1 };
    gl.tex_storage_3d(Gl::TEXTURE_2D_ARRAY, lv, fmt, w, h, layers.max(1));
    let min = if mips { Gl::LINEAR_MIPMAP_LINEAR } else { Gl::LINEAR };
    tex_params(gl, Gl::TEXTURE_2D_ARRAY, min, Gl::LINEAR, Gl::CLAMP_TO_EDGE);
    Ok(tex)
}

pub fn tex2d(gl: &Gl, w: i32, h: i32, internal: u32, format: u32, ty: u32, filter: u32) -> Result<WebGlTexture, JsValue> {
    let tex = gl.create_texture().ok_or_else(|| JsValue::from_str("tex"))?;
    gl.bind_texture(Gl::TEXTURE_2D, Some(&tex));
    gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
        Gl::TEXTURE_2D,
        0,
        internal as i32,
        w,
        h,
        0,
        format,
        ty,
        None,
    )?;
    tex_params(gl, Gl::TEXTURE_2D, filter, filter, Gl::CLAMP_TO_EDGE);
    Ok(tex)
}

pub fn fbo(gl: &Gl) -> Result<WebGlFramebuffer, JsValue> {
    gl.create_framebuffer().ok_or_else(|| JsValue::from_str("fbo"))
}

pub fn renderbuffer(gl: &Gl, samples: i32, fmt: u32, w: i32, h: i32) -> Result<WebGlRenderbuffer, JsValue> {
    let rb = gl.create_renderbuffer().ok_or_else(|| JsValue::from_str("rb"))?;
    gl.bind_renderbuffer(Gl::RENDERBUFFER, Some(&rb));
    if samples > 1 {
        gl.renderbuffer_storage_multisample(Gl::RENDERBUFFER, samples, fmt, w, h);
    } else {
        gl.renderbuffer_storage(Gl::RENDERBUFFER, fmt, w, h);
    }
    Ok(rb)
}

pub fn check_fbo(gl: &Gl, what: &str) -> Result<(), JsValue> {
    let s = gl.check_framebuffer_status(Gl::FRAMEBUFFER);
    if s != Gl::FRAMEBUFFER_COMPLETE {
        return Err(JsValue::from_str(&format!("{what} framebuffer incomplete {s:#x}")));
    }
    Ok(())
}

pub fn draw_buffers(gl: &Gl, list: &[u32]) {
    let arr = js_sys::Array::new();
    for b in list {
        arr.push(&JsValue::from_f64(*b as f64));
    }
    gl.draw_buffers(&arr);
}
