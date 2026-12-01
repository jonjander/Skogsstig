//! A little wind, footsteps on what is underfoot, the car, and later a fire. No stingers.

use crate::terrain::Ground;
use js_sys::ArrayBuffer;
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    AudioBuffer, AudioBufferSourceNode, AudioContext, BiquadFilterNode, BiquadFilterType, GainNode,
    OscillatorNode, OscillatorType,
};

type Steps = Rc<RefCell<Vec<(Ground, AudioBuffer)>>>;

pub struct Audio {
    ctx: AudioContext,
    master: GainNode,
    wind: GainNode,
    fire: GainNode,
    car: GainNode,
    blip_buf: AudioBuffer,
    steps: Steps,
    step_time: f32,
    last: usize,
}

fn surface_of(name: &str) -> Ground {
    if name.contains("asphalt") {
        Ground::Asphalt
    } else if name.contains("gravel") {
        Ground::Gravel
    } else if name.contains("path") {
        Ground::Path
    } else {
        Ground::Forest
    }
}

impl Audio {
    pub fn start(sounds: &[(String, ArrayBuffer)]) -> Result<Self, JsValue> {
        let ctx = AudioContext::new()?;
        let _ = ctx.resume();
        let master = ctx.create_gain()?;
        master.gain().set_value(0.7);
        master.connect_with_audio_node(&ctx.destination())?;

        let wind_buf = noise(&ctx, 2.0)?;
        let wind_src = ctx.create_buffer_source()?;
        wind_src.set_buffer(Some(&wind_buf));
        wind_src.set_loop(true);
        let wind_filter = ctx.create_biquad_filter()?;
        wind_filter.set_type(BiquadFilterType::Lowpass);
        wind_filter.frequency().set_value(520.0);
        let wind = ctx.create_gain()?;
        wind.gain().set_value(0.0);
        wind_src.connect_with_audio_node(&wind_filter)?;
        wind_filter.connect_with_audio_node(&wind)?;
        wind.connect_with_audio_node(&master)?;
        wind_src.start()?;

        let fire_buf = noise(&ctx, 1.4)?;
        let fire_src = ctx.create_buffer_source()?;
        fire_src.set_buffer(Some(&fire_buf));
        fire_src.set_loop(true);
        let fire_filter = ctx.create_biquad_filter()?;
        fire_filter.set_type(BiquadFilterType::Bandpass);
        fire_filter.frequency().set_value(280.0);
        fire_filter.q().set_value(0.6);
        let fire = ctx.create_gain()?;
        fire.gain().set_value(0.0);
        fire_src.connect_with_audio_node(&fire_filter)?;
        fire_filter.connect_with_audio_node(&fire)?;
        fire.connect_with_audio_node(&master)?;
        fire_src.start()?;

        let osc: OscillatorNode = ctx.create_oscillator()?;
        osc.set_type(OscillatorType::Sawtooth);
        osc.frequency().set_value(46.0);
        let car_filter: BiquadFilterNode = ctx.create_biquad_filter()?;
        car_filter.set_type(BiquadFilterType::Lowpass);
        car_filter.frequency().set_value(140.0);
        let car = ctx.create_gain()?;
        car.gain().set_value(0.0);
        osc.connect_with_audio_node(&car_filter)?;
        car_filter.connect_with_audio_node(&car)?;
        car.connect_with_audio_node(&master)?;
        osc.start()?;

        let steps: Steps = Rc::new(RefCell::new(Vec::new()));
        for (name, data) in sounds {
            let surface = surface_of(name);
            let copy = data.slice(0);
            let promise = ctx.decode_audio_data(&copy)?;
            let steps = steps.clone();
            wasm_bindgen_futures::spawn_local(async move {
                if let Ok(v) = JsFuture::from(promise).await {
                    if let Ok(buf) = v.dyn_into::<AudioBuffer>() {
                        steps.borrow_mut().push((surface, buf));
                    }
                }
            });
        }

        let blip_buf = noise(&ctx, 0.09)?;
        Ok(Self { ctx, master, wind, fire, car, blip_buf, steps, step_time: 0.0, last: usize::MAX })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        dt: f32,
        speed: f32,
        surface: Ground,
        car_dist: f32,
        car_on: bool,
        fire_dist: f32,
        fire: f32,
        birds: bool,
    ) {
        let _ = self.ctx.resume();
        let wind = (0.045 + speed * 0.004).min(0.09);
        self.wind.gain().set_value(wind);
        let fire_amp = if fire > 0.05 { (fire * 0.08 / (1.0 + fire_dist * 0.08)).min(0.08) } else { 0.0 };
        self.fire.gain().set_value(fire_amp);
        let car_amp = if car_on { (0.05 / (1.0 + car_dist * 0.04)).min(0.05) } else { 0.0 };
        self.car.gain().set_value(car_amp);

        if speed > 0.6 {
            self.step_time -= dt;
            if self.step_time <= 0.0 {
                let interval = (0.64 - speed * 0.048).clamp(0.27, 0.62);
                self.step_time = interval * (0.94 + js_rand() * 0.12);
                let _ = self.footstep(surface, speed);
            }
        } else {
            self.step_time = 0.08;
        }
        if birds && js_rand() < dt * 0.03 {
            let _ = self.blip(2.4 + js_rand() * 0.8, 0.03);
        }
    }

    fn footstep(&mut self, surface: Ground, speed: f32) -> Result<(), JsValue> {
        let steps = self.steps.borrow();
        let pool: Vec<usize> = (0..steps.len()).filter(|&i| steps[i].0 == surface).collect();
        if pool.is_empty() {
            drop(steps);
            let rate = if surface == Ground::Asphalt { 0.7 } else { 1.15 };
            return self.blip(rate, 0.08);
        }
        // Never the same sample twice in a row.
        let mut pick = pool[(js_rand() * pool.len() as f32) as usize % pool.len()];
        if pick == self.last && pool.len() > 1 {
            let k = pool.iter().position(|&p| p == pick).unwrap_or(0);
            pick = pool[(k + 1 + (js_rand() * (pool.len() - 1) as f32) as usize) % pool.len()];
        }
        self.last = pick;
        let base = match surface {
            Ground::Asphalt => 0.34,
            Ground::Gravel => 0.42,
            Ground::Path => 0.38,
            Ground::Forest => 0.30,
        };
        let run = terrain_run(speed);
        let src: AudioBufferSourceNode = self.ctx.create_buffer_source()?;
        src.set_buffer(Some(&steps[pick].1));
        src.playback_rate().set_value(0.9 + js_rand() * 0.2 + run * 0.06);
        let g = self.ctx.create_gain()?;
        g.gain().set_value(base * (0.72 + js_rand() * 0.28) * (1.0 + run * 0.35));
        src.connect_with_audio_node(&g)?;
        g.connect_with_audio_node(&self.master)?;
        src.start()?;
        Ok(())
    }

    fn blip(&self, rate: f32, amp: f32) -> Result<(), JsValue> {
        let src: AudioBufferSourceNode = self.ctx.create_buffer_source()?;
        src.set_buffer(Some(&self.blip_buf));
        src.playback_rate().set_value(rate);
        let g = self.ctx.create_gain()?;
        let now = self.ctx.current_time();
        g.gain().set_value(amp);
        g.gain().linear_ramp_to_value_at_time(0.0, now + 0.12)?;
        src.connect_with_audio_node(&g)?;
        g.connect_with_audio_node(&self.master)?;
        src.start()?;
        Ok(())
    }
}

fn terrain_run(speed: f32) -> f32 {
    ((speed - 3.0) / 3.5).clamp(0.0, 1.0)
}

fn noise(ctx: &AudioContext, seconds: f32) -> Result<AudioBuffer, JsValue> {
    let sr = ctx.sample_rate();
    let len = (sr * seconds) as u32;
    let buf = ctx.create_buffer(1, len, sr)?;
    let mut data = vec![0.0f32; len as usize];
    let mut s: u32 = 0x1234_5678;
    for v in &mut data {
        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        *v = (s >> 9) as f32 / (1 << 23) as f32 - 1.0;
    }
    buf.copy_to_channel(&mut data, 0)?;
    Ok(buf)
}

fn js_rand() -> f32 {
    js_sys::Math::random() as f32
}
