#!/usr/bin/env bash
set -eu
echo "Kernel $(uname -r), rtprio $(ulimit -r), memlock KiB $(ulimit -l)"
failed=0
if [[ $(cat /sys/kernel/realtime 2>/dev/null || true) != 1 ]] &&
   ! grep -qs '^CONFIG_PREEMPT_RT=y$' "/boot/config-$(uname -r)"; then
    echo "PREEMPT_RT not detected"; failed=1
fi
if [[ $(ulimit -r) == 0 ]]; then echo "No RT priority allowance"; failed=1; fi
if [[ $(ulimit -l) != unlimited ]]; then echo "Check lockable memory budget before deployment"; fi
echo 'Preflight only. No realtime scheduling or FCI traffic was requested.'
exit "$failed"
