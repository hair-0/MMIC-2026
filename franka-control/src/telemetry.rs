//! A bounded queue isolates terminal and file I/O from the control callback.
use crate::{motion::{Pose, position, project}, state_machine::{Controller, Phase}};
use crossbeam_queue::ArrayQueue;
use std::{fs::OpenOptions, io::{self, Write, BufWriter}, sync::{Arc, atomic::{AtomicBool, AtomicU64, Ordering}}, thread, time::{Duration, SystemTime}};

struct Frame {
    time: f64,
    dt: f64,
    phase: Phase,
    xyz: [f64; 3],
    speed: [f64; 6],
    distance: f64,
    lateral: f64,
    width: f64,
    held: bool,
    age: u64,
    reason: &'static str,
}

pub struct Log {
    path: String,
    frames: ArrayQueue<Frame>,
    done: AtomicBool,
    lost: AtomicU64,
}

impl Log {
    pub fn start() -> io::Result<(Arc<Self>, thread::JoinHandle<io::Result<()>>)> {
        let ts = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
        let path = format!("xbox-{}.csv", ts.as_millis());
        let mut file = BufWriter::new(OpenOptions::new().create_new(true).write(true).open(&path)?);
        println!("Session log: {path}");
        writeln!(file,"t_s,period_ms,phase,x_m,y_m,z_m,vx,vy,vz,wx,wy,wz,error_mm,lateral_mm,gap_mm,held,pad_age_ms,reason")?;
        let log = Arc::new(Self {
            path, frames: ArrayQueue::new(8192), done: AtomicBool::new(false), lost: AtomicU64::new(0),
        });
        let reader = log.clone();
        let join = thread::spawn(move || {
            let mut last = -1.;
            let mut phase = None;
            while !reader.done.load(Ordering::Acquire) || !reader.frames.is_empty() {
                if let Some(f) = reader.frames.pop() {
                    let [x,y,z] = f.xyz;
                    let [a,b,c,d,e,g] = f.speed;
                    writeln!(file,"{:.6},{:.3},{:?},{x},{y},{z},{a},{b},{c},{d},{e},{g},{:.9},{:.9},{:.4},{},{},{}",
                        f.time,f.dt,f.phase,f.distance,f.lateral,f.width,f.held,f.age,f.reason)?;
                    if phase != Some(f.phase) || f.time-last >= 0.25 {
                        println!("{:?} xyz(m) {x:.5} {y:.5} {z:.5} err {:.3} lateral {:.3} gap {:.2} mm held {} dt {:.2} ms pad {} ms {}",
                            f.phase,f.distance,f.lateral,f.width,f.held,f.dt,f.age,f.reason);
                        phase = Some(f.phase);
                        last = f.time;
                        file.flush()?;
                    }
                } else {
                    thread::sleep(Duration::from_millis(5));
                }
            }
            eprintln!("Telemetry frames dropped: {}",reader.lost.load(Ordering::Relaxed));
            file.flush()
        });
        Ok((log,join))
    }

    pub fn record(&self, c: &Controller, pose: Pose, time: f64, dt: f64, age: u64) {
        let (_, lateral, distance) = project(&c.start, &pose);
        let active = c.start[15] != 0.;
        if self.frames.push(Frame {
            phase:c.phase, xyz:position(&pose), time,dt:dt*1000.,speed:c.target,
            distance:if active {distance*1000.} else { f64::NAN },
            lateral:if active {lateral*1000.} else { f64::NAN },
            width:if c.hand.stamp.is_some() {c.hand.width*1000.} else { f64::NAN },
            held:c.hand.held,age,reason:if c.reason.is_empty() { c.hand.error.unwrap_or("") } else { c.reason },
        }).is_err() { self.lost.fetch_add(1, Ordering::Relaxed); }
    }

    pub fn fault(&self, message: &str) {
        let path = std::path::Path::new(&self.path).with_extension("fault.txt");
        if let Err(e) = std::fs::write(path,message) { eprintln!("Fault log failed: {e}"); }
    }

    pub fn finish(&self) { self.done.store(true, Ordering::Release); }
}
