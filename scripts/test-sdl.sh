#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../franka-control"
out=$(mktemp)
trap 'rm -f "$out"' EXIT
cc -std=c11 -Wall -Wextra -Werror native/pad.c native/test_pad.c $(pkg-config --cflags --libs sdl2) -o "$out"
"$out"
