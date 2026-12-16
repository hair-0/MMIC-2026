//! Hardware-independent decisions. All lengths in metres, times monotonic.
use std::time::{Duration, Instant};
use crate::{config::*, input::PadControls, gripper::{Hand, Action}, motion::*};
use Phase::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Manual, Prepare, Advance, Braking, Closing, Verify, Return, Settling, Stop, Fault,
}

#[derive(Default)]
struct Window {
    start: Option<Instant>,
    last: Option<Instant>,
    count: usize,
    low: f64,
    high: f64,
}

impl Window {
    fn add(&mut self, time: Instant, width: f64) -> bool {
        if self.last.is_some_and(|last| time <= last) { return false; }
        if self.start.is_none() || width - self.low > 0.0002 || self.high - width > 0.0002
            || self.last.is_some_and(|last| time - last > FEEDBACK_TIMEOUT) {
            self.start = Some(time);
            self.low = width;
            self.high = width;
            self.count = 0;
        }
        self.last = Some(time);
        self.count += 1;
        self.low = self.low.min(width);
        self.high = self.high.max(width);
        self.count >= 6 && time - self.start.unwrap() >= Duration::from_millis(400)
    }
}

pub struct Controller {
    pub phase: Phase,
    pub reason: &'static str,
    pub hand: Hand,
    pub start: Pose,
    pub tracker: Tracker,
    pub target: Twist,
    pub action: Option<Action>,
    pub armed: bool,
    grip: Option<Grip>,
    since: Instant,
    still: Option<(Instant, Pose)>,
    previous: PadControls,
    pressed: Option<Instant>,
    opening: bool,
    automatic: bool,
    token: u64,
    window: Window,
}

impl Controller {
    pub fn new(now: Instant, grip: Option<Grip>) -> Self {
        Self {
            phase: Manual, reason: "", hand: Hand::default(), start: [0.;16],
            tracker: Tracker::default(), target: [0.;6], action: None, armed: false,
            grip, since: now, still: None, previous: PadControls::default(),
            pressed: None, opening: false, automatic: false, token: 0, window: Window::default(),
        }
    }

    fn enter(&mut self, phase: Phase, now: Instant) {
        self.phase = phase;
        self.since = now;
        self.still = None;
        self.armed = false;
        self.pressed = None;
    }

    pub fn stop(&mut self, now: Instant, error: Option<&'static str>) {
        if self.phase == Fault { return; }
        self.enter(if error.is_some() { Fault } else { Stop }, now);
        self.reason = error.unwrap_or("operator stop");
        self.target = [0.;6];
        self.action = Some(Action::Halt);
        self.opening = false;
        self.automatic = false;
    }

    fn ready(&self, now: Instant) -> bool {
        self.hand.fresh(now) && !self.hand.busy &&
            self.grip.is_some_and(|g| g.max <= self.hand.max)
    }

    pub fn command(&mut self, dt: f64) -> Twist {
        if self.automatic && matches!(self.phase, Advance | Braking | Return | Settling) {
            self.tracker.line(&self.start, self.target, dt);
        } else {
            self.tracker.update(self.target, dt);
        }
        self.tracker.v
    }

    pub fn sample(&mut self, now: Instant, h: Hand) {
        self.hand = h;
        if matches!(self.phase, Stop | Fault) { return; }
        if self.phase == Manual && !self.opening { return; }
        if !h.fresh(now) {
            self.stop(now, Some(h.error.unwrap_or("stale hand feedback")));
            return;
        }
        if matches!(self.phase, Closing | Verify) && now-self.since >= CLOSING_TIMEOUT {
            return self.stop(now, Some("grasp timeout"));
        }
        if self.phase == Closing && h.success == self.token {
            if !self.automatic {
                self.enter(Manual, now);
                return;
            }
            self.window = Window::default();
            self.phase = Verify; // shared five-second deadline
        }
        if matches!(self.phase, Verify | Return | Settling) {
            if h.success != self.token || !h.held || !self.grip.is_some_and(|g| g.accepts(h.width)) {
                self.stop(now, Some("grasp unconfirmed or lost"));
            } else if self.phase == Verify && self.window.add(h.stamp.unwrap(), h.width) {
                self.enter(Return, now);
            }
        }
    }

    fn settled(&mut self, now: Instant, pose: Pose, joints_still: bool) -> bool {
        if !joints_still || !self.tracker.idle() {
            self.still = None;
            return false;
        }
        if let Some((t, anchor)) = self.still {
            if near(&pose, &anchor) { return now - t >= STILL_TIME; }
        }
        self.still = Some((now, pose));
        false
    }

    pub fn tick(&mut self, now: Instant, pad: PadControls, fresh: bool,
                pose: Pose, joints_still: bool) {
        self.target = [0.;6];
        let a = pad.a && !self.previous.a;
        let x = pad.x && !self.previous.x;
        self.previous = pad;
        if self.phase == Fault { return; }
        if !valid(&pose) { return self.stop(now, Some("invalid measured pose")); }
        if !fresh && (self.phase != Stop && self.phase != Manual || self.opening) {
            return self.stop(now, Some("controller lost"));
        }
        if fresh && x && self.phase != Stop { return self.stop(now, None); }
        let elapsed = now - self.since;
        if self.phase == Stop {
            if self.settled(now, pose, joints_still) {
                self.enter(Manual, now);
            } else if elapsed >= SETTLE_TIMEOUT { self.stop(now, Some("stop timeout")); }
            return;
        }
        if !fresh {
            self.armed = false;
            self.pressed = None;
            return;
        }
        if (self.phase != Manual || self.opening) && !self.hand.fresh(now) {
            return self.stop(now, Some(self.hand.error.unwrap_or("hand feedback timeout")));
        }
        if matches!(self.phase, Advance | Braking | Closing | Verify | Return | Settling) && self.automatic {
            let (along, lateral, distance) = project(&self.start, &pose);
            if lateral > RETURN_TOLERANCE_M || (along <= 0.0 && distance > RETURN_TOLERANCE_M) {
                return self.stop(now, Some("path deviation or overshoot"));
            }
        }
        if self.automatic && matches!(self.phase, Prepare | Advance | Braking) && !self.ready(now) {
            return self.stop(now, Some("gripper no longer ready"));
        }
        if self.phase == Advance && elapsed >= ADVANCE_TIMEOUT {
            return self.stop(now, Some("advance timeout"));
        }
        if self.phase == Manual && !self.armed && !self.opening {
            self.armed = pad.neutral();
            if self.armed && self.reason == "operator stop" { self.reason = ""; }
            return;
        }

        if matches!(self.phase, Manual | Advance) {
            if pad.b {
                let t = *self.pressed.get_or_insert(now);
                if !self.opening && now - t >= B_LONG_PRESS {
                    if !self.hand.fresh(now) || self.hand.busy {
                        return self.stop(now, Some("cannot open gripper"));
                    }
                    self.enter(Manual, now);
                    self.automatic = false;
                    self.opening = true;
                    self.action = Some(Action::Open);
                }
                return;
            }
            if self.opening {
                self.opening = false;
                self.armed = false;
                self.pressed = None;
                self.action = Some(Action::Halt);
                return;
            }
            if self.pressed.take().is_some() {
                if !self.hand.fresh(now) || self.hand.busy {
                    return self.stop(now, Some("cannot close gripper"));
                }
                self.automatic = self.phase == Advance;
                self.enter(Braking, now);
                return;
            }
        }
        match self.phase {
            Manual if a => {
                if self.ready(now) {
                    self.automatic = true;
                    self.enter(Prepare, now);
                    self.reason = "";
                } else {
                    self.reason = "auto disabled: check grip range and hand";
                    self.armed = false;
                }
            }
            Manual => {
                let (x,y) = stick_radial(pad.lx,pad.ly);
                let (rx,ry) = stick_radial(pad.rx,pad.ry);
                self.target[0] = -y * MAX_LINEAR_SPEED_M_S;
                self.target[1] = -x * MAX_LINEAR_SPEED_M_S;
                if pad.y { self.target[2] = MAX_VERTICAL_SPEED_M_S; }
                for i in 0..3 {
                    self.target[i+3] = (-ry*pose[i]+rx*pose[i+4]+(pad.rt-pad.lt)*pose[i+8])
                        * MAX_ANGULAR_SPEED_DEG_S.to_radians();
                }
            }
            Prepare | Braking => {
                if elapsed >= SETTLE_TIMEOUT { return self.stop(now, Some("settle timeout")); }
                if self.settled(now, pose, joints_still) {
                    if self.phase == Prepare {
                        self.start = pose;
                        self.enter(Advance, now);
                    } else {
                        self.token += 1;
                        self.action = Some(Action::Close(self.token));
                        self.enter(Closing, now);
                    }
                }
            }
            Advance => self.translate(MAX_LINEAR_SPEED_M_S),
            Closing | Verify => {
                if elapsed >= CLOSING_TIMEOUT { self.stop(now, Some("grasp timeout")); }
            }
            Return | Settling => {
                let (along, lateral, distance) = project(&self.start, &pose);
                if elapsed >= RETURN_TIMEOUT { return self.stop(now, Some("return timeout")); }
                if distance <= RETURN_TOLERANCE_M {
                    self.phase = Settling;
                    if self.settled(now, pose, joints_still) {
                        self.automatic = false;
                        self.enter(Manual, now);
                    }
                } else {
                    self.still = None;
                    self.phase = Return;
                    let axial = |v: Twist| (0..3).map(|i| self.start[i+8]*v[i]).sum::<f64>();
                    let speed = approach(along,lateral,axial(self.tracker.v),axial(self.tracker.a));
                    self.translate(-speed);
                }
            }
            Stop | Fault => {}
        }
    }

    fn translate(&mut self, speed: f64) {
        for i in 0..3 { self.target[i] = self.start[i+8]*speed; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pose() -> Pose {
        let mut p = [0.;16];
        for i in [0,5,10,15] { p[i] = 1.; }
        p
    }

    fn fixture(t: Instant) -> Controller {
        let mut c = Controller::new(t, Some(Grip {min: 0.015,max: 0.030}));
        c.hand = Hand {stamp:Some(t), width:0.022, max:0.08, held:true, ..Hand::default()};
        c.start = pose();
        c
    }

    fn step(c: &mut Controller, t: Instant, p: Pose, pad: PadControls, still: bool) {
        let h = Hand {stamp:Some(t), ..c.hand};
        c.sample(t,h);
        c.tick(t,pad,true,p,still);
    }

    #[test]
    fn full_cycle_requires_stillness_and_distinct_feedback() {
        let base = Instant::now();
        let t = |ms| base + Duration::from_millis(ms);
        let mut c = fixture(base);
        let idle = PadControls::default();
        let mut p = pose();
        step(&mut c,t(0),p,idle,true);
        step(&mut c,t(1),p,PadControls{a:true,..idle},false);
        step(&mut c,t(120),p,idle,false);
        assert_eq!(c.phase, Prepare);
        p[12] = 0.1;
        step(&mut c,t(130),p,idle,true);
        step(&mut c,t(230),p,idle,true);
        assert_eq!(c.start,p);
        assert_eq!(c.phase,Advance);
        p[14] = 0.025;
        step(&mut c,t(300),p,PadControls{b:true,..idle},false);
        step(&mut c,t(350),p,idle,false);
        step(&mut c,t(450),p,idle,false);
        assert_eq!(c.phase,Braking);
        assert!(c.action.is_none());
        step(&mut c,t(460),p,idle,true);
        step(&mut c,t(560),p,idle,true);
        assert!(matches!(c.action.take(),Some(Action::Close(1))));
        step(&mut c,t(570),p,idle,true);
        assert_eq!(c.phase,Closing);
        c.hand.success = 1;
        for ms in [580,580,680,780,880,980] { step(&mut c,t(ms),p,idle,true); }
        assert_eq!(c.phase,Verify);
        step(&mut c,t(990),p,idle,true);
        assert_eq!(c.phase,Return);
        assert!(c.target[2]<0.);
        p[14] = 0.;
        step(&mut c,t(1090),p,idle,true);
        assert_eq!(c.phase,Settling);
        step(&mut c,t(1190),p,idle,true);
        assert_eq!(c.phase,Manual);
        assert!(!c.armed);
    }

    #[test]
    fn failure_latches_and_never_replays_close() {
        let t = Instant::now();
        for phase in [Closing,Verify,Return,Settling] {
            for (held,width) in [(false,0.022),(true,0.),(true,0.04)] {
                let mut c = fixture(t);
                c.automatic = true;
                c.token = 1;
                c.phase = phase;
                c.sample(t,Hand{held,width,success:1,..c.hand});
                assert_eq!(c.phase,Fault);
                let reason = c.reason;
                c.stop(t,None);
                assert_eq!(reason,c.reason);
                assert!(matches!(c.action,Some(Action::Halt)));
            }
        }
    }

    #[test]
    fn disconnect_and_operator_stop_are_distinct() {
        let t = Instant::now();
        for phase in [Prepare,Advance,Braking,Closing,Verify,Return,Settling] {
            for fresh in [true,false] {
                let mut c = fixture(t);
                c.phase = phase;
                c.tick(t,PadControls{x:true,..Default::default()},fresh,pose(),true);
                assert_eq!(c.phase,if fresh { Stop } else { Fault });
                assert!(matches!(c.action,Some(Action::Halt)));
                assert_eq!(c.target,[0.;6]);
            }
        }
    }

    #[test]
    fn stale_timeout_and_path_errors() {
        let t = Instant::now();
        for (phase,ms,x,z) in [(Closing,5001,0.,0.),(Return,12001,0.,0.1),
            (Return,1,0.00011,0.1),(Return,1,0.,-0.00011),(Prepare,2001,0.,0.)] {
            let mut c = fixture(t);
            c.automatic = true;
            c.phase = phase;
            c.token = 1;
            let mut p = pose();
            p[12] = x;
            p[14] = z;
            let now = t + Duration::from_millis(ms);
            c.hand.stamp = Some(now);
            c.tick(now,PadControls::default(),true,p,true);
            assert_eq!(c.phase,Fault);
        }
        let mut c = fixture(t);
        c.phase = Advance;
        c.tick(t+Duration::from_secs(1),PadControls::default(),true,pose(),true);
        assert_eq!(c.phase,Fault);
    }

    #[test]
    fn auto_requires_limits_and_fresh_hand() {
        let t = Instant::now();
        for no_limits in [true,false] {
            let mut c = fixture(t);
            if no_limits { c.grip = None; } else { c.hand = Hand::default(); }
            c.armed = true;
            c.tick(t,PadControls{a:true,..Default::default()},true,pose(),true);
            assert_eq!(c.phase,Manual);
            assert!(!c.armed);
        }
    }

    #[test]
    fn integrated_return_with_lateral_offset() {
        for offset in [0.,0.00006,0.0000999] {
            let t = Instant::now();
            let mut c = fixture(t);
            c.phase = Return;
            c.automatic = true;
            c.token = 1;
            c.hand.success = 1;
            let mut p = pose();
            p[12] = offset;
            p[14] = 0.2;
            for i in 0..12000 {
                let now = t+Duration::from_millis(i);
                step(&mut c,now,p,PadControls::default(),true);
                let v = c.command(0.001);
                assert_eq!(v[0],0.);
                p[14] += v[2]*0.001;
                if c.phase == Manual { break; }
            }
            assert_eq!(c.phase,Manual);
            assert!(project(&c.start,&p).2 <= RETURN_TOLERANCE_M);
        }
    }

    #[test]
    fn shared_return_cases() {
        let t = Instant::now();
        for row in include_str!("../../XboxArm/return_cases.csv").lines().skip(1) {
            let mut cols = row.split(',');
            let mut p = pose();
            p[14] = cols.next().unwrap().parse().unwrap();
            p[12] = cols.next().unwrap().parse().unwrap();
            let mut c = fixture(t);
            c.phase = Return;
            c.automatic = true;
            c.tick(t, PadControls::default(), true, p, true);
            match cols.next().unwrap() {
                "return" => assert!(c.phase == Return && c.target[2] < 0.),
                "arrived" => assert_eq!(c.phase, Settling),
                "stop" => assert_eq!(c.phase, Fault),
                _ => panic!("bad fixture"),
            }
        }
    }

    #[test]
    fn long_press_cancels_advance_and_release_halts_open() {
        let t = Instant::now();
        let mut c = fixture(t);
        c.phase = Advance;
        c.automatic = true;
        let b = PadControls { b:true, ..Default::default() };
        step(&mut c,t,pose(),b,true);
        step(&mut c,t+B_LONG_PRESS,pose(),b,true);
        assert_eq!(c.phase,Manual);
        assert!(matches!(c.action.take(),Some(Action::Open)));
        step(&mut c,t+Duration::from_millis(520),pose(),PadControls::default(),true);
        assert!(matches!(c.action,Some(Action::Halt)));
        assert!(!c.armed);
    }

    #[test]
    fn stale_reply_and_jitter_do_not_authorize_return() {
        let t = Instant::now();
        let mut c = fixture(t);
        c.phase = Closing;
        c.automatic = true;
        c.token = 2;
        c.sample(t,Hand{success:1,..c.hand});
        assert_eq!(c.phase,Closing);
        for i in 1..=50 {
            let now = t+Duration::from_millis(i*100);
            let width = if i%2 == 0 { 0.020 } else { 0.022 };
            c.sample(now,Hand{stamp:Some(now),width,success:2,..c.hand});
            assert_ne!(c.phase,Return);
        }
        assert_eq!(c.phase,Fault);
    }

    #[test]
    fn oblique_path_and_invalid_pose() {
        let t = Instant::now();
        let mut c = fixture(t);
        let mut p = pose();
        p[0] = 0.8;
        p[2] = -0.6;
        p[8] = 0.6;
        p[10] = 0.8;
        c.start = p;
        c.automatic = true;
        c.phase = Advance;
        for _ in 0..300 {
            c.tick(t,PadControls::default(),true,p,true);
            let v = c.command(0.001);
            assert!((v[0]*0.8-v[2]*0.6).abs() < 1e-10);
        }
        p[0] = f64::NAN;
        c.tick(t,PadControls::default(),true,p,true);
        assert_eq!(c.phase,Fault);
    }
}
