# Ubuntu 24.04 宿主机依赖与安装

只做团队离线开发请直接使用[开发容器](development.md)，无需执行本页的宿主机安装。

[返回操作指南](../README.md) · [Windows 构建](deployment.md#windows-诊断机) · [工控机部署](deployment.md)

## 进入项目目录

已有项目时，在包含 `mmic` 和 `scripts` 的目录打开终端。

第一次下载时，使用已安装的 Git 执行以下命令。若没有 Git，可从 GitHub 的 **Code → Download ZIP** 下载并解压。

```bash
git clone https://github.com/hair-0/MMIC-2026.git
cd MMIC-2026
```

## 一条命令安装

```bash
./mmic install
```

用普通用户运行。首次安装需要联网，缺少系统包时会提示输入 sudo 密码。看到「安装完成」后，直接[回到第 2 步](../README.md#2-离线试键盘可跳过)。无需手动执行下表中的安装操作，也无需在新终端加载环境变量。

| 由安装命令准备 | 用途和位置 |
|---|---|
| `build-essential`、`pkg-config`、`libsdl2-dev`、`libfontconfig-dev` | 通过 APT 安装编译、手柄输入和字体开发库 |
| `curl`、`ca-certificates`、`python3`、`python3-venv` | 下载工具、离线演示和 Python 环境 |
| [rustup](https://rustup.rs/)、stable、[项目指定的 Rust 工具链](../franka-control/rust-toolchain.toml)、rustfmt、Clippy | 安装在本项目的 `.dev/` 下 |
| [Cargo.lock](../franka-control/Cargo.lock) 中的依赖 | 编译生成 `franka-control/target/release/franka-control` |
| pygame 2.6.1 | 尝试装入 `.venv/`，仅用于可选 Python 手柄诊断。安装失败不影响原生手柄控制 |

[安装脚本](../scripts/install.sh)只为缺少的系统包调用 sudo。它不会启动控制程序，也不会配置内核、网卡、实时权限、蓝牙配对或 Docker。控制器可以独立运行。需要录制、回放或 RViz 时，另见 [Docker 和 ROS 2 Jazzy](deployment.md#jazzy-监控容器)。

## 安装遇到问题

| 提示 | 处理方法 |
|---|---|
| `./mmic: No such file or directory` | 用 `ls` 确认当前目录有 `mmic`，并检查是否已下载最新的 main 分支 |
| 解压 ZIP 后出现 `Permission denied` | 在根目录运行 `chmod +x mmic scripts/*.sh`，再执行安装 |
| APT 提示权限不足 | 请管理员安装上表前两行的系统包，再用普通用户运行安装命令 |
| 下载超时、找不到 Rust 或 crate | 检查网络后重试 `./mmic install`，已下载的依赖可复用。无网络时参考[离线部署](deployment.md#离线部署) |
| `No SDL devices visible` | 程序已启动，但未检测到手柄。查看[蓝牙与 USB 排查](xbox-troubleshooting.md) |

运行 `./mmic --help` 查看命令。开发者如需直接执行 Cargo 或运行完整测试，见[开发环境](deployment.md#ubuntu-2404-开发机)。
