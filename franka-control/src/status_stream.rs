//! Optional Linux-only, send-only telemetry. The realtime callback never opens
//! sockets, serializes data or waits for a subscriber.
use crate::{input::PadControls, motion::Pose, state_machine::{Controller, Phase}};
use crossbeam_queue::ArrayQueue;
use std::{
    os::unix::net::UnixDatagram, path::PathBuf,
    sync::{Arc, atomic::{AtomicBool, AtomicU64, Ordering}},
    thread, time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

struct Snapshot {
    taken: Instant,
    phase: Phase,
    reason: &'static str,
    q: Option<[f64; 7]>,
    pose: Pose,
    pad: PadControls,
    age_ms: u64,
    grip_m: Option<f64>,
    held: bool,
    armed: bool,
}

struct Queue {
    frames: ArrayQueue<Snapshot>,
    dropped: AtomicU64,
    done: AtomicBool,
}

pub struct Stream {
    queue: Arc<Queue>,
    join: Option<thread::JoinHandle<()>>,
    last: Option<(Instant, Phase)>,
}

impl Stream {
    pub fn start() -> Option<Self> {
        let path = PathBuf::from(std::env::var_os("MMIC_STATE_SOCKET")?);
        if path.as_os_str().is_empty() { return None; }
        let queue = Arc::new(Queue {
            frames: ArrayQueue::new(16), dropped: AtomicU64::new(0), done: AtomicBool::new(false),
        });
        let worker = queue.clone();
        let join = thread::spawn(move || {
            if let Err(e) = publish(&worker, path) { eprintln!("ROS telemetry disabled: {e}"); }
        });
        Some(Self { queue, join: Some(join), last: None })
    }

    pub fn capture(&mut self, now: Instant, c: &Controller, q: Option<[f64;7]>,
                   pose: Pose, pad: PadControls, age_ms: u64) {
        if self.last.is_some_and(|(t, phase)| phase == c.phase && now-t < Duration::from_millis(10)) {
            return;
        }
        self.last = Some((now,c.phase));
        let frame = Snapshot {
            taken: now, phase: c.phase, reason: c.reason, q, pose, pad, age_ms,
            grip_m: c.hand.fresh(now).then_some(c.hand.width),
            held: c.hand.held && c.hand.fresh(now), armed: c.armed,
        };
        if self.queue.frames.force_push(frame).is_some() {
            self.queue.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.queue.done.store(true, Ordering::Release);
        if let Some(join) = self.join.take() { let _ = join.join(); }
    }
}

fn publish(queue: &Queue, path: PathBuf) -> std::io::Result<()> {
    let socket = UnixDatagram::unbound()?;
    socket.set_nonblocking(true)?;
    let mut seq = 0_u64;
    let mut failed = 0_u64;
    while !queue.done.load(Ordering::Acquire) || !queue.frames.is_empty() {
        let Some(s) = queue.frames.pop() else {
            thread::sleep(Duration::from_millis(2));
            continue;
        };
        seq += 1;
        let delay = s.taken.elapsed();
        if delay > Duration::from_millis(100) {
            failed += 1;
            continue;
        }
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().saturating_sub(delay);
        let p = s.pad;
        let msg = serde_json::json!({
            "v":1, "seq":seq, "stamp_ns":stamp.as_nanos() as u64,
            "q":s.q, "pose":s.pose, "phase":format!("{:?}", s.phase),
            "armed":s.armed, "reason":s.reason, "gap_m":s.grip_m,"held":s.held,
            "axes":[p.lx,p.ly,p.rx,p.ry,p.lt,p.rt], "buttons":p.buttons,
            "pad_age_ms":s.age_ms, "dropped":failed + queue.dropped.load(Ordering::Relaxed)
        });
        if socket.send_to(msg.to_string().as_bytes(), &path).is_err() { failed += 1; }
    }
    eprintln!("ROS unsent or overwritten frames: {}",failed + queue.dropped.load(Ordering::Relaxed));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_absent_receiver_then_sends_valid_snapshot() {
        let path = std::env::temp_dir().join(format!("mmic-{}-status-test.sock", std::process::id()));
        let queue = Arc::new(Queue {
            frames: ArrayQueue::new(2), dropped: AtomicU64::new(0), done: AtomicBool::new(false),
        });
        let reader = queue.clone();
        let dest = path.clone();
        let worker = thread::spawn(move || publish(&reader, dest).expect("publish test telemetry"));
        let mut stream = Stream { queue, join: Some(worker), last: None };
        let c = Controller::new(Instant::now(), None);
        let mut pose = [0.;16];
        for i in [0,5,10,15] { pose[i] = 1.; }
        let send = |stream: &mut Stream| stream.capture(Instant::now(), &c, Some([0.;7]),
            pose, PadControls::default(), 5);
        send(&mut stream);
        thread::sleep(Duration::from_millis(30));
        let rx = UnixDatagram::bind(&path).unwrap();
        rx.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        send(&mut stream);
        let mut data = [0;8192];
        let n = rx.recv(&mut data).unwrap();
        std::fs::remove_file(path).unwrap();
        let msg: serde_json::Value = serde_json::from_slice(&data[..n]).unwrap();
        assert_eq!(msg["phase"], "Manual");
        assert_eq!(msg["buttons"].as_array().unwrap().len(), 15);
        assert_eq!(msg["q"].as_array().unwrap().len(), 7);
        assert_eq!(msg["v"], 1);
        stream.queue.done.store(true, Ordering::Release);
        stream.join.take().unwrap().join().expect("telemetry worker panicked");
    }
}
