# Panda 控制与只读监控

```mermaid
flowchart LR
    X[Xbox 蓝牙或 USB] --> S[SDL2] --> R[宿主机 Rust 控制器]
    R <-->|FCI 专用有线网卡| P[Franka Panda]
    R -->|Linux Xbox 会话单向状态| B[Jazzy 容器中的 ROS 2 桥接]
    B --> V[TF 和 RViz2]
    B --> G[rosbag2 录制与回放]
```

Ubuntu 24.04 宿主机直接访问手柄和机器人专用网卡。生产控制路径为 SDL2 GameController → Rust 输入线程 → 控制状态机 → FCI。SDL2 的小型 C 适配层只负责枚举和采样，逻辑按键、触发器归一化、设备选择和断连处理由 Rust 管理。原 Python 工具可单独对照。

第一阶段保留当前 Rust FCI 实现。老款 Panda（FER）的 Desk System Version 尚未核实。部署前需要按 [Franka 兼容说明](https://frankarobotics.github.io/docs/compatibility.html)核对机器人与夹爪协议，并验证当前驱动实现。RViz 能显示模型不能证明驱动可用。

## 状态通道

只有 Linux Xbox 控制会话会读取环境变量 `MMIC_STATE_SOCKET`。未设置或为空时禁用。控制回调每隔至少 10 ms 或阶段变化时复制定长快照至容量 16 的队列。后台线程丢弃积压超过 100 ms 的快照，向指定文件系统 Unix 数据报套接字非阻塞发送。队列覆盖和发送失败累计进 dropped。ROS 退出后控制器继续运行，监视器重新绑定同一路径后可接收下一帧。

每条数据报为 UTF-8 JSON，版本字段 v 为 1。seq 为发送序号，stamp_ns 为采样时间估算值（Unix 纳秒）。q 为七个关节角（弧度），pose 为列优先的 4×4 基座到实测末端齐次矩阵，位置以米计。gap_m 为实测总开度，过期或不可用时为 null。held 表示夹爪报告的抓持状态。phase、armed、reason 为控制状态。axes 顺序为 LX、LY、RX、RY、LT、RT。buttons 为 SDL 标准逻辑按钮 0–14，pad_age_ms 为样本年龄。监视器丢弃过期、乱序或无效数据，250 ms 无更新后发布 STALE。

| Topic | 类型 | 目标频率 |
|---|---|---|
| /joint_states | sensor_msgs/JointState | 约 100 Hz |
| /mmic/tcp_pose | geometry_msgs/PoseStamped | 约 100 Hz |
| /mmic/gripper | sensor_msgs/JointState | 约 50 Hz，有效时 |
| /mmic/joy | sensor_msgs/Joy | 约 50 Hz，有效时 |
| /mmic/controller_state | std_msgs/String | 阶段变化及约 10 Hz |
| /diagnostics | diagnostic_msgs/DiagnosticArray | 约 10 Hz，失联后 1 Hz |

监视器使用 [MoveIt Panda URDF](https://github.com/moveit/moveit_resources/blob/ros2/panda_description/urdf/panda.urdf) 的 panda_link0、panda_joint1 至 panda_joint7 以及两个手指关节。启动时检查名称，robot_state_publisher 计算 TF。手指位置取总开度的一半，假设标准对称夹爪。TCP 直接使用 FCI 实测位姿，需核对实际工具与模型差异。

监控容器采用独立网络命名空间，仅启用回环网络。只挂载状态套接字目录和录包目录，图形模式额外挂载 X11。没有运动命令接口、输入设备或 FCI 网卡。请在容器内使用 ROS CLI。

## 团队开发

[开发容器](development.md)和监控容器共用 Ubuntu 24.04 / Jazzy 基础镜像。开发容器挂载工作区，在容器中编译和运行离线测试。监控容器构建时复制 ROS 代码，不使用开发容器的编译产物。两者各有独立的回环网络。工控机原生运行 Rust，保留原有的 FCI 连接和状态发送方式。
