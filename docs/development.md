# 团队开发 · Ubuntu 24.04 + ROS 2 Jazzy

开发电脑只需 Git、Docker Engine 或 Docker Desktop，以及 Docker Compose v2 或更新版本。Windows 建议在启用了 Docker Desktop 集成的 WSL2 Linux 终端中操作，将仓库克隆到 Linux 用户目录。无需在本机安装 Rust、Python、SDL2 或 ROS。

## 第一次使用

```bash
git clone https://github.com/hair-0/MMIC-2026.git
cd MMIC-2026
./mmic dev-check
```

已有仓库时从根目录执行最后一行。首次构建要联网下载镜像、系统包、Python 包和 Rust 依赖。看到「离线检查通过」即表示 Python 仿真、虚拟手柄、Rust 编译与测试、ROS 消息收发和录包回放测试通过。这里的离线指无需机器人。

## 日常开发

在仓库根目录执行 `./mmic dev`。进入容器的 `/workspace` 后，可按需运行以下命令。

```bash
./mmic demo
./mmic keyboard-test
cargo test --locked --manifest-path franka-control/Cargo.toml
./mmic dev-check
```

键盘测试按 Q 退出。输入 `exit` 返回宿主机，在宿主机使用 Git。编辑 `/workspace` 中的源码会同步到本机仓库。Rust 和 ROS 构建缓存放在独立的 Docker 卷，保留到下次运行。容器中没有外部网络、实体手柄和机器人连接。不要在开发容器里执行 `./mmic install`。

## VS Code

1. 在宿主机安装 **Dev Containers** 扩展，打开仓库根目录。
2. 在命令面板执行 **Dev Containers: Reopen in Container**。
3. 在 VS Code 的集成终端执行 `./mmic dev-check`。需要手动使用 ROS 工作区时，执行 `source ~/build/ros/install/local_setup.bash`。
4. 更新镜像配置、工具链、Cargo.lock 或 Python 依赖后，执行 **Dev Containers: Rebuild Container**。

## 常见问题

- 没有 `./mmic` 的执行权限时，检查 Git 文件权限和 LF 换行符。默认用户 UID/GID 为 1000 的 Linux 用户也可以直接运行 `docker compose run --rm --build dev`。
- 连接不上 Docker 时，先在宿主机运行 `docker info` 和 `docker compose version` 检查服务和用户权限。
- 构建阶段可以联网，开发容器运行时只保留回环网络。依赖清单变化后，从宿主机重新运行 `./mmic dev-check` 重建镜像。若只改源码，无需手动重建。
- 仓库固定 ROS 基础镜像摘要、Rust nightly 日期、Cargo.lock 和 pygame 版本与校验值。APT 软件包仍使用构建时的软件源版本。
- 需要测试真实手柄或连接 Panda 时，使用[宿主机操作指南](../README.md)。独立的工控机[监控容器](deployment.md#jazzy-监控容器)用于显示、录包和回放。
