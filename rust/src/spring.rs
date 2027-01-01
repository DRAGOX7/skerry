//! The same spring as the C# island (Animation/Spring.cs), so both move alike.

pub struct Spring {
    pub value: f64,
    pub target: f64,
    pub velocity: f64,
    k: f64,
    c: f64,
    epsilon: f64,
}

impl Spring {
    pub fn new(value: f64, epsilon: f64) -> Self {
        let mut s = Self { value, target: value, velocity: 0.0, k: 0.0, c: 0.0, epsilon };
        s.configure(0.38, 0.8);
        s
    }

    pub fn configure(&mut self, response: f64, damping: f64) {
        let w = std::f64::consts::TAU / response.max(0.05);
        self.k = w * w;
        self.c = 2.0 * damping * w;
    }

    /// It is there at once.
    pub fn snap(&mut self, v: f64) { (self.value, self.target, self.velocity) = (v, v, 0.0); }

    pub fn settled(&self) -> bool {
        (self.target - self.value).abs() < self.epsilon && self.velocity.abs() < self.epsilon * 10.0
    }

    /// Moves on by `dt` seconds. True while it still moves.
    pub fn step(&mut self, mut dt: f64) -> bool {
        if self.settled() {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        while dt > 0.0 {
            let s = dt.min(1.0 / 480.0);
            self.velocity += (self.k * (self.target - self.value) - self.c * self.velocity) * s;
            self.value += self.velocity * s;
            dt -= s;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::Spring;

    #[test]
    fn comes_to_rest_on_its_target() {
        let mut s = Spring::new(184.0, 0.05);
        s.target = 292.0;
        let mut steps = 0;
        while s.step(1.0 / 60.0) {
            steps += 1;
            assert!(steps < 300, "never settles");
            assert!(s.value < 292.0 + 20.0, "overshoots too far");
        }
        assert_eq!(s.value, 292.0);
    }

    #[test]
    fn ends_alike_at_any_frame_rate() {
        let at = |hz: f64| {
            let mut s = Spring::new(0.0, 0.05);
            s.target = 100.0;
            for _ in 0..(hz * 0.2) as usize { s.step(1.0 / hz); }
            s.value
        };
        assert!((at(60.0) - at(240.0)).abs() < 1.0);
    }
}
