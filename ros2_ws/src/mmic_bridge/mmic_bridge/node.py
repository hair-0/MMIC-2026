"""Receive only. No robot client, command socket, subscriptions or ROS services for motion."""
import fcntl
import os
from pathlib import Path
import socket
import time
import rclpy
from rclpy.node import Node
from .messages import TOPICS, Converter, DiagnosticStatus, decode, diagnostics


class Receiver:
    def __init__(self, path):
        self.path = Path(path)
        self.lock = self.path.with_suffix('.lock').open('a')
        fcntl.flock(self.lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        if self.path.is_socket():
            self.path.unlink()
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM)
        self.sock.setblocking(False)
        try:
            self.sock.bind(str(self.path))
        except OSError:
            self.sock.close()
            self.lock.close()
            raise
        self.path.chmod(0o600)

    def close(self):
        self.sock.close()
        self.path.unlink(missing_ok=True)
        self.lock.close()


class Monitor(Node):
    def __init__(self, rx):
        super().__init__('mmic_monitor')
        self.rx = rx
        self.outputs = {key: self.create_publisher(cls, key, 10) for key, cls in TOPICS.items()}
        self.converter = Converter()
        self.last_seen = self.last_warning = self.last_stamp = self.bad = 0
        self.create_timer(0.005, self.poll)

    def poll(self):
        for _ in range(32):
            try:
                data = self.rx.sock.recv(8192)
            except BlockingIOError:
                break
            try:
                frame = decode(data, time.time_ns())
                if frame['stamp_ns'] <= self.last_stamp:
                    raise ValueError('out-of-order timestamp')
                outgoing = self.converter.convert(frame)
            except (KeyError, TypeError, ValueError, OverflowError, RecursionError):
                self.bad += 1
                continue
            self.last_seen = time.monotonic()
            self.last_stamp = frame['stamp_ns']
            for key, msg in outgoing.items():
                self.outputs[key].publish(msg)
        now = time.monotonic()
        if now-self.last_seen > 0.25 and now-self.last_warning >= 1:
            self.last_warning = now
            self.outputs['diagnostics'].publish(diagnostics(
                time.time_ns(), DiagnosticStatus.STALE, 'No fresh host telemetry', {'invalid': self.bad}))


def main():
    rx = Receiver(os.environ.get('MMIC_STATE_SOCKET', '/run/mmic/state.sock'))
    try:
        rclpy.init()
        node = Monitor(rx)
        try:
            rclpy.spin(node)
        except KeyboardInterrupt:
            pass
        finally:
            node.destroy_node()
            rclpy.try_shutdown()
    finally:
        rx.close()
