# MMIC 开发及工控机部署

## Ubuntu 24.04 开发机

首次检出时明确指定项目分支。已有工作区可直接从根目录执行环境初始化。

```bash
git clone --branch main git@github.com:hair-0/MMIC-2026.git
cd MMIC-2026
```

开发包由系统管理员安装。初始化脚本在工作区创建开发环境，不改 shell 启动文件、内核或实时权限。

```bash
sudo apt-get install build-essential pkg-config curl ca-certificates python3-venv libsdl2-dev libfontconfig-dev
./scripts/setup-dev.sh
source scripts/dev-env.sh
./scripts/check-host.sh
./scripts/test-sdl.sh
cd franka-control
cargo run --release --locked -- xbox-list
cargo run --release --locked -- xbox-test
```

每个新终端先在根目录加载 `scripts/dev-env.sh`。它设置本地 Cargo、rustup、Python 虚拟环境、状态套接字路径。Rust 安装器来源为 [rustup](https://rustup.rs/)。首次完整构建通过后脚本会按 rustup 分发清单日期固定 nightly，并使用固定版本复测。将更新过的 rust-toolchain.toml 与 Cargo.lock 一同保存。安装失败时不能将未验证的 nightly 日期当作已固定版本。

离线部署可在相同架构和发行版的联网机器先运行初始化，复制已验证的 `.dev/cargo`、`.dev/rustup`、工具链文件和锁文件到目标工作区，保持原有工具链目录结构。不要复制虚拟环境。按需用 `PIP_NO_INDEX=1 PIP_FIND_LINKS=/path/to/wheels` 提供 pygame wheel。设置 `CARGO_NET_OFFLINE=true` 后重跑脚本。仅提供通过校验的安装器路径 `MMIC_RUSTUP_INIT` 不能代替完整工具链和 crate 缓存。若缺少网络且没有缓存，先运行独立 SDL 测试。

### 解释预检结果

`check-host.sh` 汇总开发工具、Docker、实时调度和手柄可见性。任一检查失败都会返回非零状态。pygame 仅供 Python 对照工具使用，缺少它不影响原生 SDL2。普通开发机没有实时权限或手柄时仍可执行离线测试。若缺少 rustup 或 crate 下载失败，请先确认 DNS 和软件源是否可用。

### 单独验证 ROS 监控包

若已有本机 ROS 2 环境，在只加载一个 ROS 发行版的独立终端运行以下命令。使用系统 Python，避免项目虚拟环境遮蔽 rclpy、PyKDL 或 rosbag2_py。

```bash
source /opt/ros/jazzy/setup.bash  # Ubuntu 24.04 本机示例
cd ros2_ws
colcon build --packages-select mmic_bridge
colcon test --packages-select mmic_bridge
colcon test-result --verbose
```

检查跳过项。沙箱禁止绑定文件系统 Unix 套接字时，重连测试会跳过。部署时仍须执行下面的容器收发测试。

## Windows 诊断机

使用 x64 MSVC 构建工具、rustup 和 vcpkg。以下示例从 franka-control 目录运行，假设已设置 VCPKG_ROOT。SDL2.dll 所在目录必须能被运行程序找到。独立部署可将匹配的 SDL2.dll 放在 exe 同目录。

```powershell
vcpkg install sdl2:x64-windows
$env:SDL2_DIR = "$env:VCPKG_ROOT\installed\x64-windows"
$env:Path = "$env:SDL2_DIR\bin;$env:Path"
cargo test --locked
cargo build --release --locked
.\target\release\franka-control.exe xbox-list
.\target\release\franka-control.exe xbox-test --device 0
```

## Humble 监控容器

需要可访问的 Docker Engine 和 Compose。在项目根目录运行下列命令。脚本将当前用户 UID/GID 传入容器。Ubuntu 22.04 Humble 容器在工作区的 .run 目录绑定状态套接字，录包写入 bags。宿主机无需加载 Humble，也不向容器传递 Jazzy 环境。

```bash
./scripts/monitor.sh up
./scripts/monitor.sh topics
docker compose -f docker/compose.yaml logs --tail=30 monitor
```

启动监控后没有数据时，`/diagnostics` 显示 `STALE`。若一直没有数据，在**启动 Rust 控制器的终端**确认已加载 `scripts/dev-env.sh`，并在根目录检查以下两项。

```bash
printf '%s\n' "$MMIC_STATE_SOCKET"  # 应指向本工作区的 .run/state.sock
test -S .run/state.sock && echo '监控接收端已绑定'
```

仅 Linux 的 `xbox` 控制会话会发送状态。`xbox-list`、`xbox-test` 和独立 Python 仿真均不发送状态。使用独立的离线测试容器检查合成快照能否转成六类消息。此测试使用临时套接字，不读取在用的机器人数据。

```bash
docker compose -f docker/compose.yaml run --rm --no-deps monitor python3 /ws/src/mmic_bridge/test/smoke.py
```

有本地图形会话时，导出 DISPLAY 和指向有效 X11 授权文件的 XAUTHORITY，使用 `./scripts/monitor.sh rviz` 启动 RViz2。图形模式依赖 X11 或 XWayland。无图形环境使用默认的 up。

```bash
./scripts/monitor.sh record
# Ctrl+C 结束录制。将以下示例名替换为实际 bags 子目录名
./scripts/monitor.sh replay session-20261216-153000
./scripts/monitor.sh down
```

回放仅选择本项目记录的九个主题，逐个映射至 /replay 下，包含 /replay/tf、/replay/tf_static 和 /replay/robot_description。默认 RViz 显示实时数据。回放时在另一终端执行下列命令观察回放状态。

```bash
docker compose -f docker/compose.yaml exec monitor /mmic-entry ros2 topic echo /replay/mmic/controller_state
```

## 工控机验收顺序

1. 核对控制柜 Desk System Version、FCI 和夹爪版本，验证 Rust 客户端兼容性。为机器人配置独立有线网卡，地址约定见 [控制器文档](../franka-control/README.md)。
2. 在目标主机按 [Franka 实时内核指南](https://frankarobotics.github.io/docs/doc/libfranka/docs/real_time_kernel.html) 配置兼容的 PREEMPT_RT、调度和内存锁定权限。重启后执行 `scripts/check-realtime.sh`。脚本只检查权限与内核标志，实时线程实际策略和优先级还须现场核验。
3. 先完成手柄、脱机测试和容器测试。通过现场风险检查后验证 FCI 通信，记录实际周期和丢包，分别比较监控开启、停止、录制和重启时的结果。不能仅凭 1 kHz 的目标频率认定满足实时要求。
4. 按[控制器验收说明](../franka-control/README.md)分阶段验证停止、夹爪反馈和 30 次完整循环。核实夹持物、TCP、误差、故障锁定及日志完整性。实机动作不属于自动化测试。
