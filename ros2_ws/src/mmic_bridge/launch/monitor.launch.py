from pathlib import Path
from xml.etree import ElementTree
from ament_index_python.packages import get_package_share_directory
from launch import LaunchDescription
from launch.actions import DeclareLaunchArgument
from launch.conditions import IfCondition
from launch.substitutions import LaunchConfiguration
from launch_ros.actions import Node
from launch_ros.parameter_descriptions import ParameterValue
from mmic_bridge.messages import ARM, FINGERS


def generate_launch_description():
    model = Path(get_package_share_directory('moveit_resources_panda_description'))
    description = (model / 'urdf/panda.urdf').read_text()
    root = ElementTree.fromstring(description)
    joints = {j.get('name') for j in root.findall('joint')}
    if not set(ARM + FINGERS) <= joints or root.find("link[@name='panda_link0']") is None:
        raise RuntimeError('Unexpected Panda visualization model')
    config = Path(get_package_share_directory('mmic_bridge')) / 'config/panda.rviz'
    return LaunchDescription([
        DeclareLaunchArgument('rviz', default_value='false'),
        Node(package='mmic_bridge', executable='monitor', output='screen'),
        Node(package='robot_state_publisher', executable='robot_state_publisher',
             parameters=[{'robot_description': ParameterValue(description, value_type=str),
                          'publish_frequency': 100.0}]),
        Node(package='rviz2', executable='rviz2', arguments=['-d', str(config)],
             condition=IfCondition(LaunchConfiguration('rviz'))),
    ])
