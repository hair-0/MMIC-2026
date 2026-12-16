#!/usr/bin/env bash
set -eu
source "$(dirname "$0")/dev-env.sh"
cd "$MMIC_ROOT/franka-control"
. /etc/os-release
echo "$PRETTY_NAME / $(uname -m)"
failed=0
check() { "$@" || { echo "Unavailable: $*" >&2; failed=1; }; }
check rustc -V
check cargo -V
check pkg-config --modversion sdl2
check "$FRANKA_PYTHON" -c 'import pygame'
check docker compose version
check docker info --format '{{.ServerVersion}}'
check docker compose -f ../docker/compose.yaml config -q
check "$MMIC_ROOT/scripts/check-realtime.sh"
if [[ ! -d /dev/input ]]; then echo "No /dev/input visible"; failed=1; fi
exit "$failed"
