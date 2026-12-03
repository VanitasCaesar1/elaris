//! A single animated value you own directly, like Compose's `Animatable` or Motion's
//! `MotionValue`. Same math as the store, no ids. Handy for tests, tools and one-off values.

use crate::curve::{Anim, Curve, Velocity};
use crate::layer::{Eps, Kind, Layer};
use crate::props::PropClass;
use crate::value::{Animatable, MAX_LANES, lanes};

/// One retargetable value of type `T`.
#[derive(Clone, Copy, Debug)]
pub struct Animated<T: Animatable> {
    target: [f32; MAX_LANES],
    layers: [Layer; MAX_LANES],
    curve: Curve,
    eps: Eps,
    _t: core::marker::PhantomData<T>,
}

impl<T: Animatable> Animated<T> {
    /// At rest at `value`. Settle thresholds default to `PropClass::Other`.
    pub fn new(value: T) -> Self {
        Animated {
            target: lanes(&value),
            layers: [Layer::REST; MAX_LANES],
            curve: Curve::Instant,
            eps: PropClass::Other.eps(2.0),
            _t: core::marker::PhantomData,
        }
    }

    /// Uses `class`'s settle thresholds (at 2× pixel scale).
    pub fn with_class(mut self, class: PropClass) -> Self {
        self.eps = class.eps(2.0);
        self
    }

    /// Jumps to `value` (direct manipulation).
    pub fn set(&mut self, value: T) {
        self.target = lanes(&value);
        self.layers = [Layer::REST; MAX_LANES];
        self.curve = Curve::Instant;
    }

    /// Animates to `target` from the exact state at `now`. An unchanged target is a no-op.
    /// Always merges; `anim.delay` and additive blending need the store.
    pub fn animate_to(&mut self, target: T, anim: impl Into<Anim>, now: f64) {
        let anim = anim.into();
        debug_assert!(anim.delay == 0.0, "Animated doesn't schedule delays; use AnimationStore");
        let tg = lanes(&target);
        let velocity = match anim.velocity {
            Velocity::Inherit => None,
            Velocity::Zero => Some(0.0),
            Velocity::Uniform(u) => Some(u),
        };
        if velocity.is_none() && tg[..T::LANES] == self.target[..T::LANES] {
            return;
        }
        self.curve = anim.curve;
        for (i, &t) in tg.iter().enumerate().take(T::LANES) {
            let (o, v) = self.layers[i].sample(now);
            self.restart_lane(i, self.target[i] + o, velocity.unwrap_or(v), t, anim.curve, now);
        }
    }

    /// Restarts lane `i` at `x` with velocity `v`. One layer per lane here, so every curve
    /// merges from the exact (x, v); decay picks its own target.
    fn restart_lane(&mut self, i: usize, x: f32, v: f32, target: f32, curve: Curve, now: f64) {
        if let Curve::Decay(d) = curve {
            self.target[i] = x + v / d.k();
            self.layers[i] = Layer::decay(d.k(), now, v, self.eps);
        } else {
            self.target[i] = target;
            self.layers[i] = Layer::start(&curve, now, x - target, v, self.eps);
        }
    }

    /// Moves the animation onto a clock reading `delta` more, at the same place.
    pub(crate) fn shift(&mut self, delta: f64) {
        for l in &mut self.layers {
            l.t0 += delta;
            l.end += delta;
        }
    }

    /// Retargets on the curve last used.
    pub fn retarget(&mut self, target: T, now: f64) {
        let curve = self.curve;
        self.animate_to(target, curve, now);
    }

    /// Gesture handoff: continue from the current position with `velocity` on `curve`.
    pub fn release(&mut self, velocity: T, target: T, curve: impl Into<Curve>, now: f64) {
        let v = lanes(&velocity);
        let tg = lanes(&target);
        let curve = curve.into();
        self.curve = curve;
        for i in 0..T::LANES {
            let x = self.target[i] + self.layers[i].sample(now).0;
            self.restart_lane(i, x, v[i], tg[i], curve, now);
        }
    }

    /// Value at `now`.
    pub fn sample(&self, now: f64) -> T {
        let mut out = [0.0; MAX_LANES];
        for (i, slot) in out.iter_mut().enumerate().take(T::LANES) {
            *slot = self.target[i] + self.layers[i].sample(now).0;
        }
        T::read_lanes(&out[..T::LANES])
    }

    /// Velocity at `now`, units per second.
    pub fn velocity(&self, now: f64) -> T {
        let mut out = [0.0; MAX_LANES];
        for (i, slot) in out.iter_mut().enumerate().take(T::LANES) {
            *slot = self.layers[i].sample(now).1;
        }
        T::read_lanes(&out[..T::LANES])
    }

    pub fn target(&self) -> T {
        T::read_lanes(&self.target[..T::LANES])
    }

    /// When every lane is within its settle thresholds for good.
    pub fn settle_time(&self) -> f64 {
        self.layers[..T::LANES].iter().filter(|l| l.kind != Kind::Rest).map(|l| l.end).fold(f64::NEG_INFINITY, f64::max)
    }

    pub fn is_settled(&self, now: f64) -> bool {
        now >= self.settle_time()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Curve, Spring};

    #[test]
    fn tween_duration_tracks_monotonic_time_at_multiple_refresh_rates() {
        for hz in [60.0, 75.0, 90.0, 120.0, 144.0, 165.0, 240.0, 360.0] {
            let mut animation = Animated::new(0.0_f32);
            animation.animate_to(1.0, Curve::linear(0.3), 0.0);
            let samples = (1..=(hz * 0.3) as usize).map(|tick| animation.sample(tick as f64 / hz)).collect::<Vec<_>>();
            assert!(samples.last().is_some_and(|value| value.is_finite()));
            assert!((animation.sample(0.3) - 1.0).abs() < 1e-6);
            assert!((animation.settle_time() - 0.3).abs() < 1e-6);
        }
    }

    #[test]
    fn tween_duration_is_stable_with_variable_frame_intervals_and_large_gaps() {
        let mut animation = Animated::new(0.0_f32);
        animation.animate_to(1.0, Curve::linear(0.3), 0.0);

        for time in [0.004, 0.011, 0.027, 0.041, 0.083, 0.121, 0.122, 0.18, 0.251] {
            assert!(animation.sample(time).is_finite());
        }
        assert!((animation.sample(0.3) - 1.0).abs() < 1e-6);
        assert!((animation.settle_time() - 0.3).abs() < 1e-6);
        assert!(animation.is_settled(animation.settle_time()));
        assert_eq!(animation.sample(0.8), 1.0, "large elapsed gaps settle from monotonic time");
    }

    #[test]
    fn changing_sample_frequency_during_a_spring_keeps_time_and_retarget_velocity() {
        let mut animation = Animated::new(0.0_f32);
        animation.animate_to(1.0, Spring::new(0.32, 0.25), 0.0);

        for tick in 1..=12 {
            let _ = animation.sample(tick as f64 / 60.0);
        }
        let at_switch = 0.2;
        let retarget_at = at_switch + 0.1;
        let value_before = animation.sample(retarget_at);
        let velocity_before = animation.velocity(retarget_at);
        for tick in 1..=24 {
            let _ = animation.sample(at_switch + tick as f64 / 240.0);
        }

        animation.retarget(0.25, retarget_at);
        let value_after = animation.sample(retarget_at);
        let velocity_after = animation.velocity(retarget_at);
        assert!((value_after - value_before).abs() < 1e-5);
        assert!(value_before.is_finite() && velocity_before.is_finite());
        assert!(velocity_after.is_finite());
        assert!((velocity_after - velocity_before).abs() < 1e-2);
    }
}
