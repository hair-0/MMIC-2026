# MMIC2026 · Franka Panda 控制与监测

用键盘或 Xbox 手柄控制 Franka Panda（FER），通过 ROS 2 查看状态、录制和回放数据。**第一次运行，建议先检查键盘，再运行离线仿真。** 这两步只需 Ubuntu 桌面和 Python，无需连接机械臂、安装 Rust 或启动 Docker。

> [!WARNING]
> 当前版本尚未完成实机验收。项目没有 `wasd-test` 键盘仿真模式。`wasd` 会连接真机，`wasd --selftest` 还会自动发出运动指令。不要用它们检查键盘。

## 1. 先用键盘试一下

### 确认当前目录

已有项目时，打开终端进入仓库根目录。下面使用本机示例路径。

```bash
cd ~/Projects/MMIC2026
ls
```

看到 `XboxArm`、`franka-control` 和 `scripts` 就到了正确位置。下文各段命令均从这个目录开始。

<details>
<summary>第一次下载项目</summary>

```bash
git clone --branch main https://github.com/hair-0/MMIC-2026.git
cd MMIC-2026
```

</details>

### 检查 W、A、S、D 的按下和松开

在 Ubuntu 的 X11 或 XWayland 图形桌面打开终端，执行：

```bash
xev -event keyboard
```

若找不到 `xev`，先运行 `sudo apt-get install x11-utils`。单击弹出的小窗口，依次短按并松开 **W、A、S、D**。终端应该为每个键显示 `KeyPress` 和 `KeyRelease`。关闭小窗口或回到终端按 `Ctrl+C` 结束。

**这一步只验证桌面键盘事件。** 当前 [WASD 监听器](franka-control/src/wasd.rs) 依赖松键事件清除运动指令，没有按键超时保护。Ubuntu 终端可能不报告松键，程序也没有启用 [Crossterm 的增强键盘事件](https://docs.rs/crossterm/0.29.0/crossterm/event/struct.KeyEvent.html)。即使 xev 显示正常，终端仍可能保留运动指令。解决并验证这个问题前，请勿在 Ubuntu 上用 WASD 驱动真机。

### 看一次完整的离线抓取

```bash
python3 XboxArm/demo.py
```

程序用预设输入自动演示，不需要按键。预期输出依次为：

```text
MANUAL → ADVANCE → CLOSING → RETURN → MANUAL
```

末端沿模拟轴前进约 50 mm，夹爪从 70 mm 闭合到 22 mm，最后显示「已回到起点」并自动退出。这个示例不会连接机器人。详见 [Python 演示说明](XboxArm/README.md)。

## 2. 在 Ubuntu 24.04 编译控制器

只做上面的两项检查可以跳过本节。首次构建需要联网下载 Rust 工具链和依赖。

```bash
sudo apt-get update
sudo apt-get install build-essential pkg-config curl ca-certificates python3-venv libsdl2-dev libfontconfig-dev
./scripts/setup-dev.sh
source scripts/dev-env.sh
ls -l franka-control/target/release/franka-control
```

初始化脚本安装工作区专用的 Rust stable 和 nightly，运行检查、测试及构建。最后一行应列出可执行文件。**每次打开新终端**，回到仓库根目录，重新执行 `source scripts/dev-env.sh`。脚本会设置 Rust 路径和 ROS 状态套接字地址。

```bash
./scripts/check-host.sh
```

预检会检查编译工具、Docker、输入设备和实时权限。普通开发机缺少实时内核或手柄时也可能返回非零状态。Windows 构建、离线安装和各项检查的含义见[部署指南](docs/deployment.md)。

## 3. 测试 Xbox 手柄，不连接机械臂

先完成系统蓝牙配对或插入 USB 数据线，再运行：

```bash
./franka-control/target/release/franka-control xbox-list
./franka-control/target/release/franka-control xbox-test --device 0
```

将 `0` 替换为列表中的设备序号。松开所有按键和扳机，摇杆回中后应看到 `neutral=true`、`ready=true`。依次操作摇杆、扳机和 ABXY，确认对应读数变化，按 `Ctrl+C` 退出。这里的 ready 只表示输入已回中。

原生程序通过 SDL2 读取手柄，Python 和 pygame 仅用于对照诊断。遇到 Windows 界面跟着移动、设备识别失败或读数不变，请查看 [Xbox 蓝牙与 USB 排查](docs/xbox-troubleshooting.md)。

## 4. 理解控制和监控的关系

```mermaid
flowchart LR
    K[键盘 WASD] --> R[宿主机 Rust 控制器]
    X[Xbox 蓝牙或 USB] --> S[SDL2] --> R
    R <-->|FCI 专用有线网卡| P[Franka Panda]
    R -->|仅 Linux Xbox 会话 · 单向状态| B[Humble 容器中的 ROS 2 桥接]
    B --> V[TF 和 RViz2]
    B --> G[rosbag2 录制与回放]
```

Ubuntu 24.04 宿主机执行控制逻辑。Ubuntu 22.04 / ROS 2 Humble 容器只接收状态，不向机械臂发送运动命令。**运行键盘检查、仿真或手柄诊断都不需要 Docker。** [架构和 ROS 主题说明](docs/architecture.md)

## 5. 启动只读监控

在能访问 Docker Engine 的终端运行。首次启动会构建镜像。

```bash
./scripts/monitor.sh up
./scripts/monitor.sh topics
```

应能看到 `/joint_states`、`/mmic/tcp_pose`、`/diagnostics` 等主题。没有收到状态时显示 `STALE` 属于预期行为。只有启用了 `MMIC_STATE_SOCKET` 的 Linux `xbox` 控制会话会发送状态，`wasd`、`xbox-test` 和 Python 演示均不会发送。

**没有机械臂时**，可用独立容器检查六类合成消息的收发。成功后打印 `All six monitoring topics received` 并退出。

```bash
docker compose -f docker/compose.yaml run --rm --no-deps monitor python3 /ws/src/mmic_bridge/test/smoke.py
```

| 操作 | 命令 |
|---|---|
| 启动图形监控，需配置 X11 授权 | `./scripts/monitor.sh rviz` |
| 开始录制到 `bags/`，按 Ctrl+C 结束 | `./scripts/monitor.sh record` |
| 回放到 `/replay/`，用实际录包名替换示例 | `./scripts/monitor.sh replay session-20261216-153000` |
| 关闭容器 | `./scripts/monitor.sh down` |

## 6. 连接 Panda 前的检查

**以下步骤涉及真实硬件。** 先核对 Desk 系统版本、FCI 和夹爪协议，按[工控机验收顺序](docs/deployment.md#工控机验收顺序)检查实时调度、专用网卡和通信质量。项目默认使用主机 `172.16.0.1/24`、控制柜 `172.16.0.2`，请按现场配置替换。

先读状态，命令打印机器人模式和关节数据后退出，不发运动指令。

```bash
./franka-control/target/release/franka-control status 172.16.0.2
```

如果连接失败、状态异常或现场尚未确认安全，停止在这一步。程序不会自动恢复故障。软件停止不能替代实体急停。

<details>
<summary>已完成现场检查的操作员 · 实机控制入口和退出方式</summary>

以下命令会进入实机控制。一次只运行一个控制会话。先确认工作空间清空、急停可用、机器人处于 Idle 且关节静止。请先阅读[完整按键与故障处理](franka-control/README.md)。

| 模式 | 操作范围 | 退出 |
|---|---|---|
| 键盘 `wasd` | W/S 沿基座 ±X，A/D 沿基座 ±Y，不控制夹爪 | Q、Esc 或 Ctrl+C 请求减速退出 |
| 手柄 `xbox` | 摇杆控制平移和旋转，Y 抬升，B 操作夹爪 | X 仅请求软停止，Q、Esc 或 Ctrl+C 退出 |

以下是 Windows 键盘命令。仅在现场已独立验证松键行为和停止方式后使用。不要添加 `--selftest`，该选项会自动请求运动。

```powershell
.\franka-control\target\release\franka-control.exe wasd 172.16.0.2
```

Ubuntu 手柄模式先在同一终端加载环境。以下命令未配置物体夹距，A 键自动流程禁用，手动移动和 B 键夹爪操作仍然生效。

```bash
source scripts/dev-env.sh
./franka-control/target/release/franka-control xbox 172.16.0.2 --device 0
```

自动抓取需要按实物校准 `--grip-min-mm` 与 `--grip-max-mm`。按 A 后松开仍会持续前进；短按 B 请求制动、抓取和验证，通过后才沿原轴返回。0.1 mm 为验证目标，尚无实机精度结论。

</details>

## 7. 常见问题

| 现象 | 检查方法 |
|---|---|
| `cargo: command not found` | 在根目录加载 `source scripts/dev-env.sh`。若仍找不到，检查初始化脚本的下载错误 |
| 找不到 `franka-control` | 确认在仓库根目录，检查 `franka-control/target/release/` 中是否已生成程序 |
| Windows 按键移动界面，终端没有文字 | 使用 `xbox-test` 看 SDL 数值，检查 Steam Input、Game Bar 和焦点导航 |
| Docker 提示 permission denied | 用 `docker info` 检查当前用户是否能连接 daemon |
| 监控始终显示 STALE | 检查发送端的 `MMIC_STATE_SOCKET` 与接收端的 `.run/state.sock`，确认使用的是 Linux Xbox 控制会话 |

## 8. 测试和后续工作

```bash
python3 -m unittest discover -s XboxArm -v
python3 -m unittest discover -s franka-control -v
./scripts/test-sdl.sh
docker compose -f docker/compose.yaml config -q
```

2026 年 12 月 16 日，Ubuntu 开发机上的 12 项 Python 测试通过。SDL2 虚拟设备覆盖 11、15、16 键布局和缺失扳机映射。Jazzy 本地监控包构建成功，4 项测试通过，套接字重连测试受环境限制跳过。Compose 配置检查通过。最新构建结果见 [GitHub Actions](https://github.com/hair-0/MMIC-2026/actions)。

接下来优先补齐独立键盘仿真和松键失效保护，验证 Windows 蓝牙与 USB 输入、Humble 容器通信及 FER 固件兼容性，再记录至少 30 次实机抓取回退循环。
