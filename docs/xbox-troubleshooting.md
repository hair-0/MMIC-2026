# Xbox 蓝牙和 USB 排查

先退出机器人控制程序，仅使用诊断命令。SDL 读取游戏控制器，按键无需作为字符进入终端。

```text
franka-control xbox-list
franka-control xbox-test --device 0
```

1. 先枚举，记录设备名称、GUID、实例 ID、轴、按钮、方向帽数量和 SDL 映射状态。设备序号可能随插拔变化。多个已映射设备时必须指定序号。重连依据 GUID，多个同 GUID 设备同时出现时应重新选择。GUID 不能唯一识别同型号的两台设备。
2. 松开全部输入，检查 neutral 和 ready，依次测试双摇杆、两个扳机、ABXY 与肩键。摇杆范围为 −1 到 1，扳机为 0 到 1。按钮顺序为 A、B、X、Y、Back、Guide、Start、LS、RS、LB、RB、上、下、左、右。验证断连后重新回中，Ctrl+C 退出。ready 只表示诊断中完成回中，不能说明机器人可用。
3. 在 Windows 上用 joy.cpl 核对每只手柄。分别记录蓝牙、USB 和切换前台窗口时的表现。若系统焦点同时移动，逐项退出 Steam 桌面映射、重映射工具及 Game Bar 后对照。Windows 应用可原生接受[游戏手柄焦点导航](https://learn.microsoft.com/en-gb/windows/apps/develop/input/gamepad-and-remote-interactions)。后台采集不会独占手柄，意外 UI 操作仍存在时不要进入实机控制。
4. 若列表为空，检查系统配对、USB 数据线、Ubuntu 登录会话对 /dev/input 的读权限和设备占用。若 mapped=false，检查 SDL2 版本和设备 GUID 对应的映射。原脚本固定读取 16 个物理按钮，15 键设备也可能因此断连。新路径读取 SDL 逻辑按钮；映射缺失时不猜测物理索引。
5. 可选对照工具使用 pygame 2.6.1。执行 `python franka-control/xbox_bridge.py --list`，然后执行 `python franka-control/xbox_bridge.py --device 0`。其内置 SDL 版本与系统 SDL 可能不同。原 Windows 设备布局尚未取得，不能据此认定历史故障的唯一原因。

## 如何判断故障位置

| 观察结果 | 下一步 |
|---|---|
| 系统能看到手柄，SDL 列表为空 | 记录蓝牙或 USB 连接方式，检查设备访问权限和虚拟手柄 |
| mapped=true，但打开时提示 missing mapped axis | 核对实际物理轴数量。SDL 可能为同一 GUID 保留旧映射，重新枚举并核查触发器绑定 |
| 按键和轴有变化，ready 一直为 false | 松开 ABXY 和扳机，让双摇杆回中。检查扳机是否低于 0.05、摇杆径向幅度是否不超过 0.12 |
| 读数正常，Windows 焦点仍移动 | 分别测试应用前后台、Steam Input 和 Game Bar，保留每次测试的读数与界面表现 |
| stale=true 或频率持续为零 | 检查连接状态和输入线程。超过 350 ms 的样本不再作为有效控制输入 |

Linux 可运行 `scripts/test-sdl.sh`，它使用 SDL 虚拟控制器验证 11、15 和 16 键布局，测试读数和移除事件，无需蓝牙、Rust 或机器人。
