use crate::config::*;
use crossbeam_queue::ArrayQueue;
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpStream, UdpSocket, ToSocketAddrs};
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use std::time::{Duration, Instant};
use std::thread;
use franka_rust::types::gripper_types::{
    Command as GripperCommand, ConnectData, ConnectStatus, GraspData, MoveData, Request, Response,
    Status as GripperStatus,
};
use franka_rust::{FRANKA_GRIPPER_VERSION, PORT_GRIPPER_COMMAND, PORT_GRIPPER_UDP};
use serde::{Serialize, de::DeserializeOwned};

/// Minimal Franka Hand TCP client. Unlike the blocking `FrankaGripper` helper,
/// Move is sent without waiting for its terminal response, so a Stop request
/// can be sent immediately when B is released during hold-to-open.
struct RawGripper {
    writer: TcpStream,
    reader: TcpStream,
    udp: UdpSocket,
    read_buffer: Vec<u8>,
    pending: VecDeque<(u32, Vec<u8>)>,
    next_id: u32,
}

impl RawGripper {
    fn connect(ip: &str) -> Result<Self, String> {
        let udp = UdpSocket::bind(("0.0.0.0", PORT_GRIPPER_UDP))
            .or_else(|_| UdpSocket::bind(("0.0.0.0", 0)))
            .map_err(|error| error.to_string())?;
        let udp_port = udp.local_addr().map_err(|error| error.to_string())?.port();
        udp.set_nonblocking(true).map_err(|e| e.to_string())?;
        let addr = (ip, PORT_GRIPPER_COMMAND).to_socket_addrs()
            .map_err(|e| e.to_string())?.find(|a| a.is_ipv4()).ok_or("no IPv4 address")?;
        let reader = TcpStream::connect_timeout(&addr, Duration::from_secs(2))
            .map_err(|error| error.to_string())?;
        reader.set_write_timeout(Some(Duration::from_millis(100))).map_err(|e| e.to_string())?;
        reader.set_nodelay(true).map_err(|error| error.to_string())?;
        reader
            .set_read_timeout(Some(Duration::from_millis(5)))
            .map_err(|error| error.to_string())?;
        let writer = reader.try_clone().map_err(|error| error.to_string())?;
        let mut gripper = Self {
            writer,
            reader,
            udp,
            read_buffer: Vec::with_capacity(1024),
            pending: VecDeque::new(),
            next_id: 0,
        };
        let id = gripper.send_request::<{ GripperCommand::Connect }, ConnectData>(
            ConnectData {
                version: FRANKA_GRIPPER_VERSION,
                udp_port,
            },
        )?;
        let start = Instant::now();
        let status = loop {
            gripper.poll_frames()?;
            if let Some(reply) = gripper.take_response::<{ GripperCommand::Connect }, ConnectStatus>(id)? {
                break reply;
            }
            if start.elapsed() >= Duration::from_secs(2) { return Err("handshake timeout".into()); }
        };
        if matches!(status.status, GripperStatus::Success) {
            Ok(gripper)
        } else {
            Err("gripper connect was not successful".to_string())
        }
    }

    fn send_request<const C: GripperCommand, D: Serialize>(
        &mut self,
        data: D,
    ) -> Result<u32, String> {
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let id = self.next_id;
        let mut request = Request::<C, D>::from(data);
        request.header.command_id = id;
        let bytes = bincode::serialize(&request).map_err(|error| error.to_string())?;
        self.writer
            .write_all(&bytes)
            .map_err(|error| error.to_string())?;
        self.writer.flush().map_err(|error| error.to_string())?;
        Ok(id)
    }

    fn poll_frames(&mut self) -> Result<(), String> {
        let mut temp = [0_u8; 1024];
        for _ in 0..8 {
            match self.reader.read(&mut temp) {
                Ok(0) => return Err("gripper TCP connection closed".to_string()),
                Ok(count) => { self.read_buffer.extend_from_slice(&temp[..count]); break; }
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    break;
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error.to_string()),
            }
        }
        loop {
            if self.read_buffer.len() < 10 {
                break;
            }
            let size = u32::from_le_bytes(self.read_buffer[6..10].try_into().unwrap()) as usize;
            if !(10..=1024 * 1024).contains(&size) {
                return Err(format!("invalid gripper response frame size {size}"));
            }
            if self.read_buffer.len() < size {
                break;
            }
            let frame: Vec<u8> = self.read_buffer.drain(..size).collect();
            let id = u32::from_le_bytes(frame[2..6].try_into().unwrap());
            self.pending.push_back((id, frame));
        }
        Ok(())
    }

    fn take_response<const C: GripperCommand, S: DeserializeOwned>(
        &mut self,
        id: u32,
    ) -> Result<Option<S>, String> {
        let Some(index) = self.pending.iter().position(|(frame_id, _)| *frame_id == id) else {
            return Ok(None);
        };
        let (_, frame) = self.pending.remove(index).unwrap();
        let response: Response<C, S> =
            bincode::deserialize(&frame).map_err(|error| error.to_string())?;
        Ok(Some(response.status))
    }

}

#[derive(Clone, Copy, Debug)]
pub enum Action { Close(u64), Open, Halt }

#[derive(Clone, Copy, Default, Debug)]
pub struct Hand {
    pub stamp: Option<Instant>,
    pub width: f64,
    pub max: f64,
    pub held: bool,
    pub success: u64,
    pub error: Option<&'static str>,
    pub busy: bool,
}

impl Hand {
    pub fn fresh(&self, now: Instant) -> bool {
        self.error.is_none() && self.stamp.is_some_and(|t| now.saturating_duration_since(t) <= FEEDBACK_TIMEOUT)
    }
}

// Packed research_interface/gripper/types.h GripperState, little endian.
// Ignore duplicate or reordered datagrams, including across u32 rollover.
fn decode(buf: &[u8], last: &mut Option<u32>, h: &mut Hand) -> Result<bool, &'static str> {
    if buf.len() != 23 || buf[20] > 1 { return Err("bad hand packet"); }
    let id = u32::from_le_bytes(buf[0..4].try_into().unwrap());
    if last.is_some_and(|old| (id.wrapping_sub(old) as i32) <= 0) { return Ok(false); }
    let width = f64::from_le_bytes(buf[4..12].try_into().unwrap());
    let max = f64::from_le_bytes(buf[12..20].try_into().unwrap());
    if !(width >= 0.0 && max > 0.0 && max.is_finite() && width <= max + 0.001) {
        return Err("invalid hand width");
    }
    *last = Some(id);
    h.width = width;
    h.max = max;
    h.held = buf[20] == 1;
    h.stamp = Some(Instant::now());
    Ok(true)
}

pub struct Link {
    commands: ArrayQueue<Action>,
    pub samples: ArrayQueue<Hand>,
    shutdown: AtomicBool,
}

impl Link {
    pub fn start(ip: String, grip: Option<Grip>) -> (Arc<Self>, thread::JoinHandle<()>) {
        let link = Arc::new(Self {
            commands: ArrayQueue::new(4), samples: ArrayQueue::new(512),
            shutdown: AtomicBool::new(false),
        });
        let worker = link.clone();
        let join = thread::spawn(move || {
            let mut raw = match RawGripper::connect(&ip) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("gripper unavailable: {e}");
                    worker.report("gripper unavailable");
                    return;
                }
            };
            let result = worker.run(&mut raw, grip);
            let _ = raw.send_request::<{GripperCommand::Stop}, ()>(());
            if let Err(e) = result {
                eprintln!("gripper error: {e}");
                worker.report("gripper communication or command failure");
            }
        });
        (link, join)
    }

    fn report(&self, error: &'static str) {
        self.samples.force_push(Hand {error: Some(error), ..Hand::default()});
    }

    pub fn send(&self, action: Action) -> bool {
        if matches!(action, Action::Halt) {
            while self.commands.pop().is_some() {}
        }
        self.commands.push(action).is_ok()
    }

    pub fn shutdown(&self) { self.shutdown.store(true, Ordering::Release); }

    fn run(&self, raw: &mut RawGripper, grip: Option<Grip>) -> Result<(), String> {
        let peer = raw.reader.peer_addr().map_err(|e| e.to_string())?.ip();
        let mut hand = Hand::default();
        let mut last = None;
        let mut pending: Option<(Action, u32, Instant)> = None;
        let mut buf = [0u8; 64];
        while !self.shutdown.load(Ordering::Acquire) {
            if let Some(cmd) = self.commands.pop() {
                if self.shutdown.load(Ordering::Acquire) { break; }
                if !matches!(cmd, Action::Halt) && !hand.fresh(Instant::now()) {
                    return Err("stale hand data before dispatch".into());
                }
                if pending.is_some() && !matches!(cmd, Action::Halt) {
                    return Err("overlapping hand commands".into());
                }
                hand.success = 0;
                let id = match cmd {
                    Action::Halt => raw.send_request::<{GripperCommand::Stop}, ()>(())?,
                    Action::Open => raw.send_request::<{GripperCommand::Move}, MoveData>(MoveData {
                        width: GRIPPER_OPEN_WIDTH_M, speed: GRIPPER_OPEN_SPEED_M_S,
                    })?,
                    Action::Close(_) => {
                        let (width, tolerance) = grip.map_or((GRIPPER_CLOSE_WIDTH_M, 0.01),
                            |g| ((g.max+g.min)/2.0, (g.max-g.min)/2.0));
                        raw.send_request::<{GripperCommand::Grasp}, GraspData>(GraspData {
                            width, epsilon: (tolerance, tolerance),
                            speed: GRIPPER_CLOSE_SPEED_M_S, force: GRIPPER_CLOSE_FORCE_N,
                        })?
                    }
                };
                hand.busy = true;
                pending = Some((cmd, id, Instant::now()));
            }
            raw.poll_frames()?;
            // Drain feedback before consuming a command response. Only future
            // packets can carry that command's successful completion token.
            for _ in 0..128 {
                match raw.udp.recv_from(&mut buf) {
                    Ok((n, src)) if src.ip() == peer => {
                        if decode(&buf[..n], &mut last, &mut hand)? && self.samples.push(hand).is_err() {
                            return Err("hand feedback backlog".into());
                        }
                    }
                    Ok(_) => continue,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(e) => return Err(e.to_string()),
                }
            }
            if let Some((cmd, id, start)) = pending {
                if start.elapsed() >= CLOSING_TIMEOUT { return Err("hand command timeout".into()); }
                let status = match cmd {
                    Action::Open => raw.take_response::<{GripperCommand::Move}, GripperStatus>(id)?,
                    Action::Halt => raw.take_response::<{GripperCommand::Stop}, GripperStatus>(id)?,
                    Action::Close(_) => raw.take_response::<{GripperCommand::Grasp}, GripperStatus>(id)?,
                };
                if let Some(status) = status {
                    if !matches!(status, GripperStatus::Success) {
                        return Err(format!("hand rejected {cmd:?}"));
                    }
                    if let Action::Close(token) = cmd { hand.success = token; }
                    pending = None;
                    hand.busy = false;
                }
            }
            // Responses to superseded requests cannot complete new commands.
            raw.pending.clear();
        }
        Ok(())
    }
}

#[test]
fn decode_fresh_packets_only() {
    let mut last = None;
    let mut h = Hand::default();
    let mut bytes = [0; 23];
    bytes[4..12].copy_from_slice(&0.022_f64.to_le_bytes());
    bytes[12..20].copy_from_slice(&0.08_f64.to_le_bytes());
    bytes[20] = 1;
    assert!(decode(&bytes, &mut last, &mut h).unwrap());
    assert!(h.held && h.width == 0.022);
    assert!(!decode(&bytes, &mut last, &mut h).unwrap());
    assert!(decode(&bytes[..22], &mut last, &mut h).is_err());
    bytes[0] = 1;
    bytes[4..12].copy_from_slice(&f64::NAN.to_le_bytes());
    assert!(decode(&bytes, &mut last, &mut h).is_err());
}
