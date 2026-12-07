//! Damped springs. Every animation in the shell is one of these, which is
//! what makes the UI feel physical: interrupting a motion keeps its velocity.

/// A value that chases a target like a mass on a spring.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    pub value: f32,
    pub target: f32,
    pub velocity: f32,
    pub stiffness: f32,
    pub damping: f32,
}

/// Springs closer than this (and slower than this per second) are at rest.
const REST: f32 = 0.01;
/// Integration sub-step. Small enough to stay stable for our stiffest spring.
const STEP: f32 = 1.0 / 240.0;

impl Spring {
    pub const fn with(value: f32, stiffness: f32, damping: f32) -> Self {
        Self { value, target: value, velocity: 0.0, stiffness, damping }
    }

    /// Visible overshoot: hover lift, press, tab pop-in.
    pub const fn bouncy(value: f32) -> Self {
        Self::with(value, 380.0, 18.0)
    }

    /// Almost no overshoot: layout shifts.
    pub const fn snappy(value: f32) -> Self {
        Self::with(value, 520.0, 34.0)
    }

    pub fn set(&mut self, target: f32) {
        self.target = target;
    }

    /// Move to a value at once, without animating.
    pub fn jump(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    pub fn settled(&self) -> bool {
        (self.target - self.value).abs() < REST && self.velocity.abs() < REST
    }

    /// Advance by `dt` seconds. Returns true while still moving.
    pub fn step(&mut self, dt: f32) -> bool {
        if self.settled() {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        // A long pause (the window was hidden) must not explode the spring.
        let mut left = dt.clamp(0.0, 0.1);
        while left > 0.0 {
            let h = left.min(STEP);
            let force = self.stiffness * (self.target - self.value) - self.damping * self.velocity;
            self.velocity += force * h;
            self.value += self.velocity * h;
            left -= h;
        }
        !self.settled()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(mut s: Spring, seconds: f32) -> (Spring, f32) {
        let mut peak = s.value;
        let mut t = 0.0;
        while t < seconds {
            s.step(1.0 / 60.0);
            peak = peak.max(s.value);
            t += 1.0 / 60.0;
        }
        (s, peak)
    }

    #[test]
    fn bouncy_overshoots_then_settles() {
        let mut s = Spring::bouncy(0.0);
        s.set(1.0);
        let (end, peak) = run(s, 2.0);
        assert!(peak > 1.05, "a bouncy spring should overshoot, peak {peak}");
        assert!(end.settled());
        assert_eq!(end.value, 1.0);
    }

    #[test]
    fn snappy_barely_overshoots() {
        let mut s = Spring::snappy(0.0);
        s.set(1.0);
        let (end, peak) = run(s, 2.0);
        assert!(peak < 1.03, "peak {peak}");
        assert!(end.settled());
    }

    #[test]
    fn huge_time_step_is_safe() {
        let mut s = Spring::bouncy(0.0);
        s.set(100.0);
        s.step(30.0);
        assert!(s.value.is_finite() && s.value.abs() < 1000.0);
    }

    #[test]
    fn at_rest_reports_not_moving() {
        let mut s = Spring::bouncy(3.0);
        assert!(!s.step(0.016));
    }
}
