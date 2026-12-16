#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p -m 700 .run bags
export MMIC_UID=$(id -u) MMIC_GID=$(id -g)
compose=(docker compose -f docker/compose.yaml)
topics=(/joint_states /mmic/tcp_pose /mmic/gripper /mmic/joy /mmic/controller_state /diagnostics /tf /tf_static /robot_description)
inside() { "${compose[@]}" exec monitor /mmic-entry "$@"; }
case "${1:-}" in
    up) "${compose[@]}" up --build -d ;;
    rviz) "${compose[@]}" -f docker/rviz.yaml up --build -d ;;
    down) "${compose[@]}" down ;;
    topics) inside ros2 topic list ;;
    record) inside ros2 bag record -o "/bags/session-$(date +%Y%m%d-%H%M%S)" "${topics[@]}" ;;
    replay)
        [[ ${2:-} =~ ^session-[0-9]{8}-[0-9]{6}$ ]] || { echo 'Expected session-YYYYMMDD-HHMMSS' >&2; exit 2; }
        remap=()
        for topic in "${topics[@]}"; do remap+=("$topic:=/replay$topic"); done
        inside ros2 bag play "/bags/$2" --topics "${topics[@]}" --remap "${remap[@]}" ;;
    *) echo 'Usage: scripts/monitor.sh up|rviz|down|topics|record|replay session-YYYYMMDD-HHMMSS' >&2; exit 2 ;;
esac
