# franka-control

通过 Rust（`franka_rust` + `robot_behavior`）经 Franka Control Interface（FCI）直接控制 Franka Panda 机械臂。Linux 宿主机可向独立的 ROS 2 监视容器发布只读状态。Xbox 蓝牙手柄直接控制末端平移和旋转，另有键盘 WASD 终端模式。

## 实机运行前提

- 电脑有线网卡“以太网”已设为静态 IP `172.16.0.1/24`，机械臂控制器为 `172.16.0.2`。
- Windows 防火墙允许入站 UDP `61337`（FCI 状态流）。
- 电源计划为“高性能”（1 kHz 控制循环需要）。
- 机械臂已上电，Desk（`https://172.16.0.2`）已登录并激活 FCI，弹窗保持打开。
- 已松开刹车、拉起/松开用户停使能装置，底座指示灯为蓝色常亮，`robot_mode` 为 `Idle`。
- **工作空间清空，急停装置触手可及；任何时候以实体急停为最高优先级。**

## 构建与离线测试

Ubuntu 24.04 用户请按[安装指南](../docs/install.md)执行 `./mmic install`，然后按照[首页](../README.md)的步骤操作。以下为 [Windows](../docs/deployment.md#windows-诊断机) 离线测试命令。

```powershell
python -m unittest discover -s XboxArm -v
python -m unittest discover -s franka-control -v
cd franka-control
cargo test --locked
cargo build --release --locked
```

Python 演示器有独立的按键约定。两端共用 `XboxArm/return_cases.csv` 中的回退几何用例，实机流程以 Rust 状态机为准。未完成硬件验证前，不能把 0.1 mm 当作已达到的定位精度。

## Xbox 控制

生产程序通过本机 SDL2 GameController 读取手柄。Python 脚本仅用于诊断对照。先运行 `franka-control xbox-list` 和 `franka-control xbox-test`，这两个命令不会连接机械臂。多设备时用 `--device INDEX` 选择本次枚举的设备，参见[手柄排查指南](../docs/xbox-troubleshooting.md)。

夹爪默认使用机械臂 IP，可用 `FRANKA_GRIPPER_IP` 单独设置。确保夹爪状态 UDP 流可达，且当前目录能创建会话日志。

Ubuntu 用户完成[首页的手柄和实机检查](../README.md)后，如需自动抓取，在第 5 步命令末尾同时添加 `--grip-min-mm 下限 --grip-max-mm 上限`，将上下限换成实测校准的毫米数。先阅读下方自动流程，特别注意松开 A 后仍会继续前进。以下为 Windows 命令。

```powershell
# 仅手动模式
.\target\release\franka-control.exe xbox 172.16.0.2

# 示例范围，请按实际物体和夹指校准
.\target\release\franka-control.exe xbox 172.16.0.2 --grip-min-mm 15 --grip-max-mm 30
```

夹距上下限必须同时设置，范围满足 0 < 下限 < 上限 ≤ 80 mm。程序将两端的中点作为目标夹距，半差作为内外容差。自动模式还要求上限不超过设备报告的最大开度，且夹爪在线、空闲、反馈有效。未设置范围时 A 禁用，手动短按 B 保留原有闭爪参数。缺少夹爪时可手动移动手臂，发出无法完成的夹爪指令会结束会话。

| 手柄输入 | 动作 |
|---|---|
| 左摇杆 LS 上 / 下 | 基座系前进 / 后退（+X / −X） |
| 左摇杆 LS 左 / 右 | 基座系左移 / 右移（+Y / −Y） |
| 右摇杆 RS 上 / 下 | 绕工具局部 X 轴正转 / 反转 |
| 右摇杆 RS 左 / 右 | 绕工具局部 Y 轴正转 / 反转 |
| RT / LT | 绕工具局部 Z 轴正转 / 反转（模拟量，同时按抵消） |
| `Y`（按住） | 沿基座系 **+Z 竖直向上抬起**；长按持续上升，松开后目标速度归零并平滑停止 |
| 松开 / 回中 / 手柄断连 | 目标速度置零，平滑减速并保持位置 |
| `X` | 软停止：目标速度置零、请求夹爪停止；减速完成并松开输入后可在同一程序内重新控制，不退出 |

### 自动抓取与返回

1. 启动或结束一次动作后，先松开按键并让摇杆和扳机回中。按 A 进入准备阶段。控制器将目标速度归零，确认停稳后记录完整实测位姿，沿起始工具 +Z 方向前进。松开 A 后仍继续前进，前进上限 10 秒。
2. 按下 B 开始减速。短按松开后进入制动阶段，停稳才闭爪。手动短按 B 也先制动，收到明确成功回复后留在手动模式。手动或前进中按住 B 至少 500 ms 会取消自动流程并开爪，松开后请求停止。闭爪、验证、回退期间忽略 B。
3. 自动闭爪与验证共用 5 秒。要求本次抓取回复成功、报告正在抓持、夹距严格处于配置范围内，且至少 6 个不同反馈样本覆盖 400 ms，极差不超过 0.2 mm。夹爪反馈过期阈值为 150 ms。抓持状态和夹距无法独立证明夹住的是目标物体。
4. 回退沿记录轴反向运动，无横向纠偏。持续监测抓持状态和夹距。横向偏差超过 0.1 mm、越过起点且三维误差超限、抓持丢失或者回退含到位确认超过 12 秒时锁定故障。
5. 实测三维距离进入 0.1 mm 后减速并确认停稳，完成后保持夹持。停稳要求指令归零、由连续实测关节位置估算的各关节速度均不超过 0.02 rad/s、末端平移漂移不超过 0.05 mm 且旋转矩阵元素变化小于 0.001，持续 100 ms。准备、制动和软停止各限时 2 秒。所有阈值均需实测校准。

手动移动中手柄断开或样本超过 350 ms 时减速并解除就绪。自动流程和开爪期间丢失手柄会锁定故障。X 为软件停止请求，Q、Esc 或 Ctrl+C 请求停止并退出。软件停止不能替代实体急停。速度与时序参数见 [config.rs](src/config.rs)。

### 记录与验收

每次 Xbox 会话在工作目录写入 `xbox-*.csv`。终端显示阶段、坐标、起点距离、横向偏差、夹距、抓持状态、原始控制周期和手柄样本年龄。后台写盘使用有界队列。结束时检查丢帧数，日志缺失或丢帧的会话不能用于精度验收。故障详情保存在同名 `.fault.txt` 文件。

完成离线测试后，按现场操作规程分阶段验证手动停止、夹爪反馈和完整流程。检查空夹、抓持失败和断开反馈时是否禁止返回，确认故障后不会自动恢复。记录至少 30 个完整循环，逐次核对实物是否被正确抓持、最终三维误差和最大横向偏差是否均不超过 0.1 mm。下列命令汇总日志中的成功率、最大误差、最大周期偏差和中断原因。

```powershell
python analyze_log.py (Get-ChildItem xbox-*.csv).FullName
```

## WASD 终端控制

在项目根目录用 `./mmic keyboard-test` 离线检查终端事件。Windows 构建可在本目录用 `.\target\release\franka-control.exe keyboard-test`。按 Q 退出。

> [!WARNING]
> 以下 `wasd` 命令会连接真机，`wasd --selftest` 会自动请求运动。当前程序依赖松键事件且没有按键超时保护。请勿在 Ubuntu 上使用 WASD 控制真机。Windows 操作员也须先验证松键行为和停止方式。

```powershell
.\target\release\franka-control.exe wasd 172.16.0.2
```

| 按键 | 动作（基座系） |
|---|---|
| `W` / `S` | 前进 / 后退（+X / −X） |
| `A` / `D` | 左移 / 右移（+Y / −Y） |
| 松开按键 | 目标速度置零，平滑减速并保持位置 |
| `Q` / `Esc` / `Ctrl+C` | 目标速度置零，减速结束后退出 |

速度/加速度同样在 [src/wasd.rs](src/wasd.rs) 顶部常量修改（默认 `10 cm/s`、`0.15 m/s²`）。只控制基座系 X/Y 速度，保持高度和姿态。

## 故障与恢复

Xbox 和 WASD 在启动前检查 Idle 和关节静止状态。程序不会自动清除机器人故障或重启控制流。发生故障后会话结束，保留首次错误。请先检查现场和终端记录。可用 `status` 和 `raw` 读取状态，确认原因已处理后，若控制器需要恢复，再显式运行 `recover`。重新启动控制程序即表示人工确认，旧动作不会续跑。

### 状态查询和显式恢复命令

```powershell
# 只读状态（不会使能运动）
.\target\release\franka-control.exe status 172.16.0.2

# 更详细的状态、碰撞/外力/错误信息
.\target\release\franka-control.exe raw 172.16.0.2

# 清除 Reflex（碰撞/通讯约束/不连续保护停止），不产生运动指令
.\target\release\franka-control.exe recover 172.16.0.2
```

如果运动被保护性中止，请记录 `raw` 输出中的 `robot_mode` 和 `last_motion_errors`，以便区分具体原因（例如 `CartesianReflex`、`CommunicationConstraintsViolation`、`JointMotionGeneratorVelocityDiscontinuity`）。

## 说明

- FCI 是 1 kHz 控制接口。`franka_rust` 在 Windows 上不是硬实时系统；程序启动时会尝试提升进程/控制线程优先级，SDL 输入线程以约 50 Hz 轮询，实时回调中不加锁、不分配堆内存。Windows 调度或网络抖动仍可能触发原生 `CommunicationConstraintsViolation` 保护停止，这是观察原生安全机制的直观入口。
- 长期可靠的实时控制建议使用带 PREEMPT_RT 内核的 Linux 主机。
- 本项目仅用于安全测试/实验，不替代机械臂原有安全系统。
