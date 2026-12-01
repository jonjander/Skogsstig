//! Adaptive quality: a ladder of render settings and a controller that walks it
//! from measured frame times, so a slow phone trades detail for a playable rate.

/// One rung of the ladder. Every field scales cost roughly independently.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality {
    /// Render resolution relative to the canvas; the composite pass upscales.
    pub scale: f32,
    /// Shadow cascades drawn (0 turns sun shadows off).
    pub cascades: usize,
    /// Distance covered by the last cascade, metres.
    pub shadow_far: f32,
    /// Share of ground plants kept, by instance seed.
    pub plants: f32,
    /// Multiplier on LOD switch distances below the impostor horizon.
    pub lod: f32,
    pub ao: bool,
}

pub const LEVELS: [Quality; 6] = [
    Quality { scale: 0.5, cascades: 0, shadow_far: 0.0, plants: 0.3, lod: 0.5, ao: false },
    Quality { scale: 0.58, cascades: 1, shadow_far: 35.0, plants: 0.45, lod: 0.6, ao: false },
    Quality { scale: 0.68, cascades: 2, shadow_far: 70.0, plants: 0.6, lod: 0.72, ao: false },
    Quality { scale: 0.78, cascades: 2, shadow_far: 100.0, plants: 0.75, lod: 0.85, ao: true },
    Quality { scale: 0.9, cascades: 3, shadow_far: 135.0, plants: 0.9, lod: 1.0, ao: true },
    Quality { scale: 1.0, cascades: 3, shadow_far: 135.0, plants: 1.0, lod: 1.0, ao: true },
];

pub const TOP: usize = LEVELS.len() - 1;

impl Quality {
    /// Cascade far distances. Unused cascades repeat the last one so the
    /// shader's cascade pick never selects them.
    pub fn splits(&self) -> [f32; 3] {
        let f = self.shadow_far;
        match self.cascades {
            0 | 1 => [f, f, f],
            2 => [f * 0.3, f, f],
            _ => [f * 0.09, f * 0.3, f],
        }
    }
}

/// Above this the walk feels sluggish; below `GOOD_MS` the display is keeping up.
const SLOW_MS: f32 = 21.0;
const AWFUL_MS: f32 = 40.0;
const GOOD_MS: f32 = 17.6;
const DOWN_AFTER: f32 = 0.7;
const UP_AFTER: f32 = 4.0;
const SETTLE: f32 = 1.0;

pub struct Controller {
    pub level: usize,
    pub fixed: bool,
    /// Smoothed frame time, milliseconds.
    pub ms: f32,
    slow_for: f32,
    good_for: f32,
    settle: f32,
    /// Extra patience before trying a rung that already proved too heavy.
    up_wait: [f32; LEVELS.len()],
}

impl Controller {
    pub fn new(level: usize, fixed: bool) -> Self {
        Self {
            level: level.min(TOP),
            fixed,
            ms: 16.7,
            slow_for: 0.0,
            good_for: 0.0,
            settle: SETTLE,
            up_wait: [UP_AFTER; LEVELS.len()],
        }
    }

    pub fn quality(&self) -> Quality {
        LEVELS[self.level]
    }

    /// Feed one measured frame interval (seconds, unclamped). Returns true when
    /// the level changed.
    pub fn sample(&mut self, dt: f32) -> bool {
        if !(dt.is_finite()) || dt <= 0.0 {
            return false;
        }
        // A hidden tab or a long hitch says nothing about steady-state cost.
        if dt > 0.5 {
            return false;
        }
        let ms = dt * 1000.0;
        self.ms += (ms - self.ms) * 0.08;
        if self.fixed {
            return false;
        }
        if self.settle > 0.0 {
            self.settle -= dt;
            return false;
        }
        if self.ms > SLOW_MS {
            self.slow_for += dt;
            self.good_for = 0.0;
        } else if self.ms < GOOD_MS {
            self.good_for += dt;
            self.slow_for = 0.0;
        } else {
            self.slow_for = 0.0;
            self.good_for = 0.0;
        }
        if self.level > 0 && (self.slow_for > DOWN_AFTER || (self.ms > AWFUL_MS && self.slow_for > 0.25)) {
            let step = if self.ms > AWFUL_MS { 2 } else { 1 };
            let from = self.level;
            self.level = self.level.saturating_sub(step);
            self.up_wait[from] = (self.up_wait[from] * 2.0).min(60.0);
            self.reset();
            return true;
        }
        if self.level < TOP && self.good_for > self.up_wait[self.level + 1] {
            self.level += 1;
            self.reset();
            return true;
        }
        false
    }

    fn reset(&mut self) {
        self.slow_for = 0.0;
        self.good_for = 0.0;
        self.settle = SETTLE;
        self.ms = 16.7;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(c: &mut Controller, ms: f32, secs: f32) {
        let dt = ms / 1000.0;
        let n = (secs / dt) as usize;
        for _ in 0..n {
            c.sample(dt);
        }
    }

    #[test]
    fn slow_frames_step_down() {
        let mut c = Controller::new(4, false);
        run(&mut c, 25.0, 3.0);
        assert!(c.level < 4);
    }

    #[test]
    fn awful_frames_drop_fast_to_the_bottom() {
        let mut c = Controller::new(TOP, false);
        run(&mut c, 80.0, 8.0);
        assert_eq!(c.level, 0);
    }

    #[test]
    fn steady_vsync_climbs_to_the_top() {
        let mut c = Controller::new(1, false);
        run(&mut c, 16.7, 40.0);
        assert_eq!(c.level, TOP);
    }

    #[test]
    fn a_rung_that_failed_waits_longer() {
        let mut c = Controller::new(3, false);
        run(&mut c, 16.7, 6.0);
        assert_eq!(c.level, 4);
        run(&mut c, 25.0, 2.5);
        assert_eq!(c.level, 3);
        run(&mut c, 16.7, 6.0);
        assert_eq!(c.level, 3, "should wait more than the first time");
        run(&mut c, 16.7, 6.0);
        assert_eq!(c.level, 4);
    }

    #[test]
    fn fixed_never_moves() {
        let mut c = Controller::new(2, true);
        run(&mut c, 90.0, 5.0);
        assert_eq!(c.level, 2);
    }

    #[test]
    fn single_hitches_are_ignored() {
        let mut c = Controller::new(4, false);
        for _ in 0..20 {
            run(&mut c, 16.7, 1.0);
            c.sample(0.9);
        }
        assert!(c.level >= 4);
    }

    #[test]
    fn splits_never_pick_unused_cascades() {
        for q in LEVELS {
            let s = q.splits();
            assert!(s[0] <= s[1] && s[1] <= s[2]);
            if q.cascades == 1 {
                assert_eq!(s[0], s[2]);
            }
        }
    }
}
