use std::time::Duration;

/// Commanded linear speed at full stick deflection (m/s). Edit to tune.
pub const MAX_LINEAR_SPEED_M_S: f64 = 0.03;
/// Commanded upward lift speed while holding Y (m/s). Edit to tune.
pub const MAX_VERTICAL_SPEED_M_S: f64 = 0.03;
/// Command-shaping slew rate for linear velocity (m/s^2).
pub const MAX_LINEAR_ACCEL_M_S2: f64 = 0.15;
/// Commanded angular speed at full deflection (°/s). Edit to tune.
pub const MAX_ANGULAR_SPEED_DEG_S: f64 = 12.0;
/// Command-shaping slew rate for angular velocity (°/s²).
pub const MAX_ANGULAR_ACCEL_DEG_S2: f64 = 30.0;
/// Radial stick deadzone (fraction of full deflection).
pub const STICK_DEADZONE: f64 = 0.12;
/// Reject a stale bridge sample only for input mapping; a missing sample maps
/// to zero target just like a centered stick.
pub const PAD_STALE_MS: u64 = 350;
/// Jerk is bounded to this multiple of acceleration to keep FCI commands smooth.
pub const JERK_FACTOR: f64 = 8.0;

/// A/B automatic sequence limits from XboxArm/mapping.py.
pub const ADVANCE_TIMEOUT: Duration = Duration::from_secs(10);
pub const CLOSING_TIMEOUT: Duration = Duration::from_secs(5);
pub const RETURN_TIMEOUT: Duration = Duration::from_secs(12);
pub const RETURN_TOLERANCE_M: f64 = 0.0001;
/// Conservative braking fraction used to approach the recorded start hard target.
pub const RETURN_BRAKE_FACTOR: f64 = 0.25;
/// Franka Hand grasp settings used for a B short press.
pub const GRIPPER_CLOSE_WIDTH_M: f64 = 0.0;
pub const GRIPPER_CLOSE_SPEED_M_S: f64 = 0.1;
pub const GRIPPER_CLOSE_FORCE_N: f64 = 20.0;
/// Franka Hand manual-open target/speed while B is held long.
pub const GRIPPER_OPEN_WIDTH_M: f64 = 0.08;
pub const GRIPPER_OPEN_SPEED_M_S: f64 = 0.05;
/// Holding B at least this long switches from tap-to-grasp to hold-to-open.
pub const B_LONG_PRESS: Duration = Duration::from_millis(500);
/// Triggers below this are treated as released when checking the neutral pose.
pub const TRIGGER_RELEASE_THRESHOLD: f64 = 0.05;

#[derive(Clone, Copy, Debug)]
pub struct Grip {
    pub min: f64,
    pub max: f64,
}

impl Grip {
    pub fn accepts(self, width: f64) -> bool {
        self.min < width && width < self.max
    }
}

pub fn parse(args: &[String]) -> Result<(&str, Option<Grip>), &'static str> {
    let (mut ip, mut low, mut high) = (None, None, None);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let slot = match arg.as_str() {
            "--grip-min-mm" => &mut low,
            "--grip-max-mm" => &mut high,
            s if !s.starts_with('-') && ip.is_none() => { ip = Some(s); continue; }
            _ => return Err("unknown Xbox argument"),
        };
        if slot.is_some() { return Err("duplicate grip limit"); }
        *slot = Some(args.next().ok_or("missing grip limit")?
            .parse::<f64>().map_err(|_| "invalid grip limit")? / 1000.0);
    }
    let grip = match (low, high) {
        (None, None) => None,
        (Some(min), Some(max)) if min > 0.0 && min < max && max <= GRIPPER_OPEN_WIDTH_M =>
            Some(Grip { min, max }),
        _ => return Err("require 0 < grip-min-mm < grip-max-mm <= 80"),
    };
    Ok((ip.unwrap_or(crate::DEFAULT_ROBOT_IP), grip))
}

pub const FEEDBACK_TIMEOUT: Duration = Duration::from_millis(150);
pub const STILL_TIME: Duration = Duration::from_millis(100);
pub const SETTLE_TIMEOUT: Duration = Duration::from_secs(2);

#[test]
fn validate_ranges() {
    let args = |s: &str| s.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
    assert!(parse(&[]).unwrap().1.is_none());
    for bad in ["--grip-min-mm 8", "--grip-min-mm NaN --grip-max-mm 25",
        "--grip-min-mm 0 --grip-max-mm 10", "--grip-min-mm 30 --grip-max-mm 15",
        "--grip-min-mm 5 --grip-max-mm 81"] {
        assert!(parse(&args(bad)).is_err());
    }
    let good = args("--grip-min-mm 15 localhost --grip-max-mm 30");
    let (ip, grip) = parse(&good).unwrap();
    assert_eq!(ip, "localhost");
    assert!(grip.unwrap().accepts(0.022));
}
