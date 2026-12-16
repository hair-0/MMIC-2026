import json
import math
import socket
import tempfile
import time
import unittest
from pathlib import Path
from unittest.mock import Mock
from rclpy.serialization import serialize_message, deserialize_message
from mmic_bridge.messages import Converter, TOPICS, DiagnosticStatus, decode
from mmic_bridge.node import Monitor, Receiver


def example():
    return dict(v=1, seq=42, stamp_ns=time.time_ns(), q=[0.01*i for i in range(7)],
                pose=[0., 1., 0., 0., -1., 0., 0., 0., 0., 0., 1., 0., .4, .1, .5, 1.],
                axes=[0., 0., 0., 0., 0., 1.], buttons=[1]+[0]*14, phase='Manual',
                gap_m=.026, armed=True, held=True, reason='', pad_age_ms=15, dropped=0)


class Tests(unittest.TestCase):
    def test_ros_wire(self):
        s = example()
        c = Converter()
        out = c.convert(decode(json.dumps(s), s['stamp_ns']))
        self.assertEqual(set(out), set(TOPICS))
        for key, message in out.items():
            self.assertEqual(deserialize_message(serialize_message(message), TOPICS[key]), message)
        self.assertEqual(out['joint_states'].name[-1], 'panda_finger_joint2')
        self.assertAlmostEqual(out['mmic/gripper'].position[0], .013)
        self.assertAlmostEqual(out['mmic/tcp_pose'].pose.orientation.z, math.sqrt(.5))
        self.assertEqual(out['mmic/tcp_pose'].pose.position.x, .4)
        s['stamp_ns'] += 10_000_000
        self.assertEqual(set(c.convert(s)), {'joint_states', 'mmic/tcp_pose'})
        s.update(phase='Fault', held=False, gap_m=None, pad_age_ms=351, reason='lost')
        s['stamp_ns'] += 10_000_000
        output = c.convert(s)
        self.assertNotIn('mmic/gripper', output)
        self.assertNotIn('mmic/joy', output)
        self.assertEqual(output['diagnostics'].status[0].level, DiagnosticStatus.ERROR)

    def test_bad_datagrams(self):
        s = example()
        for bad in [dict(seq=-1), dict(v=2), dict(pose=[float('nan')]*16),
                    dict(stamp_ns=0), dict(buttons=[0]*12), dict(axes=[-1]*6)]:
            with self.assertRaises(ValueError):
                decode(json.dumps({**s, **bad}), s['stamp_ns'])

    def test_poll_and_timeout(self):
        node = Mock(converter=Converter(), last_stamp=0, last_seen=0, last_warning=0, bad=0,
                    outputs={k:Mock() for k in TOPICS})
        packet = json.dumps(example()).encode()
        node.rx.sock.recv.side_effect = [b'bad', packet, packet, BlockingIOError()]
        Monitor.poll(node)
        self.assertEqual(node.bad, 2)
        node.outputs['joint_states'].publish.assert_called_once()
        node.last_seen = 0
        node.rx.sock.recv.side_effect = BlockingIOError()
        Monitor.poll(node)
        status = node.outputs['diagnostics'].publish.call_args.args[0].status[0]
        self.assertEqual(status.level, DiagnosticStatus.STALE)

    def test_unix_socket_restart(self):
        with tempfile.TemporaryDirectory() as d, socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as tx:
            path = str(Path(d)/'state.sock')
            for _ in range(2):
                try:
                    rx = Receiver(path)
                except PermissionError as exc:
                    self.skipTest(str(exc))
                try:
                    tx.sendto(json.dumps(example()).encode(), path)
                    self.assertEqual(decode(rx.sock.recv(8192), time.time_ns())['seq'], 42)
                finally:
                    rx.close()

    def test_bag_round_trip(self):
        import rosbag2_py as bag
        with tempfile.TemporaryDirectory() as d:
            opts = bag.StorageOptions(uri=str(Path(d)/'demo'), storage_id='sqlite3')
            fmt = bag.ConverterOptions('', '')
            writer = bag.SequentialWriter()
            writer.open(opts, fmt)
            s = example()
            out = Converter().convert(s)
            for i, (topic, msg) in enumerate(out.items()):
                kind = type(msg).__module__.split('.')[0] + '/msg/' + type(msg).__name__
                args = dict(name='/'+topic, type=kind, serialization_format='cdr')
                try:
                    info = bag.TopicMetadata(id=i+1, **args)
                except TypeError:  # Humble
                    info = bag.TopicMetadata(**args)
                writer.create_topic(info)
                writer.write('/'+topic, serialize_message(msg), s['stamp_ns']+i)
            del writer
            reader = bag.SequentialReader()
            reader.open(opts, fmt)
            found = set()
            while reader.has_next():
                name, data, _ = reader.read_next()
                key = name.lstrip('/')
                self.assertEqual(deserialize_message(data, TOPICS[key]), out[key])
                found.add(key)
            self.assertEqual(found, set(TOPICS))
            del reader
