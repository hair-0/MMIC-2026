#!/usr/bin/env bash
set -euo pipefail
if (( $# > 1 )) || [[ $# == 1 && $1 != --release-only ]]; then
    echo 'Usage: scripts/setup-dev.sh [--release-only]' >&2
    exit 2
fi
source "$(dirname "$0")/dev-env.sh"
cd "$MMIC_ROOT"
export PIP_CACHE_DIR="$MMIC_ROOT/.dev/pip"
mkdir -p "$CARGO_HOME" "$RUSTUP_HOME"
mkdir -p -m 700 .run bags
missing=0
for tool in cc c++ make pkg-config curl python3; do
    command -v "$tool" >/dev/null || { echo "Missing $tool" >&2; missing=1; }
done
pkg-config --atleast-version=2.0.14 sdl2 || { echo "Need libsdl2-dev >= 2.0.14" >&2; missing=1; }
if [[ ! -x .venv/bin/python ]]; then python3 -m venv .venv; fi
if [[ ! -x "$CARGO_HOME/bin/rustup" ]]; then
    if [[ -n "${MMIC_RUSTUP_INIT:-}" ]]; then
        "$MMIC_RUSTUP_INIT" -y --no-modify-path --default-toolchain none
    else
        installer=$(mktemp)
        trap 'rm -f "$installer"' EXIT
        if curl --proto '=https' --tlsv1.2 -fsS --connect-timeout 10 https://sh.rustup.rs -o "$installer"; then
            sh "$installer" -y --no-modify-path --default-toolchain none
        fi
    fi
fi
ensure_toolchain() {
    if ! rustup run "$1" rustc -V >/dev/null 2>&1 ||
       ! rustup run "$1" rustfmt -V >/dev/null 2>&1 ||
       ! rustup run "$1" cargo-clippy -V >/dev/null 2>&1; then
        rustup toolchain install "$1" --profile minimal --component rustfmt,clippy
    fi
}
if [[ -x "$CARGO_HOME/bin/rustup" ]]; then
    ensure_toolchain stable
    if [[ $(rustup default 2>/dev/null || true) != stable-* ]]; then
        rustup default stable
    fi
    cd franka-control
    channel=$(python3 -c 'import tomllib; print(tomllib.load(open("rust-toolchain.toml","rb"))["toolchain"]["channel"])')
    ensure_toolchain "$channel"
    cd ..
else
    echo "rustup unavailable. Offline: provide verified MMIC_RUSTUP_INIT and pre-populated .dev/." >&2
    missing=1
fi
if ! "$FRANKA_PYTHON" -m pip install --disable-pip-version-check --retries 1 --timeout 10 --only-binary=:all: pygame==2.6.1; then
    echo 'Optional Python diagnostics unavailable. Native SDL2 is independent.' >&2
fi
((missing == 0)) || exit 1
cd franka-control
if [[ ${1:-} == --release-only ]]; then
    cargo build --release --locked --target-dir target
    exit 0
fi
rustc -Vv
cargo -V
cargo fetch --locked
cargo check --locked
cargo test --locked
cargo clippy --locked --all-targets
cargo build --locked
cargo build --release --locked
if [[ "$channel" == nightly ]]; then
    # rustup's manifest date identifies the actual distribution, unlike rustc's commit date.
    manifest="$(rustc --print sysroot)/lib/rustlib/multirust-channel-manifest.toml"
    date=$(python3 -c 'import sys,tomllib; print(tomllib.load(open(sys.argv[1],"rb"))["date"])' "$manifest")
    ensure_toolchain "nightly-$date"
    sed -i "s/^channel = \"nightly\"/channel = \"nightly-$date\"/" rust-toolchain.toml
    cargo test --locked
fi
