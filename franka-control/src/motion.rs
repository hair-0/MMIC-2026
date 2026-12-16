use crate::config::*;

/// Radial deadzone plus linear amplitude scaling outside the deadzone.
pub fn stick_radial(x: f64, y: f64) -> (f64, f64) {
    let x = if x.is_finite() { x.clamp(-1.0, 1.0) } else { 0.0 };
    let y = if y.is_finite() { y.clamp(-1.0, 1.0) } else { 0.0 };
    let radius = x.hypot(y);
    if radius <= STICK_DEADZONE || radius <= 1e-12 {
        (0.0, 0.0)
    } else {
        let gain = ((radius.min(1.0) - STICK_DEADZONE) / (1.0 - STICK_DEADZONE)) / radius;
        (x * gain, y * gain)
    }
}

/// One step of a jerk-limited velocity tracker.
fn track_axis(
    velocity: f64,
    acceleration: f64,
    target: f64,
    accel_limit: f64,
    jerk_limit: f64,
    dt: f64,
) -> (f64, f64) {
    let error = target - velocity;
    let desired_acceleration = if error.abs() < 1e-12 {
        0.0
    } else {
        let magnitude = (2.0 * accel_limit * error.abs()).sqrt().min(accel_limit);
        error.signum() * magnitude
    };
    let delta_a = (desired_acceleration - acceleration).clamp(-jerk_limit * dt, jerk_limit * dt);
    let mut next_a = acceleration + delta_a;
    let mut next_v = velocity + next_a * dt;
    if (target - velocity) * (target - next_v) < 0.0 || (target - next_v).abs() < 1e-12 {
        next_v = target;
        next_a = 0.0;
    }
    (next_v, next_a)
}

pub type Pose = [f64; 16];
pub type Twist = [f64; 6];

pub fn position(p: &Pose) -> [f64; 3] { [p[12], p[13], p[14]] }
pub fn norm(v: [f64; 3]) -> f64 { v[0].hypot(v[1]).hypot(v[2]) }

pub fn valid(p: &Pose) -> bool {
    if !p.iter().all(|x| x.is_finite()) || (p[15]-1.0).abs() > 1e-6 {
        return false;
    }
    let dot = |i: usize, j: usize| (0..3).map(|k| p[i+k]*p[j+k]).sum::<f64>();
    let determinant = p[0]*(p[5]*p[10]-p[6]*p[9])
        - p[4]*(p[1]*p[10]-p[2]*p[9]) + p[8]*(p[1]*p[6]-p[2]*p[5]);
    (determinant-1.0).abs() < 1e-6 && [0,4,8].iter().all(|&i| {
        (dot(i,i)-1.0).abs() < 1e-6 && dot(i,(i+4)%12).abs() < 1e-6
    })
}

pub fn near(a: &Pose, b: &Pose) -> bool {
    norm(std::array::from_fn(|i| a[i+12]-b[i+12])) <= RETURN_TOLERANCE_M / 2.0
        && (0..12).all(|i| (a[i]-b[i]).abs() < 0.001)
}

pub fn project(start: &Pose, p: &Pose) -> (f64, f64, f64) {
    let d = std::array::from_fn(|i| p[i+12] - start[i+12]);
    let along = (0..3).map(|i| d[i]*start[i+8]).sum::<f64>();
    let lateral = norm(std::array::from_fn(|i| d[i]-along*start[8+i]));
    (along, lateral, norm(d))
}

// Aim inside the sphere so that numerical rounding at its surface cannot
// make the target speed zero while the measured position is still outside.
pub fn approach(along: f64, lateral: f64, speed: f64, accel: f64) -> f64 {
    let edge = (RETURN_TOLERANCE_M.powi(2)-lateral.powi(2)).max(0.0).sqrt();
    let left = (along - 0.5 * edge).max(0.0);
    let a = MAX_LINEAR_ACCEL_M_S2;
    let jerk = a * JERK_FACTOR;
    let lag = accel.abs() / jerk;
    let predicted = speed.abs() + accel.powi(2)/(2.0*jerk);
    let reserve = predicted * lag + predicted.powi(2)/(2.0*a);
    let available = (left - reserve).max(0.0);
    (2.0*a*RETURN_BRAKE_FACTOR*available).sqrt()
        .min(0.4*(available*available*jerk).cbrt())
        .min(6.0 * left)
        .min(MAX_LINEAR_SPEED_M_S)
}

#[derive(Default)]
pub struct Tracker {
    pub v: Twist,
    pub a: Twist,
}

impl Tracker {
    pub fn update(&mut self, target: Twist, dt: f64) {
        for i in 0..6 {
            let limit = if i < 3 { MAX_LINEAR_ACCEL_M_S2 } else { MAX_ANGULAR_ACCEL_DEG_S2.to_radians() };
            (self.v[i], self.a[i]) = track_axis(self.v[i], self.a[i], target[i],
                limit, limit * JERK_FACTOR, dt);
        }
    }

    // A single scalar tracker keeps the velocity collinear even when the
    // recorded tool axis is oblique to all three base axes.
    pub fn line(&mut self, start: &Pose, target: Twist, dt: f64) {
        let axial = |v: Twist| (0..3).map(|i| start[8+i] * v[i]).sum::<f64>();
        let (v,a) = track_axis(axial(self.v), axial(self.a), axial(target),
            MAX_LINEAR_ACCEL_M_S2, MAX_LINEAR_ACCEL_M_S2 * JERK_FACTOR, dt);
        for i in 0..3 {
            self.v[i] = start[8+i] * v;
            self.a[i] = start[8+i] * a;
        }
    }

    pub fn idle(&self) -> bool {
        self.v.iter().all(|v| v.abs() < 1e-8) && self.a.iter().all(|a| a.abs() < 1e-8)
    }
}
