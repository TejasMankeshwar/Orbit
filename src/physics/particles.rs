use std::f64::consts::TAU;

#[derive(Debug, Clone)]
pub struct Particle {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    /// Remaining normalized lifetime: 1.0 -> 0.0 over 450 ms.
    pub life: f32,
    pub glyph: char,
}

#[derive(Debug, Default)]
pub struct ParticleSystem {
    pub particles: Vec<Particle>,
}

const BURST_DURATION_SECS: f32 = 0.45;
const GLYPHS: [char; 4] = ['*', '+', '.', 'o'];

impl ParticleSystem {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn spawn_supernova(&mut self, x: f64, y: f64) {
        let count = 20usize;
        let mut seed = (x.to_bits() ^ y.to_bits()).wrapping_add(0x517C_C1B7_2722_0A95);
        for i in 0..count {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let rand_a = ((seed >> 33) as f64) / ((1u64 << 31) as f64);
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let rand_s = ((seed >> 33) as f64) / ((1u64 << 31) as f64);

            let angle = (i as f64 / count as f64) * TAU + (rand_a - 0.5) * 0.45;
            let speed = 18.0 + rand_s * 37.0; // 18..55 units/s
            let glyph = GLYPHS[i % GLYPHS.len()];

            self.particles.push(Particle {
                x,
                y,
                vx: angle.cos() * speed,
                vy: angle.sin() * speed,
                life: 1.0,
                glyph,
            });
        }
    }

    pub fn step(&mut self, dt: f64) {
        let dt_f = dt.clamp(0.001, 0.05) as f32;
        let decay = dt_f / BURST_DURATION_SECS;
        let drag = 0.94_f64.powf(dt * 60.0);

        for p in &mut self.particles {
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.vx *= drag;
            p.vy *= drag;
            p.life -= decay;
        }
        self.particles.retain(|p| p.life > 0.0);
    }

    pub fn is_empty(&self) -> bool {
        self.particles.is_empty()
    }
}
