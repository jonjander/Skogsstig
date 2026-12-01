//! One walk. The road is ordinary. The forest stops adding up later.

use crate::assets;
use crate::audio::Audio;
use crate::forest::{Inst, Palette};
use crate::meshbuild;
use crate::quality::{self, Controller};
use crate::render::{Frame, Renderer, ShadowQuad, Sprite};
use crate::terrain::{self, Fate, Shape, ARM_Z, CYCLE, WATER_Y};
use js_sys::ArrayBuffer;
use glam::{Mat3, Mat4, Vec2, Vec3};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    AddEventListenerOptions, Document, Event, HtmlButtonElement, HtmlCanvasElement, HtmlElement,
    KeyboardEvent, MouseEvent, TouchEvent, Window,
};

const EYE: f32 = 1.68;
const WALK: f32 = 2.6;
const SPRINT: f32 = 6.6;
const LOOK: f32 = 0.002;
const FOV: f32 = 1.15;
const NEAR: f32 = 0.08;
const FAR: f32 = 4200.0;

struct Keys {
    w: bool,
    a: bool,
    s: bool,
    d: bool,
    up: bool,
    down: bool,
    left: bool,
    right: bool,
    shift: bool,
    run: bool,
    dx: f32,
    dy: f32,
    stick_x: f32,
    stick_y: f32,
    /// How far past the rim the thumb has pushed; beyond a margin, it runs.
    stick_push: f32,
}

impl Keys {
    fn set(&mut self, key: &str, down: bool) {
        match key {
            "w" | "W" | "ArrowUp" => {
                if key == "ArrowUp" {
                    self.up = down;
                } else {
                    self.w = down;
                }
            }
            "s" | "S" | "ArrowDown" => {
                if key == "ArrowDown" {
                    self.down = down;
                } else {
                    self.s = down;
                }
            }
            "a" | "A" | "ArrowLeft" => {
                if key == "ArrowLeft" {
                    self.left = down;
                } else {
                    self.a = down;
                }
            }
            "d" | "D" | "ArrowRight" => {
                if key == "ArrowRight" {
                    self.right = down;
                } else {
                    self.d = down;
                }
            }
            "Shift" => self.shift = down,
            _ => {}
        }
    }

    fn forward(&self) -> f32 {
        (self.w || self.up) as u8 as f32 - (self.s || self.down) as u8 as f32
    }

    fn strafe(&self) -> f32 {
        (self.d || self.right) as u8 as f32 - (self.a || self.left) as u8 as f32
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Beat {
    Dormant,
    Promise(f32),
    Drink(f32),
    Black(f32),
    Wake(f32),
    Done,
}

struct Sim {
    shape: Shape,
    fate: Fate,
    x: f32,
    z: f32,
    yaw: f32,
    pitch: f32,
    time: f32,
    started: bool,
    still: bool,
    hide_ui: bool,
    hud: bool,
    demo: bool,
    turn: f32,
    bob: f32,
    intro_yaw: f32,
    car_x: f32,
    car_speed: f32,
    car_delay: f32,
    stage2_time: f32,
    lost_travel: f32,
    fire_amount: f32,
    beat: Beat,
    stranger_sign: f32,
    formed: bool,
    broken: bool,
    align: f32,
    watched: bool,
    watch_x: f32,
    watch_z: f32,
    quiet: f32,
    play_t: f32,
    speed: f32,
    locked: bool,
    touch: bool,
    walk: bool,
    no_shadow: bool,
    no_ao: bool,
    fast: bool,
    fixed: bool,
    run_t: f32,
    pal: Palette,
    frame_count: u32,
    manual: Option<f32>,
    quality_level: Option<usize>,
    show_fps: bool,
}

struct Fingers {
    stick: Option<i32>,
    look: Option<i32>,
    ox: f32,
    oy: f32,
    lx: f32,
    ly: f32,
}

struct Ui {
    title: HtmlElement,
    begin: HtmlButtonElement,
    sub: HtmlElement,
    hint: HtmlElement,
    phone: HtmlElement,
    fade: HtmlElement,
    debug: HtmlElement,
    stick: HtmlElement,
    knob: HtmlElement,
    run: HtmlButtonElement,
}

struct App {
    window: Window,
    document: Document,
    canvas: HtmlCanvasElement,
    sim: Sim,
    renderer: Renderer,
    audio: Option<Audio>,
    keys: Keys,
    ui: Ui,
    last: f64,
    fingers: Fingers,
    touch_ui: bool,
    sounds: Vec<(String, ArrayBuffer)>,
    frames: u32,
    pending: u32,
    quality: Controller,
    fps: Option<FpsMeter>,
    size: (i32, i32),
}

/// The hidden `?fps=1` readout.
struct FpsMeter {
    el: HtmlElement,
    frames: u32,
    time: f32,
}

pub fn start() {
    if let Err(err) = run() {
        report(&err);
    }
}

fn report(err: &JsValue) {
    web_sys::console::error_1(err);
    if let Some(window) = web_sys::window() {
        if let Some(doc) = window.document() {
            if let Some(fail) = doc.get_element_by_id("fail") {
                let _ = fail.remove_attribute("hidden");
                fail.set_text_content(Some("Spelet kunde inte starta."));
            }
        }
    }
}

fn now(window: &Window) -> f64 {
    window.performance().map(|p| p.now()).unwrap_or(0.0)
}

async fn pause(window: &Window, ms: i32) {
    let p = js_sys::Promise::new(&mut |res, _| {
        let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&res, ms);
    });
    let _ = wasm_bindgen_futures::JsFuture::from(p).await;
}

fn run() -> Result<(), JsValue> {
    let window = web_sys::window().ok_or_else(|| JsValue::from_str("window"))?;
    let document = window.document().ok_or_else(|| JsValue::from_str("document"))?;
    let canvas: HtmlCanvasElement = document
        .get_element_by_id("c")
        .ok_or_else(|| JsValue::from_str("canvas"))?
        .dyn_into()?;
    let gl = webgl2(&canvas)?;
    let search = window.location().search().unwrap_or_default();
    let demo_name = query(&search, "demo");
    let hide_ui = query(&search, "hideui").as_deref() == Some("1");
    let hud = query(&search, "hud").as_deref() == Some("1");
    let no_shadow = query(&search, "noshadow").as_deref() == Some("1");
    let fast = query(&search, "fast").as_deref() == Some("1");
    let mut sim = Sim::open(demo_name.as_deref(), hide_ui, hud, no_shadow, fast);
    if let Some(t) = query(&search, "t").and_then(|v| v.parse::<f32>().ok()) {
        sim.time = t.rem_euclid(1.0) * CYCLE;
    }
    sim.fixed = query(&search, "fixed").as_deref() == Some("1");
    let num = |k: &str| query(&search, k).and_then(|v| v.parse::<f32>().ok());
    if let (Some(x), Some(z)) = (num("x"), num("z")) {
        sim.place(x, z, num("yaw").unwrap_or(sim.yaw), num("pitch").unwrap_or(0.0), hide_ui);
    }
    sim.no_ao = query(&search, "noao").as_deref() == Some("1");
    sim.manual = query(&search, "manual").and_then(|v| v.parse::<f32>().ok()).filter(|v| *v > 0.0);
    sim.quality_level = query(&search, "q").and_then(|v| v.parse::<usize>().ok());
    sim.show_fps = query(&search, "fps").as_deref() == Some("1");
    let ui = Ui {
        title: html(&document, "title")?,
        begin: document
            .get_element_by_id("begin")
            .ok_or_else(|| JsValue::from_str("begin"))?
            .dyn_into()?,
        sub: html(&document, "sub")?,
        hint: html(&document, "hint")?,
        phone: html(&document, "phone")?,
        fade: html(&document, "fade")?,
        debug: html(&document, "debug")?,
        stick: html(&document, "stick")?,
        knob: html(&document, "knob")?,
        run: document
            .get_element_by_id("run")
            .ok_or_else(|| JsValue::from_str("run"))?
            .dyn_into()?,
    };
    ui.begin.set_text_content(Some("Skogen tätnar… 0 %"));
    ui.begin.set_disabled(true);
    if sim.started || hide_ui {
        let _ = ui.title.set_attribute("hidden", "");
    }
    wasm_bindgen_futures::spawn_local(async move {
        if let Err(err) = boot(window, document, canvas, gl, sim, ui).await {
            report(&err);
        }
    });
    Ok(())
}

async fn boot(
    window: Window,
    document: Document,
    canvas: HtmlCanvasElement,
    gl: web_sys::WebGl2RenderingContext,
    sim: Sim,
    ui: Ui,
) -> Result<(), JsValue> {
    let label = ui.begin.clone();
    let progress = move |p: f32| {
        label.set_text_content(Some(&format!("Skogen tätnar… {:.0} %", (p * 100.0).min(99.0))));
    };
    let t0 = now(&window);
    let loaded = assets::load(&progress).await?;
    let t1 = now(&window);
    ui.begin.set_text_content(Some("Skogen tätnar… 99 %"));
    pause(&window, 20).await;
    let focus = Vec2::new(sim.x, sim.z);
    let renderer = Renderer::new(gl, &sim.shape, focus, sim.tree_salt(), &loaded)?;
    let sounds = loaded.sounds;
    web_sys::console::log_1(&JsValue::from_str(&format!(
        "skogsstig: assets {:.0} ms, world {:.0} ms",
        t1 - t0,
        now(&window) - t1
    )));
    ui.begin.set_text_content(Some("Börja gå"));
    ui.begin.set_disabled(false);

    // Phones start a rung down and climb if the frame time allows; `?q=` pins a level.
    let quality_fixed = sim.quality_level.is_some() || sim.manual.is_some();
    let touch_start = window.navigator().max_touch_points() > 0;
    let quality_start = sim.quality_level.unwrap_or(if sim.manual.is_some() || !touch_start { quality::TOP } else { quality::TOP - 2 });
    let fps_el = if sim.show_fps {
        let el = html(&document, "fps").ok();
        if let Some(e) = &el {
            let _ = e.remove_attribute("hidden");
        }
        el
    } else {
        None
    };
    let app = Rc::new(RefCell::new(App {
        window: window.clone(),
        document: document.clone(),
        canvas: canvas.clone(),
        sim,
        renderer,
        audio: None,
        keys: Keys {
            w: false,
            a: false,
            s: false,
            d: false,
            up: false,
            down: false,
            left: false,
            right: false,
            shift: false,
            run: false,
            dx: 0.0,
            dy: 0.0,
            stick_x: 0.0,
            stick_y: 0.0,
            stick_push: 0.0,
        },
        ui,
        last: window.performance().map(|p| p.now()).unwrap_or(0.0),
        fingers: Fingers {
            stick: None,
            look: None,
            ox: 0.0,
            oy: 0.0,
            lx: 0.0,
            ly: 0.0,
        },
        touch_ui: window.navigator().max_touch_points() > 0,
        sounds,
        frames: 0,
        pending: 0,
        quality: Controller::new(
            quality_start,
            quality_fixed,
        ),
        fps: fps_el.map(|el| FpsMeter { el, frames: 0, time: 0.0 }),
        size: (0, 0),
    }));

    let key_down = app.clone();
    let on_down = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
        if matches!(ev.key().as_str(), "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight") {
            ev.prevent_default();
        }
        let mut app = key_down.borrow_mut();
        app.keys.shift = ev.shift_key();
        app.keys.set(&ev.key(), true);
    });
    window.add_event_listener_with_callback("keydown", on_down.as_ref().unchecked_ref())?;
    on_down.forget();

    let key_up = app.clone();
    let on_up = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
        let mut app = key_up.borrow_mut();
        app.keys.shift = ev.shift_key();
        app.keys.set(&ev.key(), false);
    });
    window.add_event_listener_with_callback("keyup", on_up.as_ref().unchecked_ref())?;
    on_up.forget();

    let mouse = app.clone();
    let on_mouse = Closure::<dyn FnMut(MouseEvent)>::new(move |ev: MouseEvent| {
        let mut app = mouse.borrow_mut();
        if app.document.pointer_lock_element().is_some() {
            app.keys.dx += ev.movement_x() as f32;
            app.keys.dy += ev.movement_y() as f32;
        }
    });
    window.add_event_listener_with_callback("mousemove", on_mouse.as_ref().unchecked_ref())?;
    on_mouse.forget();

    let begin = app.clone();
    let on_begin = Closure::<dyn FnMut()>::new(move || {
        let mut app = begin.borrow_mut();
        if app.sim.demo && app.sim.started {
            return;
        }
        app.sim.begin();
        let _ = app.ui.title.set_attribute("hidden", "");
        if !app.touch_ui {
            let _ = app.canvas.request_pointer_lock();
        }
        if app.audio.is_none() {
            app.audio = Audio::start(&app.sounds).ok();
        }
    });
    app.borrow().ui.begin.add_event_listener_with_callback("click", on_begin.as_ref().unchecked_ref())?;
    on_begin.forget();

    let click = app.clone();
    let on_click = Closure::<dyn FnMut()>::new(move || {
        let mut app = click.borrow_mut();
        if !app.sim.started || app.sim.demo {
            return;
        }
        if !app.touch_ui {
            let _ = app.canvas.request_pointer_lock();
        }
        if app.audio.is_none() {
            app.audio = Audio::start(&app.sounds).ok();
        }
    });
    canvas.add_event_listener_with_callback("click", on_click.as_ref().unchecked_ref())?;
    on_click.forget();

    let opts = AddEventListenerOptions::new();
    opts.set_passive(false);
    let touch_start = app.clone();
    let on_touch_start = Closure::<dyn FnMut(TouchEvent)>::new(move |ev: TouchEvent| {
        touch_start.borrow_mut().on_touch_start(&ev);
    });
    window.add_event_listener_with_callback_and_add_event_listener_options(
        "touchstart",
        on_touch_start.as_ref().unchecked_ref(),
        &opts,
    )?;
    on_touch_start.forget();

    let touch_move = app.clone();
    let on_touch_move = Closure::<dyn FnMut(TouchEvent)>::new(move |ev: TouchEvent| {
        touch_move.borrow_mut().on_touch_move(&ev);
    });
    window.add_event_listener_with_callback_and_add_event_listener_options(
        "touchmove",
        on_touch_move.as_ref().unchecked_ref(),
        &opts,
    )?;
    on_touch_move.forget();

    let touch_end = app.clone();
    let on_touch_end = Closure::<dyn FnMut(TouchEvent)>::new(move |ev: TouchEvent| {
        touch_end.borrow_mut().on_touch_end(&ev);
    });
    window.add_event_listener_with_callback("touchend", on_touch_end.as_ref().unchecked_ref())?;
    on_touch_end.forget();
    let touch_cancel = app.clone();
    let on_touch_cancel = Closure::<dyn FnMut(TouchEvent)>::new(move |ev: TouchEvent| {
        touch_cancel.borrow_mut().on_touch_end(&ev);
    });
    window.add_event_listener_with_callback("touchcancel", on_touch_cancel.as_ref().unchecked_ref())?;
    on_touch_cancel.forget();

    let menu = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
        ev.prevent_default();
    });
    window.add_event_listener_with_callback("contextmenu", menu.as_ref().unchecked_ref())?;
    window.add_event_listener_with_callback("gesturestart", menu.as_ref().unchecked_ref())?;
    menu.forget();

    let run_el = app.borrow().ui.run.clone();
    let run_down = app.clone();
    let on_run_down = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
        ev.prevent_default();
        let mut app = run_down.borrow_mut();
        app.touch_ui = true;
        app.keys.run = true;
    });
    run_el.add_event_listener_with_callback_and_add_event_listener_options(
        "touchstart",
        on_run_down.as_ref().unchecked_ref(),
        &opts,
    )?;
    run_el.add_event_listener_with_callback("mousedown", on_run_down.as_ref().unchecked_ref())?;
    on_run_down.forget();
    let run_up = app.clone();
    let on_run_up = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        run_up.borrow_mut().keys.run = false;
    });
    run_el.add_event_listener_with_callback("touchend", on_run_up.as_ref().unchecked_ref())?;
    run_el.add_event_listener_with_callback("touchcancel", on_run_up.as_ref().unchecked_ref())?;
    run_el.add_event_listener_with_callback("mouseup", on_run_up.as_ref().unchecked_ref())?;
    run_el.add_event_listener_with_callback("mouseleave", on_run_up.as_ref().unchecked_ref())?;
    window.add_event_listener_with_callback("mouseup", on_run_up.as_ref().unchecked_ref())?;
    on_run_up.forget();

    if app.borrow().sim.manual.is_some() {
        // Recording mode: one fixed step per call, so slow software GL still gives smooth video.
        let step_app = app.clone();
        let step = Closure::<dyn FnMut()>::new(move || {
            step_app.borrow_mut().pending += 1;
        });
        js_sys::Reflect::set(&window, &JsValue::from_str("__step"), step.as_ref())?;
        step.forget();
    }

    let f: Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>> = Rc::new(RefCell::new(None));
    let g = f.clone();
    let loop_app = app.clone();
    *g.borrow_mut() = Some(Closure::<dyn FnMut(f64)>::new(move |now: f64| {
        {
            let mut a = loop_app.borrow_mut();
            if a.sim.manual.is_none() || a.pending > 0 || a.frames < 4 {
                a.frame(now);
            }
        }
        let _ = loop_app
            .borrow()
            .window
            .request_animation_frame(f.borrow().as_ref().unwrap().as_ref().unchecked_ref());
    }));
    app.borrow().window.request_animation_frame(g.borrow().as_ref().unwrap().as_ref().unchecked_ref())?;
    Ok(())
}

impl App {
    fn frame(&mut self, now: f64) {
        let mut dt = ((now - self.last) / 1000.0) as f32;
        self.last = now;
        if !(dt.is_finite()) || dt < 0.0 {
            dt = 0.0;
        }
        if self.frames > 4 && self.sim.started {
            if self.quality.sample(dt) {
                let q = self.quality.quality();
                web_sys::console::log_1(&JsValue::from_str(&format!(
                    "skogsstig quality {} (scale {:.2}, cascades {}, plants {:.2})",
                    self.quality.level, q.scale, q.cascades, q.plants
                )));
            }
        }
        if let Some(m) = self.fps.as_mut() {
            m.frames += 1;
            m.time += dt;
            if m.time >= 0.5 {
                let q = self.quality.quality();
                m.el.set_text_content(Some(&format!(
                    "{:.0} fps · {:.1} ms · q{} · {:.0} %",
                    m.frames as f32 / m.time,
                    self.quality.ms,
                    self.quality.level,
                    q.scale * 100.0
                )));
                m.frames = 0;
                m.time = 0.0;
            }
        }
        let cap = if self.sim.fast { 0.08 } else { 0.05 };
        dt = dt.min(cap);
        if self.sim.fixed {
            dt = 1.0 / 30.0;
        }
        if let Some(fps) = self.sim.manual {
            dt = if self.frames < 4 { 0.0 } else { 1.0 / fps };
            self.pending = self.pending.saturating_sub(1);
        }
        if self.sim.still {
            dt = 0.0;
        }
        self.sim.touch = self.touch_ui;
        let (w, h) = viewport(&self.canvas, &self.window);
        // Assigning the canvas size, even unchanged, reallocates the drawing buffer.
        if self.size != (w, h) {
            self.canvas.set_width(w as u32);
            self.canvas.set_height(h as u32);
            self.size = (w, h);
        }
        let locked = self.document.pointer_lock_element().is_some();
        self.sim.update(dt, &self.keys, locked);
        self.keys.dx = 0.0;
        self.keys.dy = 0.0;
        let aspect = w as f32 / h.max(1) as f32;
        let mut built = self.sim.built(aspect);
        built.frame.quality = self.quality.quality();
        self.paint_ui(&built, locked);
        if let Some(audio) = self.audio.as_mut() {
            audio.update(
                dt,
                built.speed,
                built.surface,
                built.car_dist,
                built.car_on,
                built.fire_dist,
                built.frame.fire,
                built.birds,
            );
        }
        if let Err(err) = self.renderer.render(&self.sim.shape, &built.frame, w, h) {
            if self.frames < 3 {
                report(&err);
            }
        }
        self.frames += 1;
        let _ = js_sys::Reflect::set(&self.window, &JsValue::from_str("__frameNo"), &JsValue::from_f64(self.frames as f64));
        if self.frames == 4 {
            let _ = js_sys::Reflect::set(&self.window, &JsValue::from_str("__ready"), &JsValue::TRUE);
        }
    }

    fn paint_ui(&self, built: &Built, locked: bool) {
        let ui = &self.ui;
        if self.sim.hide_ui {
            ui.sub.set_text_content(Some(""));
            ui.hint.set_text_content(Some(""));
            let _ = ui.phone.set_attribute("hidden", "");
            let _ = ui.debug.set_attribute("hidden", "");
            let _ = ui.fade.style().set_property("opacity", "0");
            let _ = ui.stick.set_attribute("hidden", "");
            let _ = ui.run.set_attribute("hidden", "");
            return;
        }
        if self.touch_ui && self.sim.started {
            let _ = ui.run.remove_attribute("hidden");
            if self.keys.run {
                let _ = ui.run.set_attribute("data-held", "");
            } else {
                let _ = ui.run.remove_attribute("data-held");
            }
            if self.fingers.stick.is_none() {
                let _ = ui.stick.set_attribute("hidden", "");
            }
        } else {
            let _ = ui.stick.set_attribute("hidden", "");
            let _ = ui.run.set_attribute("hidden", "");
        }
        ui.sub.set_text_content(Some(&built.line));
        let _ = ui.sub.style().set_property("opacity", &format!("{:.3}", built.line_opacity));
        ui.hint.set_text_content(Some(&built.hint));
        let _ = ui.hint.style().set_property("opacity", &format!("{:.3}", built.hint_opacity));
        if built.phone {
            let _ = ui.phone.remove_attribute("hidden");
        } else {
            let _ = ui.phone.set_attribute("hidden", "");
        }
        let _ = ui.fade.style().set_property("opacity", &format!("{:.3}", built.fade));
        if self.sim.hud {
            let _ = ui.debug.remove_attribute("hidden");
            ui.debug.set_text_content(Some(&format!(
                "{:.0} {:.0} · steg {} · {:.0} m från stigen{}",
                self.sim.x,
                self.sim.z,
                self.sim.fate.stage,
                terrain::dist_to_spine(self.sim.x, self.sim.z),
                if locked { "" } else { " · olåst" }
            )));
        }
    }

    fn on_canvas(&self, ev: &TouchEvent) -> bool {
        ev.target()
            .and_then(|t| t.dyn_into::<HtmlCanvasElement>().ok())
            .is_some()
    }

    fn on_touch_start(&mut self, ev: &TouchEvent) {
        self.touch_ui = true;
        if !self.sim.started || !self.on_canvas(ev) {
            return;
        }
        ev.prevent_default();
        let w = self.canvas.client_width().max(1) as f32;
        let list = ev.changed_touches();
        for i in 0..list.length() {
            let Some(t) = list.get(i) else { continue };
            let id = t.identifier();
            let x = t.client_x() as f32;
            let y = t.client_y() as f32;
            if x < w * 0.48 && self.fingers.stick.is_none() {
                self.fingers.stick = Some(id);
                self.fingers.ox = x;
                self.fingers.oy = y;
                self.place_stick(x, y);
                self.apply_stick(x, y);
            } else if self.fingers.look.is_none() {
                self.fingers.look = Some(id);
                self.fingers.lx = x;
                self.fingers.ly = y;
            }
        }
    }

    fn on_touch_move(&mut self, ev: &TouchEvent) {
        if self.fingers.stick.is_none() && self.fingers.look.is_none() {
            return;
        }
        ev.prevent_default();
        let list = ev.changed_touches();
        for i in 0..list.length() {
            let Some(t) = list.get(i) else { continue };
            let id = t.identifier();
            let x = t.client_x() as f32;
            let y = t.client_y() as f32;
            if self.fingers.stick == Some(id) {
                self.apply_stick(x, y);
            } else if self.fingers.look == Some(id) {
                self.keys.dx += x - self.fingers.lx;
                self.keys.dy += y - self.fingers.ly;
                self.fingers.lx = x;
                self.fingers.ly = y;
            }
        }
    }

    fn on_touch_end(&mut self, ev: &TouchEvent) {
        let list = ev.changed_touches();
        for i in 0..list.length() {
            let Some(t) = list.get(i) else { continue };
            let id = t.identifier();
            if self.fingers.stick == Some(id) {
                self.fingers.stick = None;
                self.keys.stick_x = 0.0;
                self.keys.stick_y = 0.0;
                self.keys.stick_push = 0.0;
                let _ = self.ui.stick.set_attribute("hidden", "");
                let _ = self.ui.knob.style().set_property("transform", "translate(0px, 0px)");
            }
            if self.fingers.look == Some(id) {
                self.fingers.look = None;
            }
        }
    }

    fn place_stick(&self, x: f32, y: f32) {
        let _ = self.ui.stick.style().set_property("left", &format!("{x:.1}px"));
        let _ = self.ui.stick.style().set_property("top", &format!("{y:.1}px"));
        let _ = self.ui.stick.remove_attribute("hidden");
    }

    fn apply_stick(&mut self, x: f32, y: f32) {
        let dx = x - self.fingers.ox;
        let dy = y - self.fingers.oy;
        let rad = 64.0;
        let mut vx = dx / rad;
        let mut vy = -dy / rad;
        let len = vx.hypot(vy);
        self.keys.stick_push = len;
        if len > 1.0 {
            vx /= len;
            vy /= len;
        }
        self.keys.stick_x = vx;
        self.keys.stick_y = vy;
        let px = vx * 46.0;
        let py = -vy * 46.0;
        let _ = self
            .ui
            .knob
            .style()
            .set_property("transform", &format!("translate({px:.1}px, {py:.1}px)"));
    }
}

struct Built {
    frame: Frame,
    line: String,
    line_opacity: f32,
    hint: String,
    hint_opacity: f32,
    phone: bool,
    fade: f32,
    speed: f32,
    surface: terrain::Ground,
    car_dist: f32,
    car_on: bool,
    fire_dist: f32,
    birds: bool,
}

impl Sim {
    fn open(demo: Option<&str>, hide_ui: bool, hud: bool, no_shadow: bool, fast: bool) -> Self {
        let mut fate = Fate::new();
        let x;
        let z;
        let yaw;
        let pitch;
        let started;
        let mut fire_amount = 0.0;
        let mut beat = Beat::Dormant;
        let mut formed = false;
        let mut align = 1.0;
        let mut stage2_time = 0.0;
        let mut car_x = -64.0;
        match demo {
            Some("road") => {
                x = 0.2;
                z = -5.2;
                yaw = 0.05;
                pitch = -0.07;
                started = true;
                car_x = 42.0;
            }
            Some("forest") => {
                z = 560.0;
                x = terrain::spine_x(z);
                yaw = terrain::yaw_of(terrain::spine_tangent(z));
                pitch = -0.02;
                started = true;
                car_x = 400.0;
            }
            Some("gate") => {
                z = 10.0;
                x = terrain::spine_x(z);
                yaw = terrain::yaw_of(terrain::spine_tangent(z));
                pitch = -0.05;
                started = true;
                car_x = 70.0;
            }
            Some("hill") => {
                let k = terrain::knob_pos();
                x = k.x;
                z = k.y;
                yaw = -0.7;
                pitch = -0.05;
                started = true;
                car_x = 400.0;
            }
            Some("walk") => {
                z = 40.0;
                x = terrain::spine_x(z);
                yaw = terrain::yaw_of(terrain::spine_tangent(z));
                pitch = -0.07;
                started = true;
                car_x = 400.0;
            }
            Some("tower") => {
                let m = terrain::marks();
                let dir = (m.lake - m.tower).normalize_or_zero();
                let p = m.tower + dir * 9.0;
                x = p.x;
                z = p.y;
                yaw = terrain::yaw_of(dir);
                pitch = -0.08;
                started = true;
                car_x = 400.0;
            }
            Some("cabin") => {
                let m = terrain::marks();
                let (rx, rz) = terrain::spine_right(m.cabin.y);
                let door = Vec2::new(m.cabin.x + rx * 2.6, m.cabin.y + rz * 2.6);
                let stand = door + Vec2::new(rx, rz) * 5.4;
                x = stand.x;
                z = stand.y;
                yaw = terrain::yaw_of(m.cabin - stand);
                pitch = 0.02;
                started = true;
                car_x = 400.0;
            }
            Some("lost") => {
                fate.stage = 1;
                fate.leave_z = 860.0;
                fate.z0 = 860.0;
                z = 875.0;
                x = terrain::spine_x(z);
                yaw = terrain::yaw_of(-terrain::spine_tangent(z));
                pitch = -0.06;
                started = true;
                car_x = 400.0;
            }
            Some("fire") => {
                fate.stage = 2;
                fate.leave_z = 1000.0;
                fate.z0 = 1000.0;
                fate.z1 = 1000.0;
                stage2_time = 30.0;
                fire_amount = 1.0;
                beat = Beat::Promise(0.4);
                let m = terrain::marks();
                let (rx, rz) = terrain::spine_right(m.fire.y);
                let stand = m.fire + Vec2::new(rx, rz) * 5.2;
                x = stand.x;
                z = stand.y;
                yaw = terrain::yaw_of(m.fire - stand);
                pitch = -0.04;
                started = true;
                car_x = 400.0;
            }
            Some("silhouette") => {
                fate.stage = 2;
                fate.leave_z = 1000.0;
                fate.z0 = 1000.0;
                fate.z1 = 1000.0;
                stage2_time = 30.0;
                formed = true;
                align = 0.0;
                let m = terrain::marks();
                x = m.vista.x;
                z = m.vista.y;
                yaw = m.vista_yaw;
                pitch = 0.04;
                started = true;
                car_x = 400.0;
            }
            _ => {
                x = -48.0;
                z = 3.15;
                yaw = terrain::yaw_of(Vec2::new(-64.0 - x, -1.55 - z));
                pitch = 0.02;
                started = false;
            }
        }
        let intro_yaw = yaw;
        let shape = Shape::make(1, fate.z0, fate.z1);
        let demo_set = demo.is_some();
        Self {
            shape,
            fate,
            x,
            z,
            yaw,
            pitch,
            time: 0.0,
            started,
            still: hide_ui && demo_set && demo != Some("walk"),
            hide_ui,
            hud,
            demo: demo_set && demo != Some("title"),
            turn: if started { 1.0 } else { 0.0 },
            bob: 0.0,
            intro_yaw,
            car_x,
            car_speed: 0.0,
            car_delay: 0.0,
            stage2_time,
            lost_travel: 0.0,
            fire_amount,
            beat,
            stranger_sign: 1.0,
            formed,
            broken: false,
            align,
            watched: false,
            watch_x: 0.0,
            watch_z: 0.0,
            quiet: 0.0,
            play_t: 0.0,
            speed: 0.0,
            locked: false,
            touch: false,
            walk: demo == Some("walk"),
            no_shadow,
            no_ao: false,
            fast,
            fixed: false,
            run_t: 0.0,
            pal: Palette::new(),
            frame_count: 0,
            manual: None,
            quality_level: None,
            show_fps: false,
        }
    }

    /// Stand somewhere specific, for screenshots.
    fn place(&mut self, x: f32, z: f32, yaw: f32, pitch: f32, still: bool) {
        self.x = x;
        self.z = z;
        self.yaw = yaw;
        self.pitch = pitch;
        self.intro_yaw = yaw;
        self.started = true;
        self.turn = 1.0;
        self.demo = true;
        self.car_x = 400.0;
        self.still = still;
    }

    fn begin(&mut self) {
        if self.started {
            return;
        }
        self.started = true;
        self.turn = 0.0;
    }

    fn tree_salt(&self) -> i32 {
        let mut salt = 1;
        if self.fate.stage >= 1 {
            salt += (self.lost_travel / 110.0) as i32;
        }
        if self.fate.stage >= 2 {
            salt += 2;
        }
        salt
    }

    fn update(&mut self, dt: f32, keys: &Keys, locked: bool) {
        let before = Vec2::new(self.x, self.z);
        let frozen = matches!(self.beat, Beat::Black(_));
        let mouse = keys.dx.abs() + keys.dy.abs();
        if mouse > 0.5 {
            self.quiet = 0.0;
        } else {
            self.quiet += dt;
        }
        if self.started && !frozen {
            if self.walk {
                self.turn = 1.0;
                self.pitch = -0.08;
                let t = self.play_t;
                if t < 7.0 || (t >= 10.4 && t < 15.0) {
                    let fwd = Vec2::new(self.yaw.sin(), self.yaw.cos());
                    self.try_move(fwd.x * WALK * dt, fwd.y * WALK * dt);
                } else if t < 10.4 {
                    self.yaw += dt * 1.05;
                }
            } else if self.turn < 1.0 && mouse < 3.0 {
                self.turn = (self.turn + dt / 2.6).min(1.0);
                let s = terrain::smoothstep(0.0, 1.0, self.turn);
                let to = std::f32::consts::FRAC_PI_2;
                self.yaw = self.intro_yaw + (to - self.intro_yaw) * s;
                self.pitch = terrain::lerp(0.02, -0.04, s);
            } else {
                self.turn = 1.0;
                if locked || self.demo || self.touch {
                    let sens = if self.touch && !locked { 0.0038 } else { LOOK };
                    self.yaw += keys.dx * sens;
                    self.pitch = (self.pitch - keys.dy * sens).clamp(-1.15, 1.15);
                }
            }
            let wish = Vec2::new(keys.strafe(), keys.forward()) + Vec2::new(keys.stick_x, keys.stick_y);
            let mag = wish.length();
            let moving = if mag > 1.0 {
                wish / mag
            } else if mag > 0.12 {
                wish / mag
            } else {
                Vec2::ZERO
            };
            let amount = mag.min(1.0);
            let sprint = (keys.shift || keys.run || keys.stick_push > 1.35) && amount > 0.12 && moving.y > -0.3;
            let target = if sprint { 1.0 } else { 0.0 };
            let rate = if sprint { 2.6 } else { 3.4 };
            self.run_t += (target - self.run_t) * (1.0 - (-rate * dt).exp());
            let speed = if amount < 0.12 {
                0.0
            } else {
                terrain::lerp(WALK * (0.42 + 0.58 * amount), SPRINT, self.run_t)
            };
            let fwd = Vec2::new(self.yaw.sin(), self.yaw.cos());
            let right = Vec2::new(self.yaw.cos(), -self.yaw.sin());
            let step = (fwd * moving.y + right * moving.x) * speed * dt;
            self.try_move(step.x, step.y);
            self.pull_toward_vista(dt, wish.length());
        }
        if self.started {
            self.drive_car(dt);
            self.push_from_car();
        }
        let moved = Vec2::new(self.x, self.z).distance(before);
        self.speed = if dt > 0.0 { moved / dt } else { 0.0 };
        self.locked = locked;
        if self.started && !frozen {
            terrain::update_fate(&mut self.fate, self.x, self.z, self.yaw, dt);
            self.shape.z0 = self.fate.z0;
            self.shape.z1 = self.fate.z1;
            if self.fate.stage >= 1 {
                self.lost_travel += moved;
            }
            if self.fate.stage >= 2 {
                self.stage2_time += dt;
            }
            self.time += dt;
            self.play_t += dt;
            if moved > 0.02 {
                self.bob += moved * 1.7;
            }
        }
        self.advance_fire(dt);
        self.advance_silhouette(dt);
    }

    fn try_move(&mut self, dx: f32, dz: f32) {
        if dx == 0.0 && dz == 0.0 {
            return;
        }
        if self.step_to(self.x + dx, self.z + dz) {
            return;
        }
        if self.step_to(self.x + dx, self.z) {
            return;
        }
        let _ = self.step_to(self.x, self.z + dz);
    }

    fn step_to(&mut self, x: f32, z: f32) -> bool {
        let (x, z) = self.resolve(x, z);
        let y0 = terrain::sample_height(self.x, self.z, &self.shape);
        let y1 = terrain::sample_height(x, z, &self.shape);
        if (y1 - y0).abs() > 1.15 {
            return false;
        }
        if y1 < WATER_Y - 0.35 && y1 < y0 {
            return false;
        }
        self.x = x;
        self.z = z;
        true
    }

    fn resolve(&self, mut x: f32, mut z: f32) -> (f32, f32) {
        let m = self.shape.marks;
        push_box(&mut x, &mut z, m.cabin.x - 3.1, m.cabin.y - 2.6, m.cabin.x + 3.1, m.cabin.y + 2.6);
        push_box(&mut x, &mut z, m.tower.x + 3.2, m.tower.y - 1.5, m.tower.x + 5.8, m.tower.y + 1.6);
        let td = Vec2::new(x - m.tower.x, z - m.tower.y);
        let tl = td.length();
        if tl < 2.3 {
            let dir = if tl < 0.05 { Vec2::new(1.0, 0.0) } else { td / tl };
            x = m.tower.x + dir.x * 2.3;
            z = m.tower.y + dir.y * 2.3;
        }
        (x, z)
    }

    fn drive_car(&mut self, dt: f32) {
        if self.car_x > 260.0 {
            return;
        }
        self.car_delay += dt;
        if self.car_delay < 1.15 {
            return;
        }
        let accel = if self.car_x < 10.0 { 8.0 } else { 13.0 };
        self.car_speed = (self.car_speed + accel * dt).min(18.0);
        self.car_x += self.car_speed * dt;
    }

    fn car_pose(&self) -> Option<(Vec3, f32)> {
        if self.car_x > 240.0 {
            return None;
        }
        let x = self.car_x;
        let z = -1.55;
        let y = terrain::sample_height(x, z, &self.shape);
        Some((Vec3::new(x, y, z), std::f32::consts::FRAC_PI_2))
    }

    fn push_from_car(&mut self) {
        let Some((pos, _)) = self.car_pose() else {
            return;
        };
        let dx = self.x - pos.x;
        let dz = self.z - pos.z;
        let d = (dx * dx + dz * dz).sqrt();
        if d < 2.15 && d > 0.001 {
            let push = 2.15 - d;
            self.x += dx / d * push;
            self.z += dz / d * push;
        }
    }

    fn late(&self) -> bool {
        self.fate.stage >= 2 && self.stage2_time > 22.0
    }

    fn advance_fire(&mut self, dt: f32) {
        let m = self.shape.marks;
        let dist = Vec2::new(self.x, self.z).distance(m.fire);
        let eye = self.eye();
        let fire_at = Vec3::new(m.fire.x, self.shape.fire_y + 0.7, m.fire.y);
        let looking = angle_to(self.yaw, self.pitch, eye, fire_at) < 0.5;
        if self.late() && !matches!(self.beat, Beat::Wake(_) | Beat::Done | Beat::Black(_)) {
            let grow = !looking || dist > 110.0 || dist < 18.0;
            if grow {
                self.fire_amount = (self.fire_amount + dt / 14.0).min(1.0);
            }
        }
        if self.late()
            && self.fire_amount > 0.55
            && dist < 7.0
            && matches!(self.beat, Beat::Dormant)
        {
            self.beat = Beat::Promise(0.0);
        }
        match self.beat {
            Beat::Promise(t) | Beat::Drink(t) if dist > 12.0 => {
                let _ = t;
                self.beat = Beat::Dormant;
            }
            Beat::Promise(t) => {
                let t = t + dt;
                self.beat = if t > 4.2 { Beat::Drink(0.0) } else { Beat::Promise(t) };
            }
            Beat::Drink(t) => {
                let t = t + dt;
                self.beat = if t > 2.2 { Beat::Black(0.0) } else { Beat::Drink(t) };
            }
            Beat::Black(t) => {
                let t = t + dt;
                if t > 2.2 {
                    self.time = 0.645 * CYCLE;
                    self.fire_amount = 0.16;
                    self.beat = Beat::Wake(0.0);
                } else {
                    self.beat = Beat::Black(t);
                }
            }
            Beat::Wake(t) => {
                let t = t + dt;
                self.beat = if t > 2.8 { Beat::Done } else { Beat::Wake(t) };
                self.fire_amount = 0.16;
            }
            Beat::Done => self.fire_amount = 0.16,
            Beat::Dormant => {}
        }
    }

    fn advance_silhouette(&mut self, dt: f32) {
        if self.broken {
            self.align = (self.align + dt * 2.2).min(1.0);
            return;
        }
        let cluster = self.cluster();
        let dist = Vec2::new(self.x, self.z).distance(cluster);
        let eye = self.eye();
        let at = Vec3::new(cluster.x, terrain::sample_height(cluster.x, cluster.y, &self.shape) + 2.0, cluster.y);
        let ang = angle_to(self.yaw, self.pitch, eye, at);
        if !self.formed && self.late() && dist > 70.0 && ang > 0.65 {
            self.formed = true;
            self.align = 0.0;
        }
        if self.formed && dist < 9.0 && ang < 0.35 {
            if !self.watched {
                self.watched = true;
                self.watch_x = self.x;
                self.watch_z = self.z;
            }
        }
        if self.watched {
            let moved = Vec2::new(self.x - self.watch_x, self.z - self.watch_z).length();
            if moved > 2.5 || dist < 6.0 {
                self.broken = true;
            }
        }
    }

    fn pull_toward_vista(&mut self, dt: f32, wish: f32) {
        if !self.formed || self.broken || self.quiet < 0.55 || wish > 0.2 {
            return;
        }
        let vista = self.shape.marks.vista;
        let dist = Vec2::new(self.x, self.z).distance(vista);
        if dist > 26.0 {
            return;
        }
        let diff = terrain::angle_diff(self.shape.marks.vista_yaw, self.yaw);
        let step = diff.clamp(-0.4 * dt, 0.4 * dt);
        self.yaw += step;
        if wish < 0.05 && dist > 0.4 {
            let dir = (vista - Vec2::new(self.x, self.z)).normalize_or_zero();
            let nudge = dir * (1.1 * dt);
            let _ = self.step_to(self.x + nudge.x, self.z + nudge.y);
        }
    }

    fn cluster(&self) -> Vec2 {
        let yaw = self.shape.marks.vista_yaw;
        self.shape.marks.vista + Vec2::new(yaw.sin(), yaw.cos()) * 22.0
    }

    fn eye(&self) -> Vec3 {
        let y = terrain::sample_height(self.x, self.z, &self.shape);
        let bob = self.bob.sin() * 0.03;
        Vec3::new(self.x, y + EYE + bob, self.z)
    }

    fn built(&mut self, aspect: f32) -> Built {
        self.frame_count += 1;
        let eye = self.eye();
        let (fwd, right, up) = basis(self.yaw, self.pitch);
        let view = view_matrix(eye, fwd, right, up);
        let fov = FOV + self.run_t * 0.08;
        let proj = Mat4::perspective_rh_gl(fov, aspect.max(0.2), NEAR, FAR);
        let sun = terrain::sun_dir(self.time);
        let light = light_for(sun);
        let fog_wave = (self.time * 0.02).sin() * 0.5 + 0.5;
        let thick = terrain::smoothstep(0.9, 1.0, fog_wave);
        let mut fog_d = terrain::lerp(0.00018, 0.006, thick);
        if eye.y > 16.0 {
            fog_d *= 0.82;
        }
        let m = self.shape.marks;
        let car = self.car_pose();
        let (head_a, head_b, head_dir, head) = if let Some((pos, yaw)) = car {
            let rot = Mat3::from_rotation_y(yaw);
            let a = pos + rot * Vec3::new(-0.5, 0.82, 2.02);
            let b = pos + rot * Vec3::new(0.5, 0.82, 2.02);
            let dir = (rot * Vec3::new(0.0, -0.06, 1.0)).normalize();
            let dist = Vec2::new(self.x - pos.x, self.z - pos.z).length();
            let amp = (1.15 - dist * 0.012).clamp(0.2, 1.0);
            (a, b, dir, amp)
        } else {
            (Vec3::ZERO, Vec3::ZERO, Vec3::Z, 0.0)
        };
        let fire_vis = match self.beat {
            Beat::Wake(_) | Beat::Done => 0.16,
            _ => self.fire_amount,
        };
        let late = self.late();
        let people = fire_vis > 0.5
            && late
            && matches!(self.beat, Beat::Dormant | Beat::Promise(_) | Beat::Drink(_));
        let logs = fire_vis > 0.12;
        let _ = &right;
        let _ = &up;
        let fire_pos = Vec3::new(m.fire.x, self.shape.fire_y + 0.55, m.fire.y);
        let mut sprites = Vec::new();
        if head > 0.05 {
            if let Some((pos, yaw)) = car {
                let rot = Mat3::from_rotation_y(yaw);
                for side in [-0.5_f32, 0.5] {
                    let p = pos + rot * Vec3::new(side, 0.82, 2.05);
                    sprites.push(Sprite {
                        x: p.x,
                        y: p.y,
                        z: p.z,
                        size: 18.0,
                        color: [1.0, 0.93, 0.75, 0.85],
                    });
                }
            }
        }
        let blink = {
            let ph = (self.time / 1.8).fract();
            if ph < 0.07 { 1.0 } else { 0.0 }
        };
        if blink > 0.0 {
            sprites.push(Sprite {
                x: m.tower.x,
                y: self.shape.tower_y + 29.0,
                z: m.tower.y,
                size: 22.0,
                color: [1.0, 0.12, 0.08, 0.95],
            });
        }
        let cabin_d = Vec2::new(self.x, self.z).distance(m.cabin);
        let glow = terrain::smoothstep(11.0, 26.0, cabin_d) * (1.0 - terrain::smoothstep(150.0, 210.0, cabin_d));
        if glow > 0.02 {
            let wnd = meshbuild::cabin_window(&self.shape);
            let dusk = 0.35 + 0.65 * light.night;
            sprites.push(Sprite {
                x: wnd.x,
                y: wnd.y,
                z: wnd.z,
                size: 16.0 * glow,
                color: [1.0, 0.78, 0.42, 0.45 * glow * dusk],
            });
        }
        if fire_vis > 0.04 {
            sprites.push(Sprite {
                x: fire_pos.x,
                y: fire_pos.y + 0.35,
                z: fire_pos.z,
                size: 26.0 + 40.0 * fire_vis,
                color: [1.0, 0.55, 0.16, 0.9 * fire_vis],
            });
            sprites.push(Sprite {
                x: fire_pos.x,
                y: fire_pos.y + 0.8,
                z: fire_pos.z,
                size: 70.0 * fire_vis,
                color: [1.0, 0.32, 0.06, 0.28 * fire_vis],
            });
        }
        let mut shadows = Vec::new();
        shadows.push(player_shadow(eye, &self.shape, sun));
        let fire_d = Vec2::new(self.x, self.z).distance(m.fire);
        if self.fate.stage >= 2 && fire_vis > 0.3 && fire_d < 16.0 {
            shadows.push(self.stranger_shadow(fire_pos));
        }
        let (line, line_opacity) = self.line(cabin_d, eye);
        let (hint, hint_opacity) = self.hint();
        let phone = self.started && Vec2::new(self.x, self.z).distance(m.tower) < 14.0 && self.z > ARM_Z * 0.5;
        let fade = match self.beat {
            Beat::Black(t) => (t / 2.2).clamp(0.0, 1.0),
            Beat::Wake(t) => (1.0 - t / 2.6).clamp(0.0, 1.0),
            _ => 0.0,
        };
        let car_pos = car.map(|(p, _)| p);
        let car_dist = car_pos
            .map(|p| Vec2::new(self.x - p.x, self.z - p.z).length())
            .unwrap_or(400.0);
        Built {
            frame: Frame {
                vp: proj * view,
                proj,
                cam: eye,
                fwd,
                fov,
                near: NEAR,
                far: FAR,
                sun,
                light_dir: light.dir,
                light_col: light.col,
                glow: light.glow,
                sky_amb: light.sky,
                ground_amb: light.ground,
                fog: light.fog,
                top: light.top,
                horizon: light.horizon,
                night: light.night,
                fog_density: fog_d,
                exposure: light.exposure,
                time: self.time,
                z0: self.shape.z0,
                z1: self.shape.z1,
                fire_pos,
                fire: fire_vis,
                head_a,
                head_b,
                head_dir,
                head,
                car: car.map(|(p, yaw)| Mat4::from_translation(p) * Mat4::from_rotation_y(yaw)),
                show_people: people,
                show_road: self.fate.stage == 0,
                extras: self.extras(logs),
                sprites,
                shadows,
                focus: Vec2::new(self.x, self.z),
                yaw: self.yaw,
                tree_salt: self.tree_salt(),
                no_shadow: self.no_shadow,
                ao: !self.no_ao,
                stats: self.hud && self.frame_count % 60 == 1,
                quality: quality::LEVELS[quality::TOP],
            },
            line,
            line_opacity,
            hint,
            hint_opacity,
            phone,
            fade,
            speed: self.speed,
            surface: terrain::ground_at(self.x, self.z, &self.shape),
            car_dist,
            car_on: car.is_some(),
            fire_dist: fire_d,
            birds: self.started && self.fate.stage == 0 && self.z < 800.0,
        }
    }

    fn extras(&self, logs: bool) -> Vec<Inst> {
        let yaw = self.shape.marks.vista_yaw;
        let look = Vec2::new(yaw.sin(), yaw.cos());
        let side = Vec2::new(yaw.cos(), -yaw.sin());
        let origin = self.shape.marks.vista;
        // depth, side, lift, scatter x, scatter z, scale, kind
        // Lined up from the vista: a head in front, shoulders behind, a body further back.
        const PARTS: [[f32; 7]; 6] = [
            [34.0, 0.15, 0.0, 11.0, -7.0, 1.25, 0.0],
            [28.0, -3.1, 0.0, -9.0, 5.0, 1.05, 0.0],
            [29.0, 3.0, 0.0, 6.0, 10.0, 1.0, 0.0],
            [18.0, 0.05, 0.0, -4.0, 12.0, 0.55, 1.0],
            [24.0, -5.2, 0.3, 12.0, -4.0, 0.72, 0.0],
            [22.0, 4.6, 0.0, -10.0, 8.0, 0.8, 1.0],
        ];
        let mut out = Vec::with_capacity(11);
        {
            for p in PARTS {
                let aligned = origin + look * p[0] + side * p[1];
                let pos = aligned + Vec2::new(p[3], p[4]) * self.align;
                let y = terrain::sample_height(pos.x, pos.y, &self.shape) + p[2];
                let model = if p[6] < 0.5 { self.pal.spruce[0] } else { self.pal.spruce[1] };
                out.push(Inst {
                    model,
                    x: pos.x,
                    y,
                    z: pos.y,
                    scale: p[5],
                    yaw: yaw + p[1] * 0.2,
                    nx: 0.0,
                    nz: 0.0,
                    seed: p[0] * 0.031,
                });
            }
        }
        if logs {
            // Seat logs around the fire, real ones.
            let f = self.shape.marks.fire;
            for i in 0..5 {
                let a = i as f32 / 5.0 * std::f32::consts::TAU + 0.4;
                let (s, c) = a.sin_cos();
                let p = f + Vec2::new(s, c) * 1.75;
                let y = terrain::sample_height(p.x, p.y, &self.shape) - 0.04;
                out.push(Inst {
                    model: if i % 2 == 0 { self.pal.log_thick } else { self.pal.log_thin },
                    x: p.x,
                    y,
                    z: p.y,
                    scale: if i % 2 == 0 { 0.36 } else { 0.62 },
                    yaw: -a,
                    nx: 0.0,
                    nz: 0.0,
                    seed: 0.3 + i as f32 * 0.11,
                });
            }
        }
        out
    }

    fn line(&self, cabin_d: f32, eye: Vec3) -> (String, f32) {
        if !self.started {
            return (String::new(), 0.0);
        }
        match self.beat {
            Beat::Promise(_) => return ("Vi tar dig tillbaka i morgon.".into(), 1.0),
            Beat::Drink(_) => return ("Drick.".into(), 1.0),
            Beat::Black(_) | Beat::Wake(_) => return (String::new(), 0.0),
            _ => {}
        }
        let m = self.shape.marks;
        let (rx, rz) = terrain::spine_right(m.cabin.y);
        let door = Vec3::new(
            m.cabin.x + rx * 2.6,
            self.shape.cabin_y + 1.0,
            m.cabin.y + rz * 2.6,
        );
        if cabin_d < 3.2 && angle_to(self.yaw, self.pitch, eye, door) < 0.7 {
            return ("Dörren är låst.".into(), 1.0);
        }
        let lake_at = Vec3::new(m.lake.x, terrain::WATER_Y, m.lake.y);
        let near_tower = Vec2::new(self.x, self.z).distance(m.tower) < 18.0;
        if near_tower && angle_to(self.yaw, self.pitch, eye, lake_at) < 0.55 {
            return ("Bara en sjö, långt borta.".into(), 1.0);
        }
        (String::new(), 0.0)
    }

    fn hint(&self) -> (String, f32) {
        if !self.started || self.demo {
            return (String::new(), 0.0);
        }
        if self.touch {
            if self.play_t < 11.0 {
                let opacity = if self.play_t > 8.0 {
                    ((11.0 - self.play_t) / 3.0).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                return (
                    "Vänster tumme går · höger tumme tittar · håll Spring".into(),
                    opacity,
                );
            }
            return (String::new(), 0.0);
        }
        if !self.locked && self.play_t > 0.3 {
            return ("Klicka för att fortsätta".into(), 1.0);
        }
        if self.play_t < 9.0 {
            let opacity = if self.play_t > 6.5 {
                ((9.0 - self.play_t) / 2.5).clamp(0.0, 1.0)
            } else {
                1.0
            };
            return (
                "Gå med W A S D · titta med musen · spring med Shift".into(),
                opacity,
            );
        }
        (String::new(), 0.0)
    }

    fn stranger_shadow(&self, fire: Vec3) -> ShadowQuad {
        let y = terrain::sample_height(self.x, self.z, &self.shape) + 0.1;
        let right = Vec2::new(self.yaw.cos(), -self.yaw.sin());
        let fwd = Vec2::new(self.yaw.sin(), self.yaw.cos());
        let mut sign = self.stranger_sign;
        if fwd.dot(right * sign) > 0.2 {
            sign = -sign;
        }
        let away_v = Vec2::new(self.x - fire.x, self.z - fire.z);
        let away = if away_v.length() < 0.2 {
            Vec2::new(0.0, 1.0)
        } else {
            away_v.normalize()
        };
        let origin = Vec2::new(self.x, self.z) + right * sign * 1.25;
        let feet = origin - away * 0.15;
        let head = origin + away * 2.7;
        let w0 = Vec2::new(-away.y, away.x) * 0.42;
        let w1 = Vec2::new(-away.y, away.x) * 0.62;
        let pt = |p: Vec2| [p.x, y, p.y];
        ShadowQuad {
            pts: [pt(feet - w0), pt(feet + w0), pt(head + w1), pt(head - w1)],
            strength: 0.62,
            human: 1.0,
        }
    }
}

fn player_shadow(eye: Vec3, shape: &Shape, sun: Vec3) -> ShadowQuad {
    let y = terrain::sample_height(eye.x, eye.z, shape) + 0.08;
    let flat = Vec2::new(sun.x, sun.z);
    let dir = if flat.length() < 0.05 {
        Vec2::new(0.0, -1.0)
    } else {
        -flat.normalize()
    };
    let len = 1.15 + (0.35 - sun.y).max(0.0) * 2.4;
    let side = Vec2::new(-dir.y, dir.x);
    let feet = Vec2::new(eye.x, eye.z);
    let far = feet + dir * len;
    let w0 = side * 0.38;
    let w1 = side * 0.55;
    let pt = |p: Vec2| [p.x, y, p.y];
    ShadowQuad {
        pts: [pt(feet - w0), pt(feet + w0), pt(far + w1), pt(far - w1)],
        strength: 0.42,
        human: 0.0,
    }
}

struct Light {
    dir: Vec3,
    col: [f32; 3],
    glow: [f32; 3],
    sky: [f32; 3],
    ground: [f32; 3],
    fog: [f32; 3],
    top: [f32; 3],
    horizon: [f32; 3],
    night: f32,
    exposure: f32,
}

/// Linear light for the hour. Fog and the sky below the horizon share one colour,
/// so the land always fades into the sky without a seam.
fn light_for(sun: Vec3) -> Light {
    let elev = sun.y;
    let day = terrain::smoothstep(0.08, 0.45, elev);
    let night = terrain::smoothstep(-0.03, -0.17, elev);
    let up = terrain::smoothstep(-0.04, 0.08, elev);
    let mix3 = |a: [f32; 3], b: [f32; 3], t: f32| {
        [terrain::lerp(a[0], b[0], t), terrain::lerp(a[1], b[1], t), terrain::lerp(a[2], b[2], t)]
    };
    let scale = |a: [f32; 3], k: f32| [a[0] * k, a[1] * k, a[2] * k];
    let sun_col = scale(mix3([2.4, 1.35, 0.62], [3.1, 2.9, 2.6], day), up);
    let moon_col = [0.13, 0.17, 0.27];
    let moon = (-sun + Vec3::Y * 0.25).normalize();
    let (dir, col) = if elev > -0.04 {
        (Vec3::new(sun.x, sun.y.max(0.03), sun.z).normalize(), mix3(sun_col, moon_col, night))
    } else {
        (moon, moon_col)
    };
    let glow = mix3(mix3([2.2, 1.05, 0.45], [1.5, 1.32, 1.05], day), [0.16, 0.19, 0.28], night);
    let sky = mix3(mix3([0.30, 0.27, 0.32], [0.34, 0.43, 0.57], day), [0.022, 0.03, 0.052], night);
    let ground = mix3(mix3([0.10, 0.085, 0.07], [0.12, 0.13, 0.10], day), [0.008, 0.01, 0.016], night);
    let horizon = mix3(mix3([0.98, 0.60, 0.38], [0.66, 0.75, 0.84], day), [0.03, 0.04, 0.068], night);
    let fog = mix3(mix3([0.78, 0.55, 0.42], [0.58, 0.66, 0.75], day), [0.028, 0.036, 0.06], night);
    let top = mix3(mix3([0.17, 0.22, 0.42], [0.13, 0.28, 0.62], day), [0.004, 0.008, 0.02], night);
    let exposure = terrain::lerp(terrain::lerp(1.15, 0.95, day), 2.2, night);
    Light { dir, col, glow, sky, ground, fog, top, horizon, night, exposure }
}

fn view_matrix(eye: Vec3, fwd: Vec3, right: Vec3, up: Vec3) -> Mat4 {
    Mat4::from_cols(
        glam::Vec4::new(right.x, up.x, -fwd.x, 0.0),
        glam::Vec4::new(right.y, up.y, -fwd.y, 0.0),
        glam::Vec4::new(right.z, up.z, -fwd.z, 0.0),
        glam::Vec4::new(-eye.dot(right), -eye.dot(up), eye.dot(fwd), 1.0),
    )
}

fn basis(yaw: f32, pitch: f32) -> (Vec3, Vec3, Vec3) {
    let fwd = Vec3::new(pitch.cos() * yaw.sin(), pitch.sin(), pitch.cos() * yaw.cos()).normalize();
    let right = Vec3::new(yaw.cos(), 0.0, -yaw.sin()).normalize();
    let up = fwd.cross(right).normalize();
    (fwd, right, up)
}

fn angle_to(yaw: f32, pitch: f32, from: Vec3, to: Vec3) -> f32 {
    let (fwd, _, _) = basis(yaw, pitch);
    let d = (to - from).normalize_or_zero();
    if d.length_squared() < 0.5 {
        return std::f32::consts::PI;
    }
    fwd.dot(d).clamp(-1.0, 1.0).acos()
}

fn push_box(x: &mut f32, z: &mut f32, min_x: f32, min_z: f32, max_x: f32, max_z: f32) {
    if *x < min_x || *x > max_x || *z < min_z || *z > max_z {
        return;
    }
    let dl = *x - min_x;
    let dr = max_x - *x;
    let dd = *z - min_z;
    let du = max_z - *z;
    let m = dl.min(dr).min(dd).min(du);
    if m == dl {
        *x = min_x;
    } else if m == dr {
        *x = max_x;
    } else if m == dd {
        *z = min_z;
    } else {
        *z = max_z;
    }
}

fn viewport(canvas: &HtmlCanvasElement, window: &Window) -> (i32, i32) {
    let touch = window.navigator().max_touch_points() > 0;
    let dpr = window.device_pixel_ratio().clamp(1.0, 2.0);
    let mut w = canvas.client_width();
    let mut h = canvas.client_height();
    if w < 2 || h < 2 {
        w = 1280;
        h = 720;
    }
    let mut pw = (w as f64 * dpr) as i32;
    let mut ph = (h as f64 * dpr) as i32;
    let budget = if touch { 2_200_000i32 } else { 3_000_000 };
    let pixels = pw.saturating_mul(ph);
    if pixels > budget {
        let s = (budget as f64 / pixels as f64).sqrt();
        pw = ((pw as f64) * s).round() as i32;
        ph = ((ph as f64) * s).round() as i32;
    }
    (pw.max(2), ph.max(2))
}

fn webgl2(canvas: &HtmlCanvasElement) -> Result<web_sys::WebGl2RenderingContext, JsValue> {
    let opts = js_sys::Object::new();
    // The scene has its own MSAA target; a multisampled backbuffer would only cost bandwidth.
    js_sys::Reflect::set(&opts, &JsValue::from_str("antialias"), &JsValue::from_bool(false))?;
    js_sys::Reflect::set(&opts, &JsValue::from_str("alpha"), &JsValue::from_bool(false))?;
    js_sys::Reflect::set(&opts, &JsValue::from_str("powerPreference"), &JsValue::from_str("high-performance"))?;
    js_sys::Reflect::set(&opts, &JsValue::from_str("stencil"), &JsValue::from_bool(false))?;
    let ctx = canvas
        .get_context_with_context_options("webgl2", &opts)?
        .or(canvas.get_context("webgl2")?)
        .ok_or_else(|| JsValue::from_str("webgl2"))?;
    ctx.dyn_into().map_err(JsValue::from)
}

fn html(doc: &Document, id: &str) -> Result<HtmlElement, JsValue> {
    doc.get_element_by_id(id)
        .ok_or_else(|| JsValue::from_str(id))?
        .dyn_into()
        .map_err(JsValue::from)
}

fn query(search: &str, key: &str) -> Option<String> {
    let s = search.trim_start_matches('?');
    for part in s.split('&') {
        let mut it = part.splitn(2, '=');
        let k = it.next().unwrap_or("");
        let v = it.next().unwrap_or("");
        if k == key {
            return Some(v.to_string());
        }
    }
    None
}
