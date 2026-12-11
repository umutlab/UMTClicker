//! Kar taneleri: konum hesabı. Çizim `draw`da.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flake {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    speed: f32,
    drift: f32,
}

#[derive(Debug)]
pub struct Snow {
    flakes: Vec<Flake>,
    seed: u32,
}

impl Default for Snow {
    fn default() -> Self {
        Self {
            flakes: Vec::new(),
            seed: 0x9E37_79B9,
        }
    }
}

impl Snow {
    /// xorshift32; görsel dağılım için yeterli.
    fn random(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / 16_777_216.0
    }

    pub fn flakes(&self) -> &[Flake] {
        &self.flakes
    }

    pub fn resize(&mut self, count: usize, width: f32, height: f32) {
        self.flakes.truncate(count);
        while self.flakes.len() < count {
            let flake = Flake {
                x: self.random() * width,
                y: self.random() * height,
                radius: 1.0 + self.random() * 2.0,
                speed: 0.3 + self.random(),
                drift: self.random() - 0.5,
            };
            self.flakes.push(flake);
        }
    }

    /// Bir kare ilerletir; alttan çıkan tane üstten döner.
    pub fn step(&mut self, width: f32, height: f32) {
        for f in &mut self.flakes {
            f.y += f.speed;
            f.x = (f.x + f.drift * 0.5).rem_euclid(width);
            if f.y >= height {
                f.y -= height;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flakes_stay_inside_after_many_frames() {
        let mut snow = Snow::default();
        snow.resize(100, 740.0, 224.0);
        for _ in 0..2000 {
            snow.step(740.0, 224.0);
        }
        assert_eq!(snow.flakes().len(), 100);
        assert!(
            snow.flakes()
                .iter()
                .all(|f| (0.0..=740.0).contains(&f.x) && (0.0..=224.0).contains(&f.y))
        );
        snow.resize(10, 740.0, 224.0);
        assert_eq!(snow.flakes().len(), 10);
    }
}
