"""Run only in a disposable, isolated container. No host robot connection."""
import json
from pathlib import Path
import socket
import tempfile
import time
import rclpy
from rclpy.executors import SingleThreadedExecutor
from rclpy.node import Node
from mmic_bridge.node import Receiver, Monitor
from mmic_bridge.messages import TOPICS
from test_monitor import example


def main():
    rclpy.init()
    with tempfile.TemporaryDirectory() as folder, socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as tx:
        path = str(Path(folder)/'state.sock')
        rx = Receiver(path)
        monitor, observer = Monitor(rx), Node('offline_observer')
        executor = SingleThreadedExecutor()
        executor.add_node(monitor)
        executor.add_node(observer)
        received = {}
        for name, kind in TOPICS.items():
            observer.create_subscription(kind, name,
                                         lambda msg, topic=name: received.update({topic: msg}), 10)
        end = time.monotonic()+8
        last_tx = 0
        tx.setblocking(False)
        try:
            while time.monotonic() < end and len(received) < len(TOPICS):
                if time.monotonic() - last_tx > 0.01:
                    tx.sendto(json.dumps(example()).encode(), path)
                    last_tx = time.monotonic()
                executor.spin_once(timeout_sec=0.005)
            if set(received) != set(TOPICS):
                raise RuntimeError(f'Missing topics: {set(TOPICS) - set(received)}')
            print('All six monitoring topics received')
        finally:
            executor.shutdown()
            monitor.destroy_node()
            observer.destroy_node()
            rx.close()
            rclpy.try_shutdown()


if __name__ == '__main__':
    main()
