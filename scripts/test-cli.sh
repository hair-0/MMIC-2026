#!/usr/bin/env bash
# Ubuntu only. Exercise the launcher without contacting hardware or modifying APT.
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/scripts" "$tmp/franka-control/target/release"
cp mmic "$tmp/"
cp scripts/{dev-env,install}.sh "$tmp/scripts/"
export PATH="$tmp:$PATH"

cat > "$tmp/dpkg-query" <<'MOCK'
#!/usr/bin/env bash
[[ ${!#} == libfontconfig-dev ]] || echo installed
MOCK
cat > "$tmp/sudo" <<'MOCK'
#!/usr/bin/env bash
echo "mock $*"
MOCK
cat > "$tmp/scripts/setup-dev.sh" <<'MOCK'
#!/usr/bin/env bash
[[ $# == 1 && $1 == --release-only ]]
MOCK
cat > "$tmp/franka-control/target/release/franka-control" <<'MOCK'
#!/usr/bin/env bash
[[ $MMIC_STATE_SOCKET == "$PWD/.run/state.sock" ]] || exit 1
echo "mock $*"
MOCK
chmod +x "$tmp/"{sudo,dpkg-query,scripts/setup-dev.sh,franka-control/target/release/franka-control}

output=$("$tmp/mmic" install)
grep -Fx 'mock apt-get install -y --no-remove libfontconfig-dev' <<< "$output"
check_forwarded() {
    [[ $("$tmp/mmic" "$@") == "mock $*" ]]
}
check_rejected() {
    local code=0
    "$tmp/mmic" "$@" >/dev/null 2>&1 || code=$?
    [[ $code == 2 ]]
}
check_forwarded keyboard-test
check_forwarded xbox-list
check_forwarded xbox-test --device 0
check_forwarded status 192.0.2.1
check_forwarded xbox 192.0.2.1 --device 1 --grip-min-mm 8 --grip-max-mm 29
check_rejected keyboard-test --selftest
check_rejected xbox-test
check_rejected status 192.0.2.400
check_rejected xbox --device 0
check_rejected xbox 192.0.2.1
check_rejected xbox 192.0.2.1 --device -1
echo 'PASS Ubuntu launcher'
