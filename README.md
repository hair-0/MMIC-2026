# MMIC2026 · Franka Panda 手柄控制与监测

目标平台为老款 Franka Emika Panda（FER）。Ubuntu 24.04 宿主机直接读取 Xbox 手柄并运行 Rust 控制器。Ubuntu 22.04 / ROS 2 Humble 容器用于状态显示、录包和回放，不能向机械臂下发指令。

**当前版本尚未完成实机验收。** 0.1 mm 是回退验证目标。使用实机前需要核对控制柜固件、FCI 和夹爪协议，验证急停、故障锁定、通信周期和抓取结果。

## 从哪里开始

| 任务 | 入口 |
|---|---|
| 无硬件体验 A/B 抓取流程 | [Python 仿真](XboxArm/README.md) |
| 安装 Rust、构建 Windows 诊断程序或部署工控机 | [部署指南](docs/deployment.md) |
| 排查蓝牙手柄控制 Windows 界面、程序无响应 | [Xbox 诊断](docs/xbox-troubleshooting.md) |
| 查看按钮映射、夹距参数、停稳条件和故障恢复 | [控制器说明](franka-control/README.md) |
| 查看进程边界、ROS 主题和数据格式 | [系统架构](docs/architecture.md) |

## 不连接机械臂的快速检查

以下命令从仓库根目录运行。仿真和 Python 单元测试使用 Python 3.10 及以上版本。SDL 测试需要 C 编译器、pkg-config 和 libsdl2-dev。

```bash
python3 XboxArm/demo.py
python3 -m unittest discover -s XboxArm -v
python3 -m unittest discover -s franka-control -v
./scripts/test-sdl.sh
```

已安装 Rust 和 SDL2 时，可单独检查真实手柄。若有多个设备，将 0 替换为枚举结果中的序号。这两个子命令不会建立 FCI 连接。

```bash
cd franka-control
cargo run --locked --release -- xbox-list
cargo run --locked --release -- xbox-test --device 0
```

## 本地验证记录

2026 年 12 月 16 日，Ubuntu 24.04 开发机。

| 项目 | 结果 |
|---|---|
| Python 仿真、手柄映射和日志分析 | 12 项通过 |
| SDL2 虚拟手柄 | 11、15、16 键布局通过，缺少扳机映射的设备被拒绝 |
| ROS 2 Jazzy | 监控包构建成功，4 项通过，套接字重连测试受环境限制跳过 |
| Docker Compose | 无界面和 RViz 两种配置均通过静态检查 |
| 待验证 | Rust 编译与测试、Humble 容器端到端通信、Windows 蓝牙与 USB、Panda 实机 |

Jazzy 的测试覆盖六类消息的序列化和 rosbag2 写入、读回。目标部署仍使用 Humble。工控机测试步骤见[部署指南](docs/deployment.md#工控机验收顺序)。
