# MMIC 2026 · 用 Xbox 手柄控制 Franka Panda

**组员离线开发** · 已装 Git 和 Docker Compose 的组员，在仓库根目录运行 `./mmic dev-check` 验证环境，用 `./mmic dev` 进入开发容器。无需执行下面的宿主机安装。[首次下载和 VS Code 配置](docs/development.md)

**工控机和外设测试** · 在 **Ubuntu 24.04** 上打开项目根目录（能看到 `mmic` 的文件夹），按顺序执行。只想试键盘，做完第 1 步和第 2 步即可。

## 1. 安装并编译

```bash
./mmic install
```

看到「安装完成」后继续。以后打开终端进入项目目录即可，更新代码后再运行一次安装命令。

[首次下载项目、依赖清单和安装排错](docs/install.md)

## 2. 离线试键盘（可跳过）

```bash
./mmic keyboard-test
```

依次按 **W、A、S、D**，终端会显示 `W Press` 等事件。按 **Q** 退出。想再看一次自动抓取和返回的模拟过程，运行 `./mmic demo`。

这两条命令都不会连接机械臂。部分终端松键时没有 `Release` 事件，**请勿用 Ubuntu 的 WASD 模式控制真机**。

## 3. 测试 Xbox 手柄

通过蓝牙或 USB 连接手柄，先查编号。

```bash
./mmic xbox-list
```

若输出以 `[0]` 开头，下文就用 `0`。如果是其他编号，替换两处 `--device 0`。若显示 `No SDL devices visible`，先看[手柄排查](docs/xbox-troubleshooting.md)。

```bash
./mmic xbox-test --device 0
```

拨动摇杆、按下按键，确认读数跟着变。松手后应看到 `neutral=true ready=true stale=false`。按 **Ctrl+C** 退出。**没有真机就停在这里。**

## 4. 读取机械臂状态

完成[工控机和现场检查](docs/deployment.md#工控机验收顺序)后，把第 4、5 步中的 `172.16.0.2` 换成控制柜 IP。

```bash
./mmic status 172.16.0.2
```

此命令只读状态。确认显示 `robot_mode: Idle`、关节静止且无故障。连接失败或状态异常时不要继续。

## 5. 启动手柄控制

> [!WARNING]
> **这一步会控制真机。** 项目尚未完成实机验收。仅限已完成现场检查的操作员使用。清空工作区，确保实体急停可用，手柄回中，同时只运行一个控制会话。

```bash
./mmic xbox 172.16.0.2 --device 0
```

左摇杆平移，右摇杆和扳机旋转，按住 **Y** 上升。**B** 会操作夹爪。此命令未启用 **A** 键自动抓取。

**X** 请求软停止，键盘 **Q** 请求停止并退出。软件停止不能替代实体急停。

[按键、自动抓取与故障处理](franka-control/README.md#xbox-控制) · [ROS 2 监控与录制](docs/deployment.md#jazzy-监控容器) · [系统架构](docs/architecture.md)
