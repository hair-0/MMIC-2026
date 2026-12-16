"""Pure conversion from versioned MMIC datagrams to standard ROS messages."""
import json
import math
import PyKDL
from builtin_interfaces.msg import Time
from diagnostic_msgs.msg import DiagnosticArray, DiagnosticStatus, KeyValue
from geometry_msgs.msg import Point, PoseStamped, Quaternion
from sensor_msgs.msg import JointState, Joy
from std_msgs.msg import Header, String

TOPICS = {
    'joint_states': JointState, 'mmic/tcp_pose': PoseStamped, 'mmic/gripper': JointState,
    'mmic/joy': Joy, 'mmic/controller_state': String, 'diagnostics': DiagnosticArray,
}
ARM = [f'panda_joint{i}' for i in range(1, 8)]
FINGERS = ['panda_finger_joint1', 'panda_finger_joint2']


def decode(data, now_ns):
    s = json.loads(data)
    if not isinstance(s, dict) or s.get('v') != 1:
        raise ValueError('unsupported status format')
    for k in ('stamp_ns', 'seq', 'pad_age_ms', 'dropped'):
        if type(s[k]) is not int or s[k] < 0:
            raise ValueError(k)
    if not -50_000_000 <= now_ns - s['stamp_ns'] <= 250_000_000:
        raise ValueError('expired or future status')
    if not isinstance(s['phase'], str) or not isinstance(s['reason'], str):
        raise ValueError('invalid phase or reason')
    if type(s['armed']) is not bool or type(s['held']) is not bool:
        raise ValueError('invalid flag')
    for key, size in [('q', 7), ('pose', 16), ('axes', 6), ('buttons', 15)]:
        if not isinstance(s[key], list) or len(s[key]) != size or not all(
                type(v) in (int, float) and math.isfinite(v) for v in s[key]):
            raise ValueError(key)
    if any(type(b) is not int or b not in (0, 1) for b in s['buttons']):
        raise ValueError('invalid button')
    if any(abs(v) > 1 for v in s['axes']) or min(s['axes'][4:]) < 0:
        raise ValueError('invalid axis')
    if s['gap_m'] is not None and not 0 <= s['gap_m'] <= 0.1:
        raise ValueError('invalid gripper gap')
    return s


def header(ns, frame=''):
    sec, ns = divmod(ns, 1_000_000_000)
    return Header(stamp=Time(sec=sec, nanosec=ns), frame_id=frame)


def diagnostics(ns, level, message, details):
    status = DiagnosticStatus(name='mmic/controller', hardware_id='panda', level=level,
                              message=message, values=[KeyValue(key=k, value=str(v))
                                                       for k, v in details.items()])
    return DiagnosticArray(header=header(ns), status=[status])


class Converter:
    def __init__(self):
        self.last_fast = self.last_slow = self.last_phase = None

    def convert(self, s):
        ns = s['stamp_ns']
        h = header(ns)
        m = s['pose']
        # FCI homogeneous transforms are column-major. KDL takes row-major entries.
        rotation = PyKDL.Rotation(*(float(m[4*c+r]) for r in range(3) for c in range(3)))
        x, y, z, w = rotation.GetQuaternion()
        tcp = PoseStamped(header=header(ns, 'panda_link0'))
        tcp.pose.position = Point(x=float(m[12]), y=float(m[13]), z=float(m[14]))
        tcp.pose.orientation = Quaternion(x=x, y=y, z=z, w=w)
        fingers = [] if s['gap_m'] is None else [s['gap_m']/2.0]*2
        joints = JointState(header=h, name=ARM + (FINGERS if fingers else []),
                            position=list(map(float, s['q'])) + fingers)
        out = {'joint_states': joints, 'mmic/tcp_pose': tcp}
        if self.last_fast is None or ns-self.last_fast >= 20_000_000:
            self.last_fast = ns
            if fingers:
                out['mmic/gripper'] = JointState(header=h, name=FINGERS, position=fingers)
            if s['pad_age_ms'] <= 350:
                out['mmic/joy'] = Joy(header=h, axes=list(map(float, s['axes'])), buttons=s['buttons'])
        if self.last_phase != s['phase'] or self.last_slow is None or ns-self.last_slow >= 100_000_000:
            self.last_phase, self.last_slow = s['phase'], ns
            out['mmic/controller_state'] = String(data=s['phase'])
            level = DiagnosticStatus.OK
            if s['pad_age_ms'] > 350 or not fingers or s['reason']:
                level = DiagnosticStatus.WARN
            if s['phase'] == 'Fault':
                level = DiagnosticStatus.ERROR
            out['diagnostics'] = diagnostics(ns, level, s['reason'] or s['phase'],
                {k: s[k] for k in ('seq', 'armed', 'held', 'pad_age_ms', 'dropped')})
        return out
