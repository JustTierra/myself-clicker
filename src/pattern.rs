use crate::random::{Gaussian, Random, Smooth};

pub struct Settings {
    pub cps: f32,
    pub butterfly: bool,
    pub randomize: bool,
    pub exhaust: bool,
}

#[derive(Default)]
pub struct Pattern {
    amplitude: Smooth,
    slow: Smooth,
    medium: Smooth,
    fast: Smooth,
    quick_gate: Smooth,
    exhaust_gate: Smooth,
    exhaust_count: Smooth,
    inventory_delay: Smooth,
    wave: Gaussian,
    exhaust_wave: Gaussian,
    adjustments: i32,
    last_adjusted: bool,
    quick: bool,
}

impl Pattern {
    pub fn reset(&mut self) {
        self.adjustments = 0;
        self.last_adjusted = false;
        self.quick = false;
    }

    fn adjust(&mut self, interval: f32, bias: f32, exhaust: bool, random: &mut Random, now: f64) -> f32 {
        self.last_adjusted = false;
        let mut count = self.adjustments;
        if count < 1 {
            if !exhaust || !self.exhaust_gate.gate((0.02 + bias as f64) as f32, (bias as f64 + 0.04) as f32, 300.0, now, random) {
                return interval;
            }
            let threshold = random.interval(0.0, 1.0);
            let first = self.exhaust_count.sample(0.03, 0.06, 120.0, now, random);
            count = 3;
            if first <= threshold {
                count = if self.exhaust_count.sample(0.12, 0.15, 120.0, now, random) > threshold { 2 } else { 1 };
            }
        }
        self.adjustments = count - 1;
        self.last_adjusted = true;
        let offset = self.exhaust_wave.sample(random) as f64 * 0.01 + 0.02;
        (interval as f64 + offset) as f32
    }

    pub fn press(&mut self, settings: &Settings, turn: f32, random: &mut Random, now: f64) -> f64 {
        let mut rate = settings.cps;
        if settings.randomize {
            let amplitude = self.amplitude.sample(0.2, 0.3, 30.0, now, random);
            let a = self.slow.sample(-0.1, 0.1, 120.0, now, random);
            let b = self.medium.sample(-0.1, 0.1, 30.0, now, random);
            let c = self.fast.sample(-0.05, 0.05, 5.0, now, random);
            rate *= a + 1.0 + b + c;
            rate *= self.wave.sample(random) * amplitude + 1.0;
        }
        let rate = rate.max(1.0);
        let interval = if settings.butterfly && self.quick {
            self.quick = false;
            0.014
        } else {
            let base = if settings.butterfly { (1.0 / rate as f64 - 0.014) as f32 } else { 0.5 / rate };
            let bias = (turn / 20.0).min(0.3) + 0.04;
            let adjusted = self.adjust(base, bias, settings.exhaust, random, now);
            if settings.butterfly && !self.last_adjusted {
                let gate = self.quick_gate.gate(0.94, 0.97, 30.0, now, random);
                self.quick = random.chance(if gate { 1.0 } else { 0.0 });
            }
            adjusted
        };
        (interval as f64).max(0.004)
    }

    pub fn inventory(&mut self, randomize: bool, random: &mut Random, now: f64) -> f64 {
        if randomize {
            if self.inventory_delay.gate(0.04, 0.08, 10.0, now, random) {
                random.interval(0.15, 0.25) as f64
            } else {
                random.interval(0.06, 0.075) as f64
            }
        } else {
            0.05
        }
    }
}
