use std::fs::File;
use std::io::Read;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Random {
    a: i32,
    b: i32,
    c: i32,
    d: i32,
}

impl Random {
    pub fn new() -> Random {
        let mut seed = [0u8; 16];
        let filled = File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut seed)).is_ok();
        if !filled {
            let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(1);
            seed = nanos.to_le_bytes();
        }
        let word = |i: usize| i32::from_le_bytes([seed[i], seed[i + 1], seed[i + 2], seed[i + 3]]);
        let (a, b, c, mut d) = (word(0), word(4), word(8), word(12));
        if (a | b | c | d) == 0 {
            d = 1;
        }
        Random { a, b, c, d }
    }

    fn next(&mut self) -> i32 {
        let sum = self.d.wrapping_add(self.a);
        let rotated = (self.b ^ self.d).rotate_left(11);
        let next_b = self.c ^ self.a ^ self.b;
        let next_a = self.a ^ self.b ^ self.d;
        let next_c = self.c ^ self.a ^ (self.b << 9);
        self.a = next_a;
        self.b = next_b;
        self.c = next_c;
        self.d = rotated;
        sum
    }

    fn unit(&mut self) -> f32 {
        ((self.next() as u32) >> 8) as f32 * 5.960_464_5e-8
    }

    pub fn interval(&mut self, low: f32, high: f32) -> f32 {
        self.unit() * (high - low) + low
    }

    pub fn chance(&mut self, threshold: f32) -> bool {
        threshold > self.interval(0.0, 1.0)
    }
}

#[derive(Default)]
pub struct Gaussian {
    valid: bool,
    cached: f32,
}

impl Gaussian {
    pub fn sample(&mut self, random: &mut Random) -> f32 {
        if self.valid {
            self.valid = false;
            return self.cached;
        }
        loop {
            let x = random.unit() * 2.0 - 1.0;
            let y = random.unit() * 2.0 - 1.0;
            let radius = ((x as f64) * (x as f64) + (y as f64) * (y as f64)).sqrt() as f32;
            if radius < 1.0 && radius != 0.0 {
                let factor = (-2.0 * radius.ln() / radius).sqrt();
                self.cached = y * factor;
                self.valid = true;
                return x * factor;
            }
        }
    }
}

#[derive(Default)]
pub struct Smooth {
    timestamp: f64,
    left: f32,
    right: f32,
}

impl Smooth {
    pub fn sample(&mut self, low: f32, high: f32, duration: f64, now: f64, random: &mut Random) -> f32 {
        if now > self.timestamp + duration {
            self.timestamp = now;
            if self.left == 0.0 && self.right == 0.0 {
                loop {
                    self.left = random.interval(0.0, 1.0);
                    self.right = random.interval(0.0, 1.0);
                    if (self.left - self.right).abs() >= 0.2 {
                        break;
                    }
                }
            } else {
                self.left = self.right;
                loop {
                    self.right = random.interval(0.0, 1.0);
                    if (self.left - self.right).abs() >= 0.2 {
                        break;
                    }
                }
            }
        }
        let phase = (now - self.timestamp) / duration;
        let curve = (self.right - self.left) as f64 * phase + self.left as f64;
        ((high - low) as f64 * curve + low as f64) as f32
    }

    pub fn gate(&mut self, low: f32, high: f32, duration: f64, now: f64, random: &mut Random) -> bool {
        let comparison = random.interval(0.0, 1.0);
        self.sample(low, high, duration, now, random) > comparison
    }
}
