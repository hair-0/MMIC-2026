from setuptools import setup

setup(
    name='mmic_bridge', version='0.1.0', packages=['mmic_bridge'], tests_require=['pytest'],
    data_files=[
        ('share/ament_index/resource_index/packages', ['resource/mmic_bridge']),
        ('share/mmic_bridge', ['package.xml']),
        ('share/mmic_bridge/launch', ['launch/monitor.launch.py']),
        ('share/mmic_bridge/config', ['config/panda.rviz']),
    ],
    entry_points={'console_scripts': ['monitor = mmic_bridge.node:main']},
)
