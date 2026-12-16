//! Xbox hardware adapter. The callback only exchanges fixed-size samples.
use crate::{config::*, gripper::Link, input::*, motion::Pose, state_machine::{Controller, Phase}, telemetry::Log};
use franka_rust::FrankaEmika;
use robot_behavior::{Robot, RobotResult, behavior::*};
use std::{sync::{Arc, atomic::{AtomicBool, Ordering}}, thread, time::{Instant,Duration}};

pub fn run(ip: &str, grip: Option<Grip>, device: Option<i32>) -> RobotResult<()> {
    let quit = Arc::new(AtomicBool::new(false));
    let guard = crate::wasd::RawModeGuard::new()?;
    let keys = crate::wasd::spawn_quit_listener(quit.clone());
    let (xbox, worker_input) = crate::input::start(device);
    let result = (|| -> RobotResult<()> {
        println!("Waiting for Xbox controller. Q/Esc/Ctrl+C to quit.");
        let mut last_input = None;
        while !quit.load(Ordering::Acquire) {
            xbox.next(&mut last_input);
            if last_input.is_some_and(|sample| sample.age(Instant::now()) <= PAD_STALE_MS) { break; }
            if worker_input.is_finished() { return Err(crate::invalid("SDL reader exited")); }
            thread::sleep(Duration::from_millis(50));
        }
        if quit.load(Ordering::Acquire) { return Ok(()); }
        println!("X soft stop | A prepare | B tap grasp / hold open | grip limits (m) {grip:?}");
        println!("scheduling: {}", crate::wasd::boost_scheduling_priority());
        let mut robot = FrankaEmika::new(ip);
        if grip.is_none() { println!("Manual only. Set both grip limits to enable A."); }
        crate::check_ready_to_move(&robot.read_state()?)?;
        robot.set_default_behavior()?;
        let (log, logger) = Log::start().map_err(|e| crate::invalid(e.to_string()))?;
        let hand_ip = std::env::var("FRANKA_GRIPPER_IP").unwrap_or_else(|_| ip.into());
        let (link, worker) = Link::start(hand_ip, grip);
        let base = Instant::now();
        let mut control = Controller::new(base, grip);
        #[cfg(target_os = "linux")]
        let mut stream = crate::status_stream::Stream::start();
        let mut previous_q: Option<[f64;7]> = None;
        let mut exiting = false;
        let outcome = robot.control_with::<CartesianVelocityControl<7>, _>(|obs, period| {
            let now = Instant::now();
            let raw_dt = period.as_secs_f64();
            let dt = if period.is_zero() { 0.001 } else { raw_dt.clamp(0.0005,0.01) };
            let pose: Pose = obs.flange.meas.pose.as_ref().map(|p| {
                let m = p.homo();
                std::array::from_fn(|i| m[i])
            }).unwrap_or([f64::NAN;16]);
            // Estimate measured joint velocity from successive measured joint
            // positions. Never substitute desired joints or command velocity.
            let q: Option<[f64; 7]> = obs.joint.meas.q.as_ref().map(|q| std::array::from_fn(|i| q[i]));
            let still = match (q, previous_q) {
                (Some(a),Some(b)) if raw_dt > 0. && raw_dt <= 0.01 =>
                    (0..7).all(|i| (a[i]-b[i]).abs() <= crate::MAX_START_SPEED_RAD_S*raw_dt),
                _ => false,
            };
            previous_q = q;
            if q.is_none_or(|q| q.iter().any(|x| !x.is_finite())) {
                control.stop(now,Some("missing joint feedback"));
            }
            xbox.next(&mut last_input);
            let (pad,age) = last_input.map(|s| (s.pad, s.age(now)))
                .unwrap_or((PadControls::default(),u64::MAX));
            if quit.load(Ordering::Acquire) && !exiting {
                exiting = true;
                control.stop(now,None);
            }
            for _ in 0..32 {
                let Some(hand) = link.samples.pop() else { break; };
                control.sample(now,hand);
            }
            if !exiting {
                control.tick(now,pad,age <= PAD_STALE_MS,pose,still);
            }
            if let Some(cmd) = control.action.take() {
                if !link.send(cmd) {
                    control.stop(now,Some("hand command queue full"));
                    link.send(crate::gripper::Action::Halt);
                }
            }
            let command = control.command(dt);
            log.record(&control,pose,(now-base).as_secs_f64(),raw_dt,age);
            #[cfg(target_os = "linux")]
            if let Some(stream) = stream.as_mut() { stream.capture(now, &control, q, pose, pad, age); }
            let end = (exiting || control.phase == Phase::Fault) && control.tracker.idle();
            (command, end)
        });
        link.shutdown();
        log.finish();
        if let Err(e) = &outcome {
            log.fault(&format!("{} FCI error: {e:?}", control.reason));
            eprintln!("FCI fault: {e:?}. Inspect before manual recovery.");
            if let Ok(state) = robot.read_state() {
                eprintln!("mode {:?} last_motion_errors {:?}",state.robot_mode,state.last_motion_errors);
            }
        }
        if control.phase == Phase::Fault && outcome.is_ok() { log.fault(control.reason); }
        if control.phase == Phase::Fault { eprintln!("FAULT: {}", control.reason); }
        let _ = worker.join();
        if !matches!(logger.join(), Ok(Ok(()))) { eprintln!("Session log incomplete"); }
        outcome?;
        if control.phase == Phase::Fault { return Err(crate::invalid(control.reason)); }
        if !exiting { return Err(crate::invalid("unexpected FCI session end")); }
        Ok(())
    })();
    quit.store(true, Ordering::Release);
    xbox.shutdown();
    let _ = keys.join();
    match worker_input.join() {
        Ok(Err(e)) => eprintln!("SDL reader: {e}"),
        Err(_) => eprintln!("SDL reader failed"),
        _ => {}
    }
    drop(guard);
    result
}
