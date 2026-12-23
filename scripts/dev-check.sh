#!/usr/bin/env bash
# Run from the development container. Keep all generated files outside the checkout.
set -eo pipefail
cd "$(dirname "$0")/.."
if [[ ${MMIC_DEV_CONTAINER:-} != 1 ]]; then
    echo '请从仓库根目录运行 ./mmic dev-check' >&2
    exit 2
fi
source /opt/ros/jazzy/setup.bash
echo '[1/3] Python + SDL2'
python3 -c 'import pygame; assert pygame.version.ver == "2.6.1"'
python3 -m unittest discover -s XboxArm
python3 -m unittest discover -s franka-control
./scripts/test-sdl.sh
./mmic demo > /dev/null

echo '[2/3] Rust'
(
    cd franka-control
    cargo test --locked
    cargo clippy --locked --all-targets
    cargo build --release --locked
    "$CARGO_TARGET_DIR/release/franka-control" xbox-list
)

echo '[3/3] ROS 2 Jazzy'
ros="$HOME/build/ros"
src="$PWD/ros2_ws/src/mmic_bridge"
mkdir -p "$ros"
cd "$ros"
colcon build --base-paths "$src" --packages-select mmic_bridge --symlink-install
source install/local_setup.bash
python3 -m unittest discover -s "$src/test" -v
ros2 launch mmic_bridge monitor.launch.py --show-args
python3 "$src/test/smoke.py"
echo '离线检查通过。'
