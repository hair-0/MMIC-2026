//! SDL2 owns physical mappings. No robot connection is created by either diagnostic.
use crate::config::{PAD_STALE_MS, STICK_DEADZONE, TRIGGER_RELEASE_THRESHOLD};
use crossbeam_queue::ArrayQueue;
use std::{
    ffi::{CStr, c_char, c_void},
    sync::{Arc, atomic::{AtomicBool, Ordering}},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Default)]
pub struct PadControls {
    pub lx: f64,
    pub ly: f64,
    pub rx: f64,
    pub ry: f64,
    pub x: bool,
    pub a: bool,
    pub b: bool,
    pub y: bool,
    pub lt: f64,
    pub rt: f64,
    pub buttons: [u8; 15],
}

impl PadControls {
    fn new(axes: [i16; 6], buttons: [u8; 15]) -> Self {
        let [lx, ly, rx, ry, lt, rt] = axes.map(|n| (n as f64 / 32767.).max(-1.));
        Self {
            lx, ly, rx, ry, lt: lt.max(0.), rt: rt.max(0.),
            a: buttons[0] != 0, b: buttons[1] != 0,
            x: buttons[2] != 0, y: buttons[3] != 0, buttons,
        }
    }

    pub fn neutral(&self) -> bool {
        self.lx.hypot(self.ly) <= STICK_DEADZONE && self.rx.hypot(self.ry) <= STICK_DEADZONE
            && self.lt < TRIGGER_RELEASE_THRESHOLD && self.rt < TRIGGER_RELEASE_THRESHOLD
            && !self.a && !self.b && !self.x && !self.y
    }
}

#[repr(C)]
struct Device {
    index: i32, instance: i32, axes: i32, buttons: i32, hats: i32, mapped: i32,
    guid: [c_char; 33], name: [c_char; 256],
}

// native/pad.h. C copies bounded, nul-terminated strings. Handles never cross
// threads and are released before shutting down the controller subsystem.
unsafe extern "C" {
    fn mmic_init() -> i32;
    fn mmic_shutdown();
    fn mmic_error() -> *const c_char;
    fn mmic_count() -> i32;
    fn mmic_info(index: i32, d: *mut Device) -> i32;
    fn mmic_open(index: i32, instance: i32) -> *mut c_void;
    fn mmic_close(handle: *mut c_void);
    fn mmic_read(handle: *mut c_void, axes: *mut i16, buttons: *mut u8) -> i32;
}

fn error() -> String {
    unsafe { CStr::from_ptr(mmic_error()) }.to_string_lossy().into_owned()
}

struct Sdl;
impl Sdl {
    fn init() -> Result<Self, String> {
        if unsafe { mmic_init() } != 0 { return Err(error()); }
        Ok(Self)
    }

    fn devices(&self) -> Result<Vec<Device>, String> {
        let n = unsafe { mmic_count() };
        if n < 0 { return Err(error()); }
        let mut devices = Vec::new();
        for index in 0..n {
            let mut d: Device = unsafe { std::mem::zeroed() };
            if unsafe { mmic_info(index, &mut d) } == 0 {
                devices.push(d);
            } else {
                eprintln!("SDL device {index}: {}", error());
            }
        }
        Ok(devices)
    }
}

impl Drop for Sdl {
    fn drop(&mut self) { unsafe { mmic_shutdown() } }
}

impl Device {
    fn describe(&self) {
        let name = unsafe { CStr::from_ptr(self.name.as_ptr()) }.to_string_lossy();
        let guid = unsafe { CStr::from_ptr(self.guid.as_ptr()) }.to_string_lossy();
        println!("[{}] {name} GUID={guid} instance={} axes={} buttons={} hats={} SDL mapped={}",
            self.index, self.instance, self.axes, self.buttons, self.hats, self.mapped != 0);
    }
}

struct Controller(*mut c_void);
impl Drop for Controller {
    fn drop(&mut self) { unsafe { mmic_close(self.0) } }
}

impl Controller {
    fn read(&self) -> Option<PadControls> {
        let mut axes = [0; 6];
        let mut buttons = [0; 15];
        let rc = unsafe { mmic_read(self.0, axes.as_mut_ptr(), buttons.as_mut_ptr()) };
        (rc == 0).then(|| PadControls::new(axes, buttons))
    }
}

pub fn list() -> Result<(), String> {
    let sdl = Sdl::init()?;
    let devices = sdl.devices()?;
    if devices.is_empty() { println!("No SDL devices visible"); }
    for d in devices { d.describe(); }
    Ok(())
}

pub fn arguments(args: &[String]) -> Result<(Option<i32>, Vec<String>), &'static str> {
    let mut index = None;
    let mut rest = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--device" {
            if index.is_some() { return Err("duplicate --device"); }
            index = Some(args.next().and_then(|s| s.parse::<i32>().ok())
                .filter(|n| *n >= 0).ok_or("expected --device INDEX")?);
        } else { rest.push(arg.clone()); }
    }
    Ok((index, rest))
}

#[derive(Clone, Copy)]
pub struct Sample {
    pub pad: PadControls,
    pub timestamp: Instant,
}

impl Sample {
    pub fn age(self, now: Instant) -> u64 {
        now.saturating_duration_since(self.timestamp).as_millis() as u64
    }
}

pub struct Input {
    // A producer can replace an obsolete sample, but removal is latched
    // separately so reconnects cannot silently re-enable a held stick.
    queue: ArrayQueue<Sample>,
    disconnected: AtomicBool,
    done: AtomicBool,
}

impl Input {
    pub fn next(&self, last: &mut Option<Sample>) {
        if self.disconnected.swap(false, Ordering::AcqRel) {
            *last = None;
        } else if let Some(sample) = self.queue.pop() {
            *last = Some(sample);
        }
    }

    fn detach(&self) {
        self.queue.pop();
        self.disconnected.store(true, Ordering::Release);
    }

    pub fn shutdown(&self) { self.done.store(true, Ordering::Release); }

    fn pump(&self, index: Option<i32>) -> Result<(), String> {
        let sdl = Sdl::init()?;
        let mut selected = None;
        let mut waiting = false;
        while !self.done.load(Ordering::Acquire) {
            let devices = sdl.devices()?;
            // Never bind to a different model after a hotplug index change.
            let candidates: Vec<_> = devices.iter().filter(|d| match selected {
                Some(guid) => d.guid == guid,
                None => index.map_or(d.mapped != 0, |i| i == d.index),
            }).collect();
            if candidates.is_empty() {
                if !waiting {
                    for d in &devices { d.describe(); }
                    eprintln!("Waiting for selected SDL controller. Check connection, permissions and mapping.");
                    waiting = true;
                }
                thread::sleep(Duration::from_millis(150));
                continue;
            }
            if candidates.len() != 1 {
                for d in candidates { d.describe(); }
                return Err("Ambiguous controller. Select --device INDEX or unplug duplicates.".into());
            }
            let d = candidates[0];
            d.describe();
            if d.mapped == 0 { return Err("no SDL GameController mapping for this GUID".into()); }
            let raw = unsafe { mmic_open(d.index, d.instance) };
            if raw.is_null() { return Err(error()); }
            let controller = Controller(raw);
            selected = Some(d.guid);
            waiting = false;
            while !self.done.load(Ordering::Acquire) {
                let timestamp = Instant::now();
                let Some(pad) = controller.read() else {
                    self.detach();
                    eprintln!("Controller disconnected. Awaiting same GUID and neutral input.");
                    break;
                };
                self.queue.force_push(Sample { pad, timestamp });
                thread::sleep(Duration::from_millis(20).saturating_sub(timestamp.elapsed()));
            }
        }
        Ok(())
    }
}

pub fn start(index: Option<i32>) -> (Arc<Input>, thread::JoinHandle<Result<(), String>>) {
    let input = Arc::new(Input {
        queue: ArrayQueue::new(1), disconnected: AtomicBool::new(false), done: AtomicBool::new(false),
    });
    let worker = input.clone();
    let handle = thread::spawn(move || {
        let result = worker.pump(index);
        worker.detach();
        result
    });
    (input, handle)
}

pub fn diagnostic(index: Option<i32>) -> Result<(), String> {
    println!("SDL2 GameController diagnostics only. Ctrl+C exits.");
    let (input, worker) = start(index);
    let mut last: Option<Sample> = None;
    let mut ready = false;
    let mut count = 0_u32;
    let mut since = Instant::now();
    while !worker.is_finished() {
        let previous = last.map(|s| s.timestamp);
        input.next(&mut last);
        let now = Instant::now();
        if let Some(sample) = last {
            if previous != Some(sample.timestamp) { count += 1; }
            let age = sample.age(now);
            let pad = sample.pad;
            if age > PAD_STALE_MS || pad.x { ready = false; }
            else if pad.neutral() { ready = true; }
            if now-since >= Duration::from_millis(200) {
                println!("LS {:+.3} {:+.3} RS {:+.3} {:+.3} LT {:.3} RT {:.3} ABXY {:?} LB/RB {:?} buttons {:?} {:.1} Hz age {} ms neutral={} ready={} stale={}",
                    pad.lx,pad.ly,pad.rx,pad.ry,pad.lt,pad.rt,&pad.buttons[..4],
                    &pad.buttons[9..11],pad.buttons,count as f64/(now-since).as_secs_f64(),
                    age,pad.neutral(),ready,age > PAD_STALE_MS);
                since = now;
                count = 0;
            }
        } else {
            ready = false;
            since = now;
            count = 0;
        }
        thread::sleep(Duration::from_millis(3));
    }
    worker.join().map_err(|_| "SDL reader failed".to_owned())?

}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn logical_axes_and_button_order() {
        let mut b = [0;15];
        b[2] = 1;
        let p = PadControls::new([-32768,32767,0,0,-1,32767], b);
        assert_eq!((p.lx,p.ly,p.lt,p.rt),(-1.,1.,0.,1.));
        assert!(p.x && !p.a && !p.neutral());
        assert!(PadControls::default().neutral());
    }

    #[test]
    fn device_args_are_explicit() {
        let args = ["--device","2","localhost"].map(String::from);
        let (index, rest) = arguments(&args).unwrap();
        assert_eq!(index, Some(2));
        assert_eq!(rest, ["localhost"]);
        assert!(arguments(&["--device".into(), "-1".into()]).is_err());
    }
}
