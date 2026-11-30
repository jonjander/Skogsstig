//! A little wind, footsteps, the car, and later a fire. No stingers.

use wasm_bindgen::JsValue;
use web_sys::{
    AudioBuffer, AudioBufferSourceNode, AudioContext, BiquadFilterNode, BiquadFilterType, GainNode,
    OscillatorNode, OscillatorType,
};

pub struct Audio {
    ctx: AudioContext,
    master: GainNode,
    wind: GainNode,
    fire: GainNode,
    car: GainNode,
    step: AudioBuffer,
    step_time: f32,
}

impl Audio {
    pub fn start() -> Result<Self, JsValue> {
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

        let step = noise(&ctx, 0.09)?;
        Ok(Self {
            ctx,
            master,
            wind,
            fire,
            car,
            step,
            step_time: 0.0,
        })
    }

    pub fn update(
        &mut self,
        dt: f32,
        speed: f32,
        on_road: bool,
        car_dist: f32,
        car_on: bool,
        fire_dist: f32,
        fire: f32,
        birds: bool,
    ) {
        let _ = self.ctx.resume();
        let wind = (0.045 + speed * 0.004).min(0.09);
        self.wind.gain().set_value(wind);
        let fire_amp = if fire > 0.05 {
            (fire * 0.08 / (1.0 + fire_dist * 0.08)).min(0.08)
        } else {
            0.0
        };
        self.fire.gain().set_value(fire_amp);
        let car_amp = if car_on {
            (0.05 / (1.0 + car_dist * 0.04)).min(0.05)
        } else {
            0.0
        };
        self.car.gain().set_value(car_amp);

        if speed > 0.6 {
            self.step_time -= dt;
            let interval = if speed > 5.0 { 0.32 } else { 0.5 };
            if self.step_time <= 0.0 {
                self.step_time = interval;
                let rate = if on_road { 0.7 } else { 1.15 };
                let amp = if on_road { 0.12 } else { 0.08 };
                let _ = self.blip(rate, amp);
            }
        } else {
            self.step_time = 0.05;
        }
        if birds {
            // A single distant bird, rarely, and only while the place is still ordinary.
            if js_rand() < dt * 0.03 {
                let _ = self.blip(2.4 + js_rand() * 0.8, 0.03);
            }
        }
    }

    fn blip(&self, rate: f32, amp: f32) -> Result<(), JsValue> {
        let src: AudioBufferSourceNode = self.ctx.create_buffer_source()?;
        src.set_buffer(Some(&self.step));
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
