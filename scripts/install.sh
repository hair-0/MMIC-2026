#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

if [[ $EUID == 0 ]]; then
    echo '请用普通用户运行 ./mmic install。只有安装系统包时需要 sudo。' >&2
    exit 1
fi
source /etc/os-release
if [[ $ID != ubuntu || ${VERSION_ID:-} != 24.04 ]]; then
    echo '此安装命令适用于 Ubuntu 24.04。其他环境请查看 docs/deployment.md。' >&2
    exit 1
fi

echo '[1/2] 检查 Ubuntu 依赖'
packages=(build-essential pkg-config curl ca-certificates python3 python3-venv libsdl2-dev libfontconfig-dev)
missing=()
for package in "${packages[@]}"; do
    if [[ $(dpkg-query -W -f='${db:Status-Status}' "$package" 2>/dev/null || true) != installed ]]; then
        missing+=("$package")
    fi
done
if (( ${#missing[@]} )); then
    echo "需要安装 ${missing[*]}"
    sudo apt-get update
    sudo apt-get install -y --no-remove "${missing[@]}"
fi

echo '[2/2] 准备项目环境并构建控制器，首次下载和编译需要一些时间'
./scripts/setup-dev.sh --release-only
test -x franka-control/target/release/franka-control
echo '安装完成。可运行 ./mmic keyboard-test 或 ./mmic xbox-list。'
